use super::*;
use std::sync::OnceLock;

pub async fn fetch(
    track: &Track,
    provider: &str,
    refresh: bool,
) -> Result<Vec<LyricsAlternative>, String> {
    fetch_with_progress(track, provider, refresh, |_| {}).await
}

/// Fetch lyrics exclusively through `vey-lrc` (plus local sidecar files when
/// running in automatic mode).
pub async fn fetch_with_progress(
    track: &Track,
    provider: &str,
    refresh: bool,
    mut progress: impl FnMut(Vec<LyricsAlternative>) + Send,
) -> Result<Vec<LyricsAlternative>, String> {
    let want_previous = refresh
        && matches!(
            provider,
            "" | "auto" | "unison" | "binimum" | "lrclib" | "qqmusic" | "qq" | "kugou"
        );
    let is_auto = matches!(provider, "" | "auto");
    let (previous, local) = if want_previous || is_auto {
        let track = track.clone();
        let (previous, early, local) = tokio::task::spawn_blocking(move || {
            let previous = want_previous.then(|| load_cache(&track)).flatten();
            if !refresh && is_auto {
                if let Some(cached) = load_cache(&track) {
                    return (previous, Some(cached), Vec::new());
                }
            }
            let mut local = Vec::new();
            if is_auto && !track.path.starts_with("yt://") {
                for ext in ["ttml", "lrc", "qrc", "srt", "vtt", "txt"] {
                    let path = std::path::Path::new(&track.path).with_extension(ext);
                    if let Ok(raw) = std::fs::read_to_string(path) {
                        if let Some(alt) = alternative("Локальний файл", &raw) {
                            local.push(alt);
                        }
                    }
                }
            }
            if !refresh
                && is_auto
                && local.iter().any(|alt| {
                    crate::vey_lrc_core::effective_sync_type(alt) != LyricsSyncType::Plain
                })
            {
                prepare_alternatives(&mut local, track.duration_secs);
                let _ = save_cache(&track, &local);
                return (previous, Some(local), Vec::new());
            }
            (previous, None, local)
        })
        .await
        .map_err(|e| e.to_string())?;
        if let Some(early) = early {
            return Ok(early);
        }
        (previous, local)
    } else {
        (None, Vec::new())
    };

    let (client, fast) = lrc_clients()?;
    let identity = candidate_identity_for_track(track);
    let previous_slice = previous.as_deref().unwrap_or(&[]);
    let mut last_emitted = 0usize;
    let mut found = Vec::new();
    let mut errors = Vec::new();
    match provider {
        "unison" => {
            let mut query = query_for_track(track);
            let mut meta = vey_lrc::TrackMeta::default();
            let _ = vey_lrc::resolve_query_context(fast, &mut query, &mut meta).await;
            match vey_lrc::fetch_unison(client, &query).await {
                Ok(items) => {
                    for item in items {
                        if let Some(alt) = convert_vey_lrc_alternative(&item, Some(&meta)) {
                            found.push(alt);
                        }
                    }
                }
                Err(error) => errors.push(format!("Unison: {}", error.message)),
            }
        }
        "binimum" => {
            let mut query = query_for_track(track);
            let mut meta = vey_lrc::TrackMeta::default();
            let _ = vey_lrc::resolve_query_context(fast, &mut query, &mut meta).await;
            match vey_lrc::fetch_binimum(client, &query).await {
                Ok(items) => {
                    for item in items {
                        if let Some(alt) = convert_vey_lrc_alternative(&item, Some(&meta)) {
                            found.push(alt);
                        }
                    }
                }
                Err(error) => errors.push(format!("Binimum: {}", error.message)),
            }
        }
        "lrclib" => {
            let mut query = query_for_track(track);
            let mut meta = vey_lrc::TrackMeta::default();
            let _ = vey_lrc::resolve_query_context(fast, &mut query, &mut meta).await;
            match vey_lrc::fetch_lrclib(client, &query).await {
                Ok(items) => {
                    for item in items {
                        if let Some(alt) = convert_vey_lrc_alternative(&item, Some(&meta)) {
                            found.push(alt);
                        }
                    }
                }
                Err(error) => errors.push(format!("LRCLib: {}", error.message)),
            }
        }
        "qqmusic" | "qq" => {
            let mut query = query_for_track(track);
            let mut meta = vey_lrc::TrackMeta::default();
            let _ = vey_lrc::resolve_query_context(fast, &mut query, &mut meta).await;
            match vey_lrc::fetch_qqmusic(client, &query).await {
                Ok(items) => {
                    for item in items {
                        if let Some(alt) = convert_vey_lrc_alternative(&item, Some(&meta)) {
                            found.push(alt);
                        }
                    }
                }
                Err(error) => errors.push(format!("QQ Music: {}", error.message)),
            }
        }
        "kugou" => {
            let mut query = query_for_track(track);
            let mut meta = vey_lrc::TrackMeta::default();
            let _ = vey_lrc::resolve_query_context(fast, &mut query, &mut meta).await;
            match vey_lrc::fetch_kugou(client, &query).await {
                Ok(items) => {
                    for item in items {
                        if let Some(alt) = convert_vey_lrc_alternative(&item, Some(&meta)) {
                            found.push(alt);
                        }
                    }
                }
                Err(error) => errors.push(format!("KuGou: {}", error.message)),
            }
        }
        _ => {
            let query = query_for_track(track);
            let duration_secs = track.duration_secs;
            match vey_lrc::resolve_lyrics_streaming(client, fast, query, |partial| {
                let (mut partial_found, _) = convert_vey_lrc_response(&partial, "auto");
                partial_found.extend(local.clone());
                partial_found = integrate_candidates(previous_slice, partial_found, &identity);
                prepare_alternatives(&mut partial_found, duration_secs);
                if partial_found.len() > last_emitted {
                    last_emitted = partial_found.len();
                    progress(partial_found);
                }
            })
            .await
            {
                Ok(response) => {
                    let (alts, errs) = convert_vey_lrc_response(&response, "auto");
                    found.extend(alts);
                    errors.extend(errs);
                }
                Err(error) => errors.push(error),
            }
        }
    }

    found.extend(local);
    // Text-accuracy orchestration runs on the untouched candidates,
    // before `prepare_alternatives` fills line durations. Previous
    // (cached) candidates are carried first and never overwritten; when
    // every fresh candidate fails validation the previous list is
    // returned unchanged. (Supersedes the old merge_refreshed step.)
    found = integrate_candidates(previous_slice, found, &identity);
    prepare_alternatives(&mut found, track.duration_secs);
    if !found.is_empty() && found.len() != last_emitted {
        progress(found.clone());
    }
    if found.is_empty() {
        return Err(if errors.is_empty() {
            "Слова не знайдено. Можна вставити власні.".into()
        } else {
            errors.join(" · ")
        });
    }
    let track = track.clone();
    let cached = found.clone();
    let _ = tokio::task::spawn_blocking(move || save_cache(&track, &cached)).await;
    Ok(found)
}

