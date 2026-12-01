use super::*;
pub async fn fetch(
    track: &Track,
    provider: &str,
    refresh: bool,
    jwt: Option<String>,
) -> Result<Vec<LyricsAlternative>, String> {
    fetch_with_progress(track, provider, refresh, jwt, |_| {}).await
}

/// Publish usable results as providers finish; authentication cannot hold back
/// public lyrics, and the final quality order still includes every provider.
pub async fn fetch_with_progress(
    track: &Track,
    provider: &str,
    refresh: bool,
    jwt: Option<String>,
    progress: impl FnMut(Vec<LyricsAlternative>) + Send,
) -> Result<Vec<LyricsAlternative>, String> {
    fetch_with_progress_inner(track, provider, refresh, jwt, false, progress).await
}

/// The native player calls this after the user explicitly selects Dacubeking.
/// That selection may open the provider's real Turnstile page; automatic
/// discovery and server requests never open a browser as a side effect.
pub(crate) async fn fetch_with_interactive_auth(
    track: &Track,
    provider: &str,
    refresh: bool,
    jwt: Option<String>,
    progress: impl FnMut(Vec<LyricsAlternative>) + Send,
) -> Result<Vec<LyricsAlternative>, String> {
    let allow_interactive_auth = provider == "dacubeking";
    fetch_with_progress_inner(
        track,
        provider,
        refresh,
        jwt,
        allow_interactive_auth,
        progress,
    )
    .await
}

pub(super) async fn fetch_with_progress_inner(
    track: &Track,
    provider: &str,
    refresh: bool,
    jwt: Option<String>,
    allow_interactive_auth: bool,
    progress: impl FnMut(Vec<LyricsAlternative>) + Send,
) -> Result<Vec<LyricsAlternative>, String> {
    // On a partial automatic refresh, preserve previously cached providers
    // before the new cache file is written.
    let previous = (refresh && matches!(provider, "auto" | "kugou"))
        .then(|| load_cache(track))
        .flatten();
    if !refresh && !matches!(provider, "betterlyrics" | "kugou") {
        if let Some(c) = load_cache(track) {
            return Ok(c);
        }
    }
    let mut local = Vec::new();
    if !matches!(provider, "betterlyrics" | "kugou") && !track.path.starts_with("yt://") {
        for ext in ["ttml", "lrc", "qrc", "srt", "vtt", "txt"] {
            let path = std::path::Path::new(&track.path).with_extension(ext);
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Some(a) = alternative("Локальний файл", &raw) {
                    local.push(a);
                }
            }
        }
    }
    // Economy: if a local timed sidecar exists on an automatic non-refresh load,
    // use it directly instead of fanning out 5 external HTTP requests.
    if !refresh
        && provider == "auto"
        && local
            .iter()
            .any(|alt| crate::braccato::effective_sync_type(alt) != LyricsSyncType::Plain)
    {
        prepare_alternatives(&mut local, track.duration_secs);
        let _ = save_cache(track, &local);
        return Ok(local);
    }
    static PUBLIC_CLIENT: std::sync::OnceLock<Result<reqwest::Client, String>> =
        std::sync::OnceLock::new();
    let client = PUBLIC_CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(18))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let primary = async {
        if provider == "auto" || provider == "dacubeking" {
            fetch_primary(track, jwt, allow_interactive_auth).await
        } else {
            (vec![], vec![])
        }
    };
    let betterlyrics = async {
        if provider == "auto" || provider == "betterlyrics" {
            fetch_betterlyrics_chain(track, &client, "https://api.betterlyrics.org").await
        } else {
            (vec![], vec![])
        }
    };
    let unison = async {
        if provider == "auto" || provider == "unison" {
            fetch_unison(track, &client).await
        } else {
            (vec![], vec![])
        }
    };
    let lrclib = async {
        if provider == "auto" || provider == "lrclib" {
            fetch_lrclib(track, &client).await
        } else {
            (vec![], vec![])
        }
    };
    let kugou = async {
        if provider == "auto" || provider == "kugou" {
            match tokio::time::timeout(
                std::time::Duration::from_secs(12),
                fetch_kugou(
                    track,
                    &client,
                    "https://mobileservice.kugou.com",
                    "https://lyrics.kugou.com",
                ),
            )
            .await
            {
                Ok(result) => result,
                Err(_) => (vec![], vec!["KuGou: час очікування вичерпано".into()]),
            }
        } else {
            (vec![], vec![])
        }
    };
    let (mut found, mut errors) = collect_provider_results(
        primary,
        betterlyrics,
        unison,
        lrclib,
        kugou,
        track.duration_secs,
        progress,
    )
    .await;
    found.extend(local);
    if found.is_empty() && (provider == "auto" || provider == "youtube") {
        let (alternatives, failures) = fetch_captions(track).await;
        found.extend(alternatives);
        errors.extend(failures);
    }
    prepare_alternatives(&mut found, track.duration_secs);
    if found.is_empty() {
        return Err(if errors.is_empty() {
            "Слова не знайдено. Можна вставити власні.".into()
        } else {
            errors.join(" · ")
        });
    }
    if let Some(previous) = previous {
        found = crate::braccato::providers::merge_refreshed_alternatives(found, &previous);
    }
    // A full/read-only cache must not discard successfully downloaded lyrics.
    let _ = save_cache(track, &found);
    Ok(found)
}

pub(super) type ProviderResult = (Vec<LyricsAlternative>, Vec<String>);

pub(super) async fn collect_provider_results(
    primary: impl std::future::Future<Output = ProviderResult>,
    betterlyrics: impl std::future::Future<Output = ProviderResult>,
    unison: impl std::future::Future<Output = ProviderResult>,
    lrclib: impl std::future::Future<Output = ProviderResult>,
    kugou: impl std::future::Future<Output = ProviderResult>,
    duration_secs: f64,
    mut progress: impl FnMut(Vec<LyricsAlternative>),
) -> ProviderResult {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    tokio::pin!(primary, betterlyrics, unison, lrclib, kugou);
    let mut done = [false; 5];
    while done.iter().any(|finished| !finished) {
        let (index, (alternatives, failures)) = tokio::select! {
            value = &mut primary, if !done[0] => (0, value),
            value = &mut betterlyrics, if !done[1] => (1, value),
            value = &mut unison, if !done[2] => (2, value),
            value = &mut lrclib, if !done[3] => (3, value),
            value = &mut kugou, if !done[4] => (4, value),
        };
        done[index] = true;
        #[cfg(debug_assertions)]
        eprintln!(
            "[lyrics-debug] {}: {} result(s), {} error(s)",
            ["Dacubeking", "Better Lyrics", "Unison", "LRCLib", "KuGou"][index],
            alternatives.len(),
            failures.len()
        );
        errors.extend(failures);
        if !alternatives.is_empty() {
            found.extend(alternatives);
            prepare_alternatives(&mut found, duration_secs);
            progress(found.clone());
        }
    }
    (found, errors)
}

pub(super) fn betterlyrics_query(
    track: &Track,
    include_video_id: bool,
) -> Vec<(&'static str, String)> {
    let duration = if track.duration_secs.is_finite() && track.duration_secs > 0.0 {
        track.duration_secs.round() as u64
    } else {
        0
    };
    let mut query = vec![
        ("s", track.title.trim().to_string()),
        ("a", track.artist.trim().to_string()),
        ("al", track.album.trim().to_string()),
        ("d", duration.to_string()),
    ];
    if include_video_id {
        if let Some(id) = crate::services::track_video_id(track) {
            query.push(("videoId", id.to_string()));
        }
    }
    query
}

/// Better Lyrics' current cache-first API uses an API key, not the legacy JWT.
pub(super) async fn fetch_betterlyrics(
    track: &Track,
    client: &reqwest::Client,
    endpoint: &str,
) -> ProviderResult {
    if track.title.trim().is_empty() && track.artist.trim().is_empty() {
        return (vec![], vec![]);
    }
    let query = betterlyrics_query(track, true);
    let response = client.get(endpoint).query(&query).send().await;
    #[cfg(debug_assertions)]
    match &response {
        Ok(response) => eprintln!(
            "[lyrics-debug] Better Lyrics TTML: HTTP {}",
            response.status().as_u16()
        ),
        Err(_) => eprintln!("[lyrics-debug] Better Lyrics TTML: connection error"),
    }
    match response {
        Ok(response) if response.status().is_success() => {
            let parsed = response
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|value| {
                    value
                        .get("ttml")
                        .and_then(|v| v.as_str())
                        .and_then(|raw| alternative("Better Lyrics", raw))
                });
            match parsed {
                Some(lyrics) => (vec![lyrics], vec![]),
                None => (
                    vec![],
                    vec!["Better Lyrics: некоректна відповідь зі словами".into()],
                ),
            }
        }
        Ok(response) if response.status().as_u16() == 401 => (
            vec![],
            vec!["Better Lyrics: слова не в кеші сервісу; потрібен API-ключ".into()],
        ),
        Ok(response) if response.status().as_u16() == 404 => (vec![], vec![]),
        Ok(response) => (
            vec![],
            vec![format!("Better Lyrics HTTP {}", response.status().as_u16())],
        ),
        Err(_) => (vec![], vec!["Better Lyrics: помилка з’єднання".into()]),
    }
}