pub fn extract_track_urls(raw: &str) -> Option<Vec<String>> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect();
    if tokens.is_empty() {
        return None;
    }
    let mut urls = Vec::new();
    for token in tokens {
        vey_lrc::parse_track_url(&token)?;
        if !urls.contains(&token) {
            urls.push(token);
        }
    }
    Some(urls)
}

/// Fetch lyrics anchored to one or more pasted track URLs. Multiple YouTube
/// URLs are fetched in parallel, scored by consensus similarity, and the
/// winning video ID drives the `vey-lrc` provider pipeline.
pub async fn fetch_from_urls(
    track: &Track,
    urls: &[String],
) -> Result<Vec<LyricsAlternative>, String> {
    if urls.is_empty() {
        return Err("Вставте посилання на пісню або текст слів.".into());
    }
    let (client, fast) = lrc_clients()?;
    let mut yt_ids = Vec::new();
    let mut fallback_track_url = None;
    for raw in urls {
        let Some((service, id)) = vey_lrc::parse_track_url(raw) else {
            return Err("Непідтримуване посилання.".into());
        };
        if service == "youtube" {
            if !yt_ids.contains(&id) {
                yt_ids.push(id);
            }
        } else if fallback_track_url.is_none() {
            fallback_track_url = Some(raw.clone());
        }
    }

    let mut query = query_for_track(track);
    if !yt_ids.is_empty() {
        if yt_ids.len() > 1 || query.title.trim().is_empty() || query.artist.trim().is_empty() {
            let comparison =
                vey_lrc::compare_youtube_music_urls(client, &yt_ids, query.album.as_deref()).await;
            let best_id = (!comparison.best_video_id.is_empty())
                .then_some(comparison.best_video_id.clone())
                .or_else(|| yt_ids.first().cloned());
            query.video_id = best_id;
            if let Some(best) = comparison
                .best_candidate()
                .or_else(|| comparison.candidates.iter().find(|c| c.title.is_some()))
            {
                if query.title.trim().is_empty() {
                    if let Some(title) = best.title.as_deref() {
                        query.title = title.to_owned();
                    }
                }
                if query.artist.trim().is_empty() {
                    if let Some(artist) = best.artist.as_deref() {
                        query.artist = artist.to_owned();
                    }
                }
            }
        } else {
            query.video_id = yt_ids.into_iter().next();
        }
    } else if let Some(track_url) = fallback_track_url {
        query.track_url = Some(track_url);
    }

    let response = vey_lrc::resolve_lyrics(client, fast, query.clone()).await?;
    let (mut found, errors) = convert_vey_lrc_response(&response, "auto");
    let identity = CandidateTrackIdentity {
        title: if !response.query.title.trim().is_empty() {
            response.query.title.clone()
        } else {
            query.title.clone()
        },
        artist: if !response.query.artist.trim().is_empty() {
            response.query.artist.clone()
        } else {
            query.artist.clone()
        },
        album: response
            .query
            .album
            .clone()
            .or(query.album.clone())
            .unwrap_or_default(),
        has_video_id: response.query.video_id.is_some()
            || query.video_id.is_some()
            || crate::services::track_video_id(track).is_some(),
    };
    found = integrate_candidates(&[], found, &identity);
    prepare_alternatives(&mut found, track.duration_secs);
    if found.is_empty() {
        return Err(if errors.is_empty() {
            "Слова не знайдено. Можна вставити власні.".into()
        } else {
            errors.join(" · ")
        });
    }
    let track = track.clone();
    let cached = found.clone();
    let _ = tokio::task::spawn_blocking(move || save_cache(&track, &cached)).await;
    Ok(found)
}