pub(super) async fn fetch_betterlyrics_fallback(
    track: &Track,
    client: &reqwest::Client,
    endpoint: &str,
    name: &str,
) -> ProviderResult {
    let response = client
        .get(endpoint)
        .query(&betterlyrics_query(track, false))
        .send()
        .await;
    #[cfg(debug_assertions)]
    match &response {
        Ok(response) => eprintln!("[lyrics-debug] {name}: HTTP {}", response.status().as_u16()),
        Err(_) => eprintln!("[lyrics-debug] {name}: connection error"),
    }
    match response {
        Ok(response) if response.status().is_success() => {
            let parsed = response
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|value| {
                    value
                        .get("lyrics")
                        .and_then(|v| v.as_str())
                        .and_then(|raw| alternative(name, raw))
                });
            match parsed {
                Some(lyrics) => (vec![lyrics], vec![]),
                None => (
                    vec![],
                    vec![format!("{name}: некоректна відповідь зі словами")],
                ),
            }
        }
        Ok(response) if response.status().as_u16() == 404 => (vec![], vec![]),
        Ok(response) if response.status().as_u16() == 401 => (
            vec![],
            vec!["Better Lyrics: слова не в кеші сервісу; потрібен API-ключ".into()],
        ),
        Ok(response) => (
            vec![],
            vec![format!("{name} HTTP {}", response.status().as_u16())],
        ),
        Err(_) => (vec![], vec![format!("{name}: помилка з’єднання")]),
    }
}

pub(super) async fn fetch_betterlyrics_chain(
    track: &Track,
    client: &reqwest::Client,
    base: &str,
) -> ProviderResult {
    let (found, mut errors) = fetch_betterlyrics(track, client, &format!("{base}/getLyrics")).await;
    if !found.is_empty() || track.title.trim().is_empty() && track.artist.trim().is_empty() {
        return (found, errors);
    }
    // A missing cached TTML entry need not mean the provider-specific caches
    // are empty. Avoid multiplying requests on connection/rate-limit errors.
    if !errors.is_empty()
        && !errors
            .iter()
            .any(|error| error.contains("потрібен API-ключ"))
    {
        return (found, errors);
    }
    let qq_url = format!("{base}/qq/getLyrics");
    let kugou_url = format!("{base}/kugou/getLyrics");
    let (qq, kugou) = tokio::join!(
        fetch_betterlyrics_fallback(track, client, &qq_url, "Better Lyrics · QQ"),
        fetch_betterlyrics_fallback(track, client, &kugou_url, "Better Lyrics · Kugou"),
    );
    let mut alternatives = qq.0;
    alternatives.extend(kugou.0);
    for error in qq.1.into_iter().chain(kugou.1) {
        if !errors.contains(&error) {
            errors.push(error);
        }
    }
    (alternatives, errors)
}

pub(super) fn prepare_alternatives(found: &mut Vec<LyricsAlternative>, duration_secs: f64) {
    for alt in found.iter_mut() {
        alt.sync_type = crate::braccato::effective_sync_type(alt);
        if alt.sync_type != LyricsSyncType::Plain {
            complete_timing(&mut alt.lyrics, (duration_secs.max(0.) * 1000.) as u64);
        }
    }
    crate::braccato::providers::normalize_alternatives(found);
}