fn lrc_clients() -> Result<(&'static reqwest::Client, &'static reqwest::Client), String> {
    static CLIENTS: OnceLock<Result<(reqwest::Client, reqwest::Client), String>> = OnceLock::new();
    CLIENTS
        .get_or_init(|| Ok((vey_lrc::http_client()?, vey_lrc::fast_client()?)))
        .as_ref()
        .map(|(client, fast)| (client, fast))
        .map_err(Clone::clone)
}

pub(super) fn query_for_track(track: &Track) -> vey_lrc::LyricsQuery {
    let duration_ms = (track.duration_secs.is_finite() && track.duration_secs > 0.0)
        .then(|| (track.duration_secs * 1000.0).round() as u64);
    // Local tags win; catalog metadata only fills blanks.
    let catalog = track.catalog_metadata.as_ref();
    let pick = |value: &str, fallback: Option<&String>| -> String {
        let value = value.trim();
        if !value.is_empty() {
            value.to_owned()
        } else {
            fallback.map(|f| f.trim().to_owned()).unwrap_or_default()
        }
    };
    let album_title = pick(&track.album, catalog.map(|c| &c.album));
    let album = (!album_title.is_empty()).then_some(album_title);
    let video_id = crate::services::track_video_id(track).map(str::to_owned);
    vey_lrc::LyricsQuery {
        title: pick(&track.title, catalog.map(|c| &c.title)),
        artist: pick(&track.artist, catalog.map(|c| &c.artist)),
        album,
        duration_ms,
        video_id,
        full: true,
        ..Default::default()
    }
}

pub(super) fn provider_label(provider: &str) -> &'static str {
    match provider {
        "unison" => "Unison",
        "binimum" => "Binimum",
        "lrclib" => "LRCLib",
        "qqmusic" => "QQ Music",
        "qqmusic-translation" => "QQ Music · Переклад",
        "qqmusic-romanization" => "QQ Music · Романізація",
        "kugou" => "KuGou",
        "musixmatch" => "Musixmatch",
        "apple music" | "applemusic" => "Apple Music",
        "netease" | "music163" => "NetEase",
        "youtube music" | "youtube-music" | "ytmusic" => "YouTube Music",
        "azlyrics" => "AZLyrics",
        _ => "vey-lrc",
    }
}