pub(super) async fn fetch_primary(
    track: &Track,
    jwt: Option<String>,
    allow_interactive_auth: bool,
) -> (Vec<LyricsAlternative>, Vec<String>) {
    let mut found = vec![];
    let mut errors = vec![];

    let direct = track
        .video_id
        .as_deref()
        .or_else(|| track.path.strip_prefix("yt://"));
    let id = if let Some(id) = direct.filter(|id| valid_video_id(id)) {
        Some(id.to_string())
    } else {
        native::resolve_youtube_video_id(
            track.title.clone(),
            track.artist.clone(),
            Some(track.duration_secs),
        )
        .await
        .unwrap_or(None)
    };
    if let Some(id) = id {
        let authentication = match jwt
            .filter(|t| jwt_exp(t).is_some_and(|exp| exp > crate::services::now_ms() / 1000))
        {
            Some(jwt) => Ok(jwt),
            None if allow_interactive_auth => acquire_interactive_jwt().await,
            None => ensure_jwt().await,
        };
        match authentication {
            Ok(token) => {
                let params = v2_lyrics_form(track, &id, &token);
                let mut response = native::fetch_lyrics_get(params, Some(BASE.into())).await;
                if response.as_ref().is_err_and(|e| e == "v2/lyrics HTTP 401") {
                    invalidate_jwt(&token);
                    response = if allow_interactive_auth {
                        match acquire_interactive_jwt().await {
                            Ok(fresh) => {
                                native::fetch_lyrics_get(
                                    v2_lyrics_form(track, &id, &fresh),
                                    Some(BASE.into()),
                                )
                                .await
                            }
                            Err(error) => Err(error),
                        }
                    } else {
                        match JwtCache::load().token().filter(|fresh| fresh != &token) {
                            Some(fresh) => {
                                let retry = native::fetch_lyrics_get(
                                    v2_lyrics_form(track, &id, &fresh),
                                    Some(BASE.into()),
                                )
                                .await;
                                if retry.as_ref().is_err_and(|e| e == "v2/lyrics HTTP 401") {
                                    invalidate_jwt(&fresh);
                                }
                                retry
                            }
                            None => Err(MANUAL_AUTH_REQUIRED.into()),
                        }
                    };
                }
                match response {
                    Ok(Some(raw)) => found.extend(parse_lyrics_response(&raw)),
                    Err(e) => errors.push(e),
                    _ => {}
                }
            }
            Err(e) => errors.push(e),
        }
    }

    (found, errors)
}

pub(super) async fn acquire_interactive_jwt() -> Result<String, String> {
    let turnstile_token = crate::challenge::acquire().await?;
    let mut cache = JwtCache::load();
    cache.exchange(turnstile_token).await?;
    cache
        .token()
        .ok_or_else(|| "Dacubeking: перевірка не повернула чинний JWT".into())
}