fn provider_matches_filter(requested: &str, vey_lrc_provider: &str) -> bool {
    match requested {
        "" | "auto" => true,
        "unison" => vey_lrc_provider == "unison",
        "binimum" => vey_lrc_provider == "binimum",
        "lrclib" => vey_lrc_provider == "lrclib",
        "qqmusic" | "qq" => vey_lrc_provider.starts_with("qqmusic"),
        "kugou" => vey_lrc_provider == "kugou",
        _ => false,
    }
}

fn convert_lrc_parsed(
    item: &vey_lrc::Alternative,
    meta: Option<&vey_lrc::TrackMeta>,
) -> Option<ParsedLyrics> {
    let parsed = item.lyrics.as_ref()?;
    let mut lines = Vec::with_capacity(parsed.lines.len());
    for line in &parsed.lines {
        let start_ms = line.start_ms.unwrap_or(0);
        let duration_ms = line
            .end_ms
            .map(|end| end.saturating_sub(start_ms))
            .unwrap_or(0);
        let parts = line
            .words
            .iter()
            .map(|word| LyricPart {
                start_time_explicit: true,
                start_ms: word.start_ms,
                duration_ms: word
                    .end_ms
                    .map(|end| end.saturating_sub(word.start_ms))
                    .unwrap_or(0),
                text: word.text.clone(),
                is_background: word.is_background || line.is_background,
                ..Default::default()
            })
            .collect();
        lines.push(LyricLine {
            agent: line.speaker.clone().unwrap_or_default(),
            start_ms,
            duration_ms,
            text: line.text.clone(),
            parts,
            ..Default::default()
        });
    }
    if lines.is_empty() {
        return None;
    }
    let mut result = ParsedLyrics {
        language: meta.and_then(|m| m.language.clone()),
        songwriters: meta.map(|m| m.songwriters.clone()).unwrap_or_default(),
        title: parsed.title.clone(),
        artist: parsed.artist.clone(),
        album: parsed.album.clone(),
        offset_ms: 0,
        lines,
    };
    enrich_parsed_metadata(&mut result, item, meta);
    Some(result)
}