pub(super) async fn kugou_json(mut response: reqwest::Response) -> Result<serde_json::Value, ()> {
    const MAX_BYTES: usize = 2_000_000;
    if response
        .content_length()
        .is_some_and(|size| size > MAX_BYTES as u64)
    {
        return Err(());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
        if bytes.len().saturating_add(chunk.len()) > MAX_BYTES {
            return Err(());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| ())
}

/// KuGou's public song and lyric lookup, using exact metadata and duration
/// matching so a cover or a different recording is not silently substituted.
pub(super) async fn fetch_kugou(
    track: &Track,
    client: &reqwest::Client,
    songs_base: &str,
    lyrics_base: &str,
) -> ProviderResult {
    let normalize = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let title = normalize(&track.title);
    let artist = normalize(&track.artist);
    if title.is_empty() || artist.is_empty() {
        return (vec![], vec![]);
    }
    let keyword = format!("{} - {}", track.title.trim(), track.artist.trim());
    let response = match client
        .get(format!("{songs_base}/api/v3/search/song"))
        .query(&[
            ("version", "9108"),
            ("plat", "0"),
            ("pagesize", "8"),
            ("showtype", "0"),
            ("keyword", keyword.as_str()),
        ])
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            return (
                vec![],
                vec![format!("KuGou HTTP {}", response.status().as_u16())],
            )
        }
        Err(_) => return (vec![], vec!["KuGou: помилка з’єднання".into()]),
    };
    let songs = match kugou_json(response).await {
        Ok(value) => value,
        Err(_) => return (vec![], vec!["KuGou: некоректна відповідь пошуку".into()]),
    };
    let song = songs
        .pointer("/data/info")
        .and_then(|value| value.as_array())
        .and_then(|songs| {
            songs.iter().take(8).find(|song| {
                let same_title = song
                    .get("songname")
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| normalize(v) == title);
                let same_artist = song
                    .get("singername")
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| normalize(v) == artist);
                let same_duration = !track.duration_secs.is_finite()
                    || track.duration_secs <= 0.0
                    || song
                        .get("duration")
                        .and_then(|v| v.as_f64())
                        .is_some_and(|v| (v - track.duration_secs).abs() <= 8.0);
                same_title && same_artist && same_duration
            })
        });
    let Some(hash) = song
        .and_then(|song| song.get("hash"))
        .and_then(|v| v.as_str())
        .filter(|hash| hash.len() == 32 && hash.bytes().all(|c| c.is_ascii_hexdigit()))
    else {
        return (vec![], vec![]);
    };
    let response = match client
        .get(format!("{lyrics_base}/search"))
        .query(&[
            ("ver", "1"),
            ("man", "yes"),
            ("client", "pc"),
            ("hash", hash),
        ])
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            return (
                vec![],
                vec![format!("KuGou HTTP {}", response.status().as_u16())],
            )
        }
        Err(_) => return (vec![], vec!["KuGou: помилка з’єднання".into()]),
    };
    let candidates = match kugou_json(response).await {
        Ok(value) => value,
        Err(_) => {
            return (
                vec![],
                vec!["KuGou: некоректна відповідь пошуку слів".into()],
            )
        }
    };
    let Some(candidate) = candidates
        .get("candidates")
        .and_then(|v| v.as_array())
        .and_then(|v| v.first())
    else {
        return (vec![], vec![]);
    };
    let id = candidate.get("id").and_then(|v| {
        v.as_u64()
            .map(|n| n.to_string())
            .or_else(|| v.as_str().map(str::to_string))
    });
    let key = candidate.get("accesskey").and_then(|v| v.as_str());
    let (Some(id), Some(key)) = (
        id.filter(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())),
        key.filter(|key| !key.is_empty() && key.len() <= 512),
    ) else {
        return (vec![], vec![]);
    };
    let response = match client
        .get(format!("{lyrics_base}/download"))
        .query(&[
            ("fmt", "lrc"),
            ("charset", "utf8"),
            ("client", "pc"),
            ("ver", "1"),
            ("id", id.as_str()),
            ("accesskey", key),
        ])
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            return (
                vec![],
                vec![format!("KuGou HTTP {}", response.status().as_u16())],
            )
        }
        Err(_) => return (vec![], vec!["KuGou: помилка з’єднання".into()]),
    };
    let decoded = kugou_json(response)
        .await
        .ok()
        .and_then(|value| {
            value
                .get("content")
                .and_then(|v| v.as_str())
                .filter(|text| text.len() <= 1_500_000)
                .map(str::to_string)
        })
        .and_then(|text| base64::engine::general_purpose::STANDARD.decode(text).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| alternative("KuGou", &text))
        .filter(|alt| alt.sync_type != LyricsSyncType::Plain);
    match decoded {
        Some(lyrics) => (vec![lyrics], vec![]),
        None => (
            vec![],
            vec!["KuGou: немає придатних синхронізованих слів".into()],
        ),
    }
}

pub(super) async fn fetch_unison(
    track: &Track,
    client: &reqwest::Client,
) -> (Vec<LyricsAlternative>, Vec<String>) {
    let mut found = vec![];
    let mut errors = vec![];

    if let Some(id) = crate::services::track_video_id(track) {
        match client
            .get(format!("https://unison.boidu.dev/lyrics/variants/{id}"))
            .query(&[("limit", "50")])
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                if let Ok(body) = response.json::<serde_json::Value>().await {
                    found.extend(parse_unison_versions(&body, id));
                }
            }
            Ok(response) if response.status().as_u16() >= 429 => {
                errors.push(format!("Unison HTTP {}", response.status()))
            }
            Err(_) => errors.push("Unison: помилка з’єднання".into()),
            _ => {}
        }
        if !found.is_empty() {
            return (found, errors);
        }
    }

    let mut variants = vec![vec![
        ("song", track.title.as_str()),
        ("artist", track.artist.as_str()),
    ]];
    if let Some(id) = crate::services::track_video_id(track) {
        variants.insert(0, vec![("v", id)]);
    }
    for query in variants {
        match client
            .get("https://unison.boidu.dev/lyrics")
            .query(&query)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => {
                if let Ok(v) = r.json::<serde_json::Value>().await {
                    if let Some(id) = v["data"]["videoId"]
                        .as_str()
                        .filter(|id| crate::services::video_id(id))
                    {
                        if let Ok(response) = client
                            .get(format!("https://unison.boidu.dev/lyrics/variants/{id}"))
                            .query(&[("limit", "50")])
                            .send()
                            .await
                        {
                            if response.status().is_success() {
                                if let Ok(body) = response.json::<serde_json::Value>().await {
                                    found.extend(parse_unison_versions(&body, id));
                                }
                            }
                        }
                        if !found.is_empty() {
                            break;
                        }
                    }
                    if let Some(raw) = v["data"]["lyrics"].as_str() {
                        if let Some(a) = alternative("Unison", raw) {
                            found.push(a);
                            break;
                        }
                    }
                }
            }
            Ok(r) if r.status().as_u16() >= 429 => {
                errors.push(format!("Unison HTTP {}", r.status()))
            }
            Err(_) => errors.push("Unison: помилка з’єднання".into()),
            _ => {}
        }
    }

    (found, errors)
}