fn enrich_parsed_metadata(
    lyrics: &mut ParsedLyrics,
    item: &vey_lrc::Alternative,
    meta: Option<&vey_lrc::TrackMeta>,
) {
    if lyrics.language.is_none() {
        lyrics.language = item
            .metadata
            .get("language")
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| meta.and_then(|m| m.language.clone()));
    }
    if lyrics.songwriters.is_empty() {
        if let Some(meta) = meta {
            lyrics.songwriters = meta.songwriters.clone();
        }
        if lyrics.songwriters.is_empty() {
            if let Some(list) = item
                .metadata
                .get("songwriters")
                .or_else(|| item.metadata.get("songwriter"))
                .and_then(serde_json::Value::as_array)
            {
                lyrics.songwriters = list
                    .iter()
                    .filter_map(|v| v.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
        }
    }
}

pub(super) fn convert_vey_lrc_alternative(
    item: &vey_lrc::Alternative,
    meta: Option<&vey_lrc::TrackMeta>,
) -> Option<LyricsAlternative> {
    let provider = provider_label(item.provider);
    let mut converted = (!item.ttml.trim().is_empty())
        .then(|| parse_payload(&item.ttml))
        .flatten()
        .or_else(|| {
            (!item.raw.trim().is_empty())
                .then(|| parse_payload(&item.raw))
                .flatten()
        })
        .map(|(mut lyrics, format, sync_type)| {
            enrich_parsed_metadata(&mut lyrics, item, meta);
            LyricsAlternative {
                provider: provider.into(),
                sync_type,
                format: format.into(),
                lyrics,

                ..Default::default()
            }
        })
        .or_else(|| {
            let lyrics = convert_lrc_parsed(item, meta)?;
            let sync_type = match item.sync_type {
                "richsync" => LyricsSyncType::RichSync,
                "wordsync" => LyricsSyncType::Word,
                "synced" => LyricsSyncType::Synced,
                _ => LyricsSyncType::Plain,
            };
            Some(LyricsAlternative {
                provider: provider.into(),
                sync_type,
                format: item.format.into(),
                lyrics,

                ..Default::default()
            })
        })?;
    converted.sync_type = crate::vey_lrc_core::effective_sync_type(&converted);
    carry_vey_lrc_provenance(&mut converted, item);
    (!converted.lyrics.lines.is_empty()).then_some(converted)
}

/// Carry provider provenance from a `vey-lrc` alternative into the vey
/// candidate: source URL, accuracy/reference metadata attached by engine
/// orchestration (`apply_candidate_validation`), and the claimed track
/// identity. Absent metadata stays `None` (unverified), never invented.
fn carry_vey_lrc_provenance(converted: &mut LyricsAlternative, item: &vey_lrc::Alternative) {
    if !item.source_url.trim().is_empty() {
        converted.source_url = Some(item.source_url.clone());
    }
    let meta_num = |key: &str| item.metadata.get(key).and_then(serde_json::Value::as_f64);
    let meta_str = |key: &str| {
        item.metadata
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    converted.word_accuracy = meta_num("word_accuracy");
    converted.sequence_similarity = meta_num("sequence_similarity");
    converted.reference_provider = meta_str("reference_provider");
    converted.validation_grade = meta_str("validation_grade");
    converted.track_title = converted
        .lyrics
        .title
        .clone()
        .or_else(|| meta_str("track_title"))
        .or_else(|| meta_str("song"))
        .or_else(|| meta_str("name"));
    converted.track_artist = converted
        .lyrics
        .artist
        .clone()
        .or_else(|| meta_str("track_artist"))
        .or_else(|| meta_str("artist"));
    converted.track_album = converted
        .lyrics
        .album
        .clone()
        .or_else(|| meta_str("track_album"))
        .or_else(|| meta_str("album"));
    // Unison attribution: `source_url` from vey-lrc points at the API
    // endpoint, so link the public song page instead. The submitter profile
    // is `/curator/<keyId>`; only build URLs from bare alphanumeric ids.
    if item.provider == "unison" {
        let submitter = item.metadata.get("submitter");
        converted.submitter = submitter
            .and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v["displayName"].as_str().map(str::to_owned))
            })
            .filter(|name| !name.trim().is_empty());
        let key_id = meta_str("submitter_key_id").or_else(|| {
            submitter
                .and_then(|v| v["keyId"].as_str())
                .map(str::to_owned)
        });
        if let Some(key_id) =
            key_id.filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            converted.submitter_url =
                Some(format!("https://unison.betterlyrics.org/curator/{key_id}"));
        }
        if let Some(video_id) = meta_str("videoId").filter(|id| {
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        }) {
            converted.source_url = Some(format!("https://unison.betterlyrics.org/song/{video_id}"));
        }
    }
}

pub(super) fn convert_vey_lrc_response(
    response: &vey_lrc::Response,
    requested_provider: &str,
) -> (Vec<LyricsAlternative>, Vec<String>) {
    let mut found = Vec::new();
    let mut seen_providers = std::collections::HashSet::new();
    for entry in &response.priority_order {
        if !provider_matches_filter(requested_provider, entry.provider)
            || !seen_providers.insert(entry.provider)
        {
            continue;
        }
        if let Some(items) = response.providers.get(entry.provider) {
            for item in items {
                if let Some(alt) = convert_vey_lrc_alternative(item, Some(&response.meta)) {
                    found.push(alt);
                }
            }
        }
    }
    for (provider, items) in &response.providers {
        if !provider_matches_filter(requested_provider, provider)
            || !seen_providers.insert(provider.as_str())
        {
            continue;
        }
        for item in items {
            if let Some(alt) = convert_vey_lrc_alternative(item, Some(&response.meta)) {
                found.push(alt);
            }
        }
    }
    let errors = response
        .errors
        .iter()
        .filter(|error| provider_matches_filter(requested_provider, error.provider))
        .map(|error| format!("{}: {}", provider_label(error.provider), error.message))
        .collect();
    // De-duplicate fresh alternatives semantically (same provider + same
    // normalized text, richest timing wins) so single-provider paths with
    // an empty existing list are safe too.
    let found = crate::vey_lrc_core::providers::dedup_alternatives(found);
    (found, errors)
}

pub(super) fn prepare_alternatives(found: &mut Vec<LyricsAlternative>, duration_secs: f64) {
    for alt in found.iter_mut() {
        alt.sync_type = crate::vey_lrc_core::effective_sync_type(alt);
        if alt.sync_type != LyricsSyncType::Plain {
            complete_timing(&mut alt.lyrics, (duration_secs.max(0.) * 1000.) as u64);
        }
    }
    crate::vey_lrc_core::providers::normalize_alternatives(found);
}

// ---------------------------------------------------------------------------
// Candidate-list orchestration (live app path).
//
// YouTube Music lyrics are the ground-truth reference when available;
// otherwise the best reliable fallback acts as reference (see
// `reference_rank`). Every other original-language candidate is validated
// by text only through the core contract
// `vey_lrc::validation::validate_lyrics_candidate` and accepted only at
// >=80% word accuracy AND >=80% sequence similarity. Timing metadata is
// preserved untouched on accepted candidates and never used for scoring.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub(super) struct CandidateTrackIdentity {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub has_video_id: bool,
}

pub(super) fn candidate_identity_for_track(track: &Track) -> CandidateTrackIdentity {
    let query = query_for_track(track);
    CandidateTrackIdentity {
        title: query.title,
        artist: query.artist,
        album: query.album.unwrap_or_default(),
        has_video_id: crate::services::track_video_id(track).is_some(),
    }
}

/// True when the candidate has at least one normalized word token.
/// Punctuation-only text normalizes to nothing and is malformed: it must
/// never become a reference or an accepted candidate.
fn candidate_has_words(alt: &LyricsAlternative) -> bool {
    !vey_lrc::validation::normalize_lyrics_text(&candidate_text(alt)).is_empty()
}