pub(super) fn parse_unison_versions(
    body: &serde_json::Value,
    video_id: &str,
) -> Vec<LyricsAlternative> {
    if body["success"].as_bool() != Some(true) {
        return Vec::new();
    }
    body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .take(50)
        .filter(|item| {
            item["videoId"].as_str() == Some(video_id) && item["hidden"].as_bool() != Some(true)
        })
        .filter_map(|item| {
            item["lyrics"]
                .as_str()
                .and_then(|raw| alternative("Unison", raw))
        })
        .collect()
}

pub(super) async fn fetch_lrclib(
    track: &Track,
    client: &reqwest::Client,
) -> (Vec<LyricsAlternative>, Vec<String>) {
    let mut found = vec![];
    let mut errors = vec![];
    {
        match client
            .get("https://lrclib.net/api/get")
            .header("User-Agent", "PlayerVF/0.1")
            .query(&[
                ("track_name", &track.title),
                ("artist_name", &track.artist),
                ("album_name", &track.album),
                ("duration", &track.duration_secs.round().to_string()),
            ])
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => {
                if let Ok(v) = r.json::<serde_json::Value>().await {
                    for key in ["syncedLyrics", "plainLyrics"] {
                        if let Some(raw) = v[key].as_str() {
                            if let Some(a) = alternative("LRCLib", raw) {
                                found.push(a);
                            }
                        }
                    }
                }
            }
            Err(_) => errors.push("LRCLib: помилка з’єднання".into()),
            _ => {}
        }
    }
    // Search is necessary for streams whose browse row did not include a duration,
    // and for local files whose album spelling differs from the provider record.
    if !found.iter().any(|a| a.provider == "LRCLib") {
        if let Ok(response) = client
            .get("https://lrclib.net/api/search")
            .header("User-Agent", "PlayerVF/0.1")
            .query(&[("track_name", &track.title), ("artist_name", &track.artist)])
            .send()
            .await
        {
            if response.status().is_success() {
                if let Ok(records) = response.json::<Vec<serde_json::Value>>().await {
                    let norm = |s: &str| {
                        s.chars()
                            .filter(|c| c.is_alphanumeric())
                            .flat_map(char::to_lowercase)
                            .collect::<String>()
                    };
                    if let Some(value) = records.iter().find(|v| {
                        v["trackName"]
                            .as_str()
                            .is_some_and(|s| norm(s) == norm(&track.title))
                            && v["artistName"]
                                .as_str()
                                .is_some_and(|s| norm(s) == norm(&track.artist))
                            && (track.duration_secs <= 0.
                                || v["duration"]
                                    .as_f64()
                                    .is_some_and(|d| (d - track.duration_secs).abs() <= 5.))
                    }) {
                        for key in ["syncedLyrics", "plainLyrics"] {
                            if let Some(raw) = value[key].as_str() {
                                if let Some(a) = alternative("LRCLib", raw) {
                                    found.push(a);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    (found, errors)
}

pub(super) async fn fetch_captions(track: &Track) -> (Vec<LyricsAlternative>, Vec<String>) {
    let mut found = vec![];
    let mut errors = vec![];

    if let Some(id) = &track.video_id {
        match native::fetch_youtube_captions(id.clone(), Some("uk".into())).await {
            Ok(Some(c)) => {
                let raw = c
                    .lines
                    .iter()
                    .map(|l| {
                        format!(
                            "[{:02}:{:02}.{:03}]{}",
                            l.start_ms / 60000,
                            l.start_ms / 1000 % 60,
                            l.start_ms % 1000,
                            l.text
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if let Some(a) = alternative("YouTube", &raw) {
                    found.push(a);
                }
            }
            Err(e) => errors.push(e),
            _ => {}
        }
    }

    (found, errors)
}