/// Plain lyric text: `line.text` only (parts carry timing, never read).
fn candidate_text(alt: &LyricsAlternative) -> String {
    alt.lyrics
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn normalize_identity_text(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

const IDENTITY_VERSION_WORDS: &[&str] = &[
    "live",
    "remix",
    "remaster",
    "remastered",
    "acoustic",
    "instrumental",
    "karaoke",
    "sped",
    "slowed",
    "nightcore",
    "extended",
    "unplugged",
    "orchestral",
    "reprise",
    "demo",
    "cover",
];

fn identity_version_tokens(title: &str) -> std::collections::BTreeSet<String> {
    let lowered = title.to_lowercase();
    let words: Vec<&str> = lowered
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut tokens = std::collections::BTreeSet::new();
    for pair in words.windows(2) {
        if pair == ["sped", "up"] || pair == ["radio", "edit"] {
            tokens.insert(format!("{} {}", pair[0], pair[1]));
        }
    }
    for word in words {
        if IDENTITY_VERSION_WORDS.contains(&word) {
            tokens.insert(word.to_owned());
        }
    }
    tokens
}

fn base_title_key(title: &str) -> String {
    // Strip parenthesized/bracketed suffixes and featuring credits for the
    // base-title comparison; version tokens are compared separately.
    let mut cleaned = String::new();
    let mut depth = 0usize;
    for c in title.chars() {
        match c {
            '(' | '[' | '（' | '［' => depth += 1,
            ')' | ']' | '）' | '］' => depth = depth.saturating_sub(1),
            _ if depth == 0 => cleaned.push(c),
            _ => {}
        }
    }
    let lowered = cleaned.to_lowercase();
    let cut = [" feat ", " feat.", " ft ", " ft.", " featuring ", " with "]
        .iter()
        .filter_map(|marker| lowered.find(marker))
        .min()
        .unwrap_or(lowered.len());
    // `with` only cuts when a featuring credit follows; keep titles intact
    // in the common case by requiring `with` to be past the first word.
    let cut = if lowered[..cut].trim().is_empty() {
        lowered.len()
    } else {
        cut
    };
    normalize_identity_text(&lowered[..cut])
}

/// Does this candidate claim the queried recording? Base title/artist must
/// match when claimed, album when both sides have one, and raw version
/// tokens (live/remix/...) must agree exactly.
fn candidate_matches_identity(alt: &LyricsAlternative, identity: &CandidateTrackIdentity) -> bool {
    let claimed_title = alt
        .track_title
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| alt.lyrics.title.as_deref().filter(|t| !t.trim().is_empty()));
    if let Some(title) = claimed_title {
        if !identity.title.trim().is_empty() {
            if base_title_key(title) != base_title_key(&identity.title) {
                return false;
            }
            if identity_version_tokens(title) != identity_version_tokens(&identity.title) {
                return false;
            }
        }
    }
    let claimed_artist = alt
        .track_artist
        .as_deref()
        .filter(|a| !a.trim().is_empty())
        .or_else(|| {
            alt.lyrics
                .artist
                .as_deref()
                .filter(|a| !a.trim().is_empty())
        });
    if let Some(artist) = claimed_artist {
        if !identity.artist.trim().is_empty() {
            let claimed = normalize_identity_text(artist);
            let wanted = normalize_identity_text(&identity.artist);
            if !(claimed == wanted || claimed.starts_with(&wanted) || wanted.starts_with(&claimed))
            {
                return false;
            }
        }
    }
    let claimed_album = alt
        .track_album
        .as_deref()
        .filter(|a| !a.trim().is_empty())
        .or_else(|| alt.lyrics.album.as_deref().filter(|a| !a.trim().is_empty()));
    if let Some(album) = claimed_album {
        if !identity.album.trim().is_empty() {
            let claimed = normalize_identity_text(album);
            let wanted = normalize_identity_text(&identity.album);
            let title_key = base_title_key(&identity.title);
            let is_single_release = |value: &str| {
                !title_key.is_empty()
                    && (value == title_key
                        || value == format!("{title_key}single")
                        || value == format!("{title_key}ep"))
            };
            let single_match = is_single_release(&claimed) || is_single_release(&wanted);
            if !single_match
                && !(claimed == wanted
                    || claimed.starts_with(&wanted)
                    || wanted.starts_with(&claimed))
            {
                return false;
            }
            if !single_match
                && identity_version_tokens(album) != identity_version_tokens(&identity.album)
            {
                return false;
            }
        }
    }
    true
}

fn is_derivative_candidate(alt: &LyricsAlternative) -> bool {
    let provider = alt.provider.to_lowercase();
    provider.contains("переклад")
        || provider.contains("романізація")
        || provider.contains("translation")
        || provider.contains("romanization")
}

/// Reference priority on display labels (lower is better). YouTube Music
/// is ground truth; a Unison candidate for a video-id track is the
/// YouTube-sourced proxy and ranks next (honestly labelled "Unison").
/// Otherwise spec-named reliable fallbacks outrank generic aggregators.
fn candidate_reference_rank(alt: &LyricsAlternative, identity: &CandidateTrackIdentity) -> u32 {
    match alt.provider.to_lowercase().trim() {
        "youtube music" | "ytmusic" | "youtube-music" => 0,
        "unison" if identity.has_video_id => 1,
        "musixmatch" => 2,
        "apple music" | "applemusic" => 3,
        "netease" => 4,
        "kugou" => 5,
        "binimum" => 6,
        "qq music" | "qqmusic" | "qq" => 7,
        "lrclib" => 8,
        "unison" => 9,
        "azlyrics" => 10,
        _ => 11,
    }
}

fn candidate_dedup_key(
    alt: &LyricsAlternative,
    identity: &CandidateTrackIdentity,
    normalized_text: &str,
) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in normalized_text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!(
        "{}|{}|{}|{}|{:016x}",
        alt.provider.to_lowercase(),
        base_title_key(&identity.title),
        normalize_identity_text(&identity.artist),
        identity_version_tokens(&identity.title)
            .into_iter()
            .collect::<Vec<_>>()
            .join(","),
        hash,
    )
}

fn grade_label(word_accuracy: f64, sequence_similarity: f64) -> &'static str {
    let weaker = word_accuracy.min(sequence_similarity);
    if weaker >= 95.0 {
        "excellent"
    } else if weaker >= 90.0 {
        "high-confidence"
    } else if weaker >= 80.0 {
        "acceptable"
    } else {
        "reject"
    }
}

/// Merge fresh candidates into the candidate list.
///
/// - `existing` entries come first. They are semantically de-duplicated
///   among themselves first (same provider + normalized text: richest
///   timing wins, see `providers::dedup_alternatives`), and fresh
///   candidates never overwrite the chosen existing entries.
/// - With a suitable reference, only the reference and candidates passing
///   the core >=80%/>=80% text validation (and the track-identity check)
///   are appended, de-duplicated by provider+track identity+text hash.
///   Derivative (translation/romanization) candidates are excluded from
///   validation and retained unverified, preserving existing behaviour.
/// - With no suitable reference, nothing is claimed verified: the
///   (de-duplicated) existing list is returned when non-empty, otherwise
///   fresh candidates pass through unverified (accuracy fields stay `None`).
/// - Malformed candidates (empty text) are dropped when a reference
///   exists; one bad candidate never rejects its neighbours.
pub(super) fn integrate_candidates(
    existing: &[LyricsAlternative],
    fresh: Vec<LyricsAlternative>,
    identity: &CandidateTrackIdentity,
) -> Vec<LyricsAlternative> {
    let reference_idx = fresh
        .iter()
        .enumerate()
        .filter(|(_, alt)| {
            !is_derivative_candidate(alt)
                && candidate_has_words(alt)
                && candidate_matches_identity(alt, identity)
        })
        .min_by_key(|(_, alt)| candidate_reference_rank(alt, identity))
        .map(|(idx, _)| idx);
    let Some(reference_idx) = reference_idx else {
        if !existing.is_empty() {
            // Even with no suitable reference, the existing list itself is
            // de-duplicated semantically (richest variant per
            // provider+text key) instead of being returned verbatim.
            return crate::vey_lrc_core::providers::dedup_alternatives(existing.to_vec());
        }
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for mut alt in fresh {
            let normalized = vey_lrc::validation::normalize_lyrics_text(&candidate_text(&alt));
            if normalized.is_empty() {
                continue;
            }
            if !seen.insert(candidate_dedup_key(&alt, identity, &normalized)) {
                continue;
            }
            alt.validation_grade = Some("unverified".into());
            out.push(alt);
        }
        return out;
    };

    let reference_text = candidate_text(&fresh[reference_idx]);
    let reference_provider = fresh[reference_idx].provider.clone();
    // Seed from a semantically de-duplicated copy of `existing` (richest
    // variant per provider+text key wins). Fresh candidates still never
    // overwrite the chosen existing entries: the `seen` set below is
    // seeded from this deduped list, so a fresh twin is dropped and the
    // existing one in that slot is kept untouched.
    let mut result: Vec<LyricsAlternative> =
        crate::vey_lrc_core::providers::dedup_alternatives(existing.to_vec());
    let mut seen: std::collections::HashSet<String> = result
        .iter()
        .map(|alt| {
            candidate_dedup_key(
                alt,
                identity,
                &vey_lrc::validation::normalize_lyrics_text(&candidate_text(alt)),
            )
        })
        .collect();
    for (idx, mut alt) in fresh.into_iter().enumerate() {
        if idx == reference_idx {
            alt.word_accuracy = Some(100.0);
            alt.sequence_similarity = Some(100.0);
            alt.reference_provider = Some(reference_provider.clone());
            alt.validation_grade = Some("excellent".into());
            let normalized = vey_lrc::validation::normalize_lyrics_text(&reference_text);
            if seen.insert(candidate_dedup_key(&alt, identity, &normalized)) {
                result.push(alt);
            }
            continue;
        }
        if is_derivative_candidate(&alt) {
            let normalized = vey_lrc::validation::normalize_lyrics_text(&candidate_text(&alt));
            if normalized.is_empty() {
                continue;
            }
            alt.validation_grade = Some("unverified".into());
            if seen.insert(candidate_dedup_key(&alt, identity, &normalized)) {
                result.push(alt);
            }
            continue;
        }
        let text = candidate_text(&alt);
        if vey_lrc::validation::normalize_lyrics_text(&text).is_empty()
            || !candidate_matches_identity(&alt, identity)
        {
            continue;
        }
        let validation = vey_lrc::validation::validate_lyrics_candidate(&reference_text, &text);
        if !validation.accepted {
            continue;
        }
        if !seen.insert(candidate_dedup_key(
            &alt,
            identity,
            &validation.normalized_candidate,
        )) {
            continue;
        }
        alt.word_accuracy = Some(validation.word_accuracy);
        alt.sequence_similarity = Some(validation.sequence_similarity);
        alt.reference_provider = Some(reference_provider.clone());
        alt.validation_grade =
            Some(grade_label(validation.word_accuracy, validation.sequence_similarity).to_owned());
        result.push(alt);
    }
    result
}
