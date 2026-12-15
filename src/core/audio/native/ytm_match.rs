use super::*;
/// Comma-joined renderer keys of each top-level section (diagnostics only).
pub(super) fn youtubei_section_kinds(json: &serde_json::Value) -> String {
    json.pointer(
        "/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents",
    )
    .and_then(|contents| contents.as_array())
    .map(|sections| {
        sections
            .iter()
            .map(|section| {
                section
                    .as_object()
                    .and_then(|obj| obj.keys().next().map(String::as_str))
                    .unwrap_or("?")
            })
            .collect::<Vec<_>>()
            .join(",")
    })
    .unwrap_or_else(|| "no-section-list".to_string())
}

/// Plain text of a {"runs":[...]} or {"simpleText":...} node.
pub(super) fn ytm_text(value: &serde_json::Value) -> String {
    if let Some(simple) = value.get("simpleText").and_then(|text| text.as_str()) {
        return simple.to_string();
    }
    runs_text(value)
}

pub(super) fn ytm_watch_id(value: &serde_json::Value) -> Option<String> {
    let watch = value
        .get("watchEndpoint")
        .or_else(|| {
            value
                .get("playNavigationEndpoint")
                .and_then(|e| e.get("watchEndpoint"))
        })
        .or_else(|| {
            value
                .get("navigationEndpoint")
                .and_then(|e| e.get("watchEndpoint"))
        })?;
    let id = watch.get("videoId")?.as_str()?;
    if id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Some(id.to_string())
    } else {
        None
    }
}

pub(super) fn ytm_runs(value: &serde_json::Value) -> Vec<serde_json::Value> {
    value
        .get("runs")
        .and_then(|runs| runs.as_array())
        .cloned()
        .unwrap_or_default()
}

pub(super) fn ytm_run_text(run: &serde_json::Value) -> &str {
    run.get("text").and_then(|text| text.as_str()).unwrap_or("")
}

/// Meaningful subtitle run texts: separators and type words dropped, since
/// the artist is rarely the first run. YouTube Music localizes the type word,
/// so non-Latin locales ("Пісня", "Відео", "Трек", …) are listed too.
pub(super) fn ytm_subtitle_texts(subtitle: &serde_json::Value) -> Vec<String> {
    const TYPE_WORDS: &[&str] = &[
        "song",
        "video",
        "artist",
        "album",
        "playlist",
        "single",
        "ep",
        "radio",
        // Cyrillic (uk/ru) localization of the same type words.
        "пісня",
        "пісні",
        "відео",
        "трек",
        "треки",
        "альбом",
        "сингл",
        "радіо",
        "песня",
        "песни",
        "видео",
        "альбом",
        "сингл",
        "радио",
    ];
    ytm_runs(subtitle)
        .iter()
        .map(ytm_run_text)
        .filter(|text| {
            let trimmed = text.trim();
            let lower = trimmed.to_lowercase();
            let statistic = trimmed.chars().next().is_some_and(char::is_numeric)
                && [
                    "view",
                    "play",
                    "listener",
                    "subscriber",
                    "перегляд",
                    "просмотр",
                ]
                .iter()
                .any(|unit| lower.contains(unit));
            !trimmed.is_empty()
                && !statistic
                && !(trimmed.contains(':') && parse_yt_length(trimmed).is_some())
                && trimmed != "•"
                && trimmed != "·"
                && !TYPE_WORDS.contains(&trimmed.to_lowercase().as_str())
        })
        .map(str::to_string)
        .collect()
}

/// One musicTwoRowItemRenderer tile (Videos shelf: official/lyric videos —
/// prime lyrics-videoId sources when the song entity is missing).
pub(super) fn parse_ytm_video_tile(
    renderer: &serde_json::Value,
    song_norm: &str,
    artist_norm: &str,
) -> Option<(String, Option<f64>)> {
    let title = ytm_text(renderer.get("title").unwrap_or(&serde_json::Value::Null));
    let subtitle_texts =
        ytm_subtitle_texts(renderer.get("subtitle").unwrap_or(&serde_json::Value::Null));
    if !texts_match(&normalize_search_text(&title), song_norm)
        || !subtitle_texts
            .iter()
            .any(|text| texts_match(&normalize_search_text(text), artist_norm))
    {
        return None;
    }
    let id = ytm_watch_id(
        renderer
            .get("navigationEndpoint")
            .unwrap_or(&serde_json::Value::Null),
    )
    .or_else(|| {
        renderer
            .get("overlay")
            .and_then(|overlay| overlay.get("musicItemThumbnailOverlayRenderer"))
            .and_then(|overlay| overlay.get("content"))
            .and_then(|content| content.get("musicPlayButtonRenderer"))
            .and_then(|button| button.get("playNavigationEndpoint"))
            .and_then(ytm_watch_id)
    });
    // Tiles rarely carry a usable length — duration ranking skips them
    // gracefully (rank_ids treats missing lengths as page-order fallback).
    id.map(|id| (id, None))
}

/// Pure extraction of matching (id, length) pairs from a YouTube Music
/// search response: top-result card + song shelf. True music entities —
/// the ids lyrics backends actually index.
pub(super) fn parse_ytm_results(
    json: &serde_json::Value,
    song: &str,
    artist: &str,
) -> Vec<(String, Option<f64>)> {
    let song_norm = normalize_search_text(song);
    let artist_norm = normalize_search_text(artist);
    let mut out = Vec::new();
    let sections = json
        .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(|contents| contents.as_array());
    let sections = match sections {
        Some(sections) => sections,
        None => return out,
    };
    for section in sections {
        // Top-result card.
        if let Some(card) = section.get("musicCardShelfRenderer") {
            let title = card.get("title").map(ytm_text).unwrap_or_default();
            let subtitle_texts =
                ytm_subtitle_texts(card.get("subtitle").unwrap_or(&serde_json::Value::Null));
            let card_artist_ok = subtitle_texts
                .iter()
                .any(|text| texts_match(&normalize_search_text(text), &artist_norm));
            let id = card
                .get("title")
                .and_then(|title| title.get("runs"))
                .and_then(|runs| runs.as_array())
                .and_then(|runs| runs.iter().filter_map(|run| ytm_watch_id(run)).next())
                .or_else(|| ytm_watch_id(card));
            if let Some(id) = id {
                if texts_match(&normalize_search_text(&title), &song_norm) && card_artist_ok {
                    out.push((id, None));
                }
            }
            // Songs listed under the top-result card.
            if let Some(contents) = card
                .get("contents")
                .and_then(|contents| contents.as_array())
            {
                for item in contents {
                    if let Some(row) = item.get("musicResponsiveListItemRenderer") {
                        let columns = row
                            .get("flexColumns")
                            .and_then(|columns| columns.as_array());
                        let columns = match columns {
                            Some(columns) => columns,
                            None => continue,
                        };
                        let column_text = |index: usize| {
                            columns
                                .get(index)
                                .and_then(|column| {
                                    column.get("musicResponsiveListItemFlexColumnRenderer")
                                })
                                .and_then(|column| column.get("text"))
                                .map(ytm_text)
                                .unwrap_or_default()
                        };
                        let row_title = column_text(0);
                        let row_subtitle_texts = columns
                            .get(1)
                            .and_then(|column| {
                                column.get("musicResponsiveListItemFlexColumnRenderer")
                            })
                            .and_then(|column| column.get("text"))
                            .map(|text| ytm_subtitle_texts(text))
                            .unwrap_or_default();
                        let row_artist_ok = row_subtitle_texts
                            .iter()
                            .any(|text| texts_match(&normalize_search_text(text), &artist_norm));
                        if !texts_match(&normalize_search_text(&row_title), &song_norm)
                            || !row_artist_ok
                        {
                            continue;
                        }
                        let row_id = row
                            .get("overlay")
                            .and_then(|overlay| overlay.get("musicItemThumbnailOverlayRenderer"))
                            .and_then(|overlay| overlay.get("content"))
                            .and_then(|content| content.get("musicPlayButtonRenderer"))
                            .and_then(|button| button.get("playNavigationEndpoint"))
                            .and_then(ytm_watch_id);
                        let row_length = row
                            .get("fixedColumns")
                            .and_then(|columns| columns.as_array())
                            .and_then(|columns| columns.first())
                            .and_then(|column| {
                                column.get("musicResponsiveListItemFixedColumnRenderer")
                            })
                            .and_then(|column| column.get("text"))
                            .map(ytm_text)
                            .and_then(|text| parse_yt_length(&text));
                        if let Some(row_id) = row_id {
                            out.push((row_id, row_length));
                        }
                    }
                }
            }
        }
        // Song shelf rows.
        if let Some(shelf) = section.get("musicShelfRenderer") {
            let items = shelf
                .get("contents")
                .and_then(|contents| contents.as_array());
            let items = match items {
                Some(items) => items,
                None => continue,
            };
            for item in items {
                if let Some(tile) = item.get("musicTwoRowItemRenderer") {
                    if let Some(found) = parse_ytm_video_tile(tile, &song_norm, &artist_norm) {
                        out.push(found);
                    }
                    continue;
                }
                let renderer = match item.get("musicResponsiveListItemRenderer") {
                    Some(renderer) => renderer,
                    None => continue,
                };
                let columns = renderer
                    .get("flexColumns")
                    .and_then(|columns| columns.as_array());
                let columns = match columns {
                    Some(columns) => columns,
                    None => continue,
                };
                let column_text = |index: usize| {
                    columns
                        .get(index)
                        .and_then(|column| column.get("musicResponsiveListItemFlexColumnRenderer"))
                        .and_then(|column| column.get("text"))
                        .map(ytm_text)
                        .unwrap_or_default()
                };
                let title = column_text(0);
                let subtitle_texts = columns
                    .get(1)
                    .and_then(|column| column.get("musicResponsiveListItemFlexColumnRenderer"))
                    .and_then(|column| column.get("text"))
                    .map(|text| ytm_subtitle_texts(text))
                    .unwrap_or_default();
                let row_artist_ok = subtitle_texts
                    .iter()
                    .any(|text| texts_match(&normalize_search_text(text), &artist_norm));
                let id = renderer
                    .get("overlay")
                    .and_then(|overlay| overlay.get("musicItemThumbnailOverlayRenderer"))
                    .and_then(|overlay| overlay.get("content"))
                    .and_then(|content| content.get("musicPlayButtonRenderer"))
                    .and_then(|button| button.get("playNavigationEndpoint"))
                    .and_then(ytm_watch_id);
                let length = renderer
                    .get("fixedColumns")
                    .and_then(|columns| columns.as_array())
                    .and_then(|columns| columns.first())
                    .and_then(|column| column.get("musicResponsiveListItemFixedColumnRenderer"))
                    .and_then(|column| column.get("text"))
                    .map(ytm_text)
                    .and_then(|text| parse_yt_length(&text));
                if let (Some(id), true) = (
                    id,
                    texts_match(&normalize_search_text(&title), &song_norm) && row_artist_ok,
                ) {
                    out.push((id, length));
                }
            }
        }
    }
    out
}

/// YouTube Music search via Innertube WEB_REMIX: true music entities (what
/// the lyrics backends index). Songs filter first, unfiltered fallback.
pub(super) async fn ytm_search_ids(
    client: &reqwest::Client,
    song: &str,
    artist: &str,
    query: &str,
) -> Vec<(String, Option<f64>)> {
    // Songs-filter chip; falls back to an unfiltered search below.
    const SONGS_FILTER: &str = "EgWKAQIIAWoQEAMQBBAJEAoQEAoMEAkQChAFEAM=";
    let auth = youtube_auth(client).await;
    let visitor = auth.visitor.clone();
    let version = YT_REMIX_VERSION;
    for params in [Some(SONGS_FILTER), None] {
        let mut body = serde_json::json!({
            "context": innertube_context("WEB_REMIX", &version, visitor.as_deref()),
            "query": query,
        });
        if let Some(filter) = params {
            body["params"] = serde_json::Value::String(filter.to_string());
        }
        let mut req = client
            .post(format!(
                "https://music.youtube.com/youtubei/v1/search?key={}&prettyPrint=false",
                auth.api_key
            ))
            .header("User-Agent", YT_UA)
            .header("Content-Type", "application/json")
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("x-youtube-client-name", "67")
            .header("x-youtube-client-version", YT_REMIX_VERSION)
            .header("sec-ch-ua-full-version", YT_SEC_CH_UA_FULL);
        if let Some(data) = visitor.as_deref() {
            req = req.header("X-Goog-Visitor-Id", data);
        }
        let res = match req.json(&body).send().await {
            Ok(res) => res,
            Err(_) => continue,
        };
        if !res.status().is_success() {
            let status = res.status();
            let snippet: String = res
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect();
            eprintln!(
                "[yt-search] ytm HTTP {status} key=..{} body={snippet:?}",
                &auth.api_key[auth.api_key.len().saturating_sub(4)..]
            );
            continue;
        }
        match res.json::<serde_json::Value>().await {
            Ok(json) => {
                let found = parse_ytm_results(&json, song, artist);
                if !found.is_empty() {
                    return found;
                }
                eprintln!(
                    "[yt-search] ytm empty hasShelf={}",
                    json.to_string().contains("musicShelfRenderer")
                );
            }
            Err(_) => {
                eprintln!("[yt-search] ytm bad json");
                continue;
            }
        }
    }
    Vec::new()
}

/// True when the candidate carries a length within tolerance of expected.
pub(super) fn duration_fit(
    candidates: &[(String, Option<f64>)],
    id: &str,
    expected_secs: Option<f64>,
) -> bool {
    let exp = match expected_secs.filter(|exp| *exp > 0.0) {
        Some(exp) => exp,
        None => return false,
    };
    let tol = (exp * 0.06).max(8.0);
    candidates
        .iter()
        .find(|(candidate_id, _)| candidate_id == id)
        .and_then(|(_, len)| *len)
        .map(|duration| (duration - exp).abs() <= tol)
        .unwrap_or(false)
}

pub(super) fn feat_cleaned_query(song_trimmed: &str, artist_trimmed: &str) -> Option<String> {
    let clean_song = song_trimmed
        .split("feat")
        .next()
        .unwrap_or(song_trimmed)
        .split("ft.")
        .next()
        .unwrap_or(song_trimmed)
        .trim();
    if clean_song != song_trimmed {
        Some(format!("{clean_song} {artist_trimmed}").trim().to_string())
    } else {
        None
    }
}

pub(super) async fn youtube_search_pages(
    client: &reqwest::Client,
    song: &str,
    artist: &str,
    query: &str,
    clean_query: Option<&str>,
) -> Vec<(String, Option<f64>)> {
    let mut out = search_page_ids(
        client,
        &format!(
            "https://www.youtube.com/results?search_query={}",
            urlencoding_fallback(query)
        ),
        song,
        artist,
    )
    .await;
    out.extend(
        search_page_ids(
            client,
            &format!(
                "https://music.youtube.com/search?q={}",
                urlencoding_fallback(query)
            ),
            song,
            artist,
        )
        .await,
    );
    if let Some(clean) = clean_query {
        out.extend(
            search_page_ids(
                client,
                &format!(
                    "https://www.youtube.com/results?search_query={}",
                    urlencoding_fallback(clean)
                ),
                song,
                artist,
            )
            .await,
        );
    }
    out
}

/// Ranked candidate videoIds for a track (duration fits first). Backs the
/// "try next video match" button when the top pick yields weak lyrics.

pub async fn resolve_youtube_video_ids(
    song: String,
    artist: String,
    duration_secs: Option<f64>,
    limit: Option<usize>,
) -> Result<Vec<String>, String> {
    let limit = limit.unwrap_or(5).clamp(1, 10);
    let song_trimmed = song.trim().to_string();
    let artist_trimmed = artist.trim().to_string();
    let q = if artist_trimmed.is_empty() {
        song_trimmed.clone()
    } else {
        format!("{song_trimmed} {artist_trimmed}")
    };
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let clean_q = feat_cleaned_query(&song_trimmed, &artist_trimmed);
    let mut all = ytm_search_ids(&client, &song, &artist, &q).await;
    all.extend(youtubei_search_ids(&client, &song, &artist, &q).await);
    if all.is_empty() {
        all.extend(youtube_search_pages(&client, &song, &artist, &q, clean_q.as_deref()).await);
    }
    let ids = rank_ids(&all, duration_secs, limit);
    eprintln!(
        "[yt-search] many q=\"{q}\" candidates={} returned={}",
        all.len(),
        ids.len()
    );
    Ok(ids)
}

pub async fn resolve_youtube_video_id(
    song: String,
    artist: String,
    duration_secs: Option<f64>,
) -> Result<Option<String>, String> {
    let song_trimmed = song.trim().to_string();
    let artist_trimmed = artist.trim().to_string();
    let q = if artist_trimmed.is_empty() {
        song_trimmed.clone()
    } else {
        format!("{song_trimmed} {artist_trimmed}")
    };
    if q.is_empty() {
        return Ok(None);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let clean_q = feat_cleaned_query(&song_trimmed, &artist_trimmed);

    // Strategy 0: YouTube Music entities first (what lyrics backends index),
    // then structured YouTube search — reliable title/byline/length.
    // A duration-verified fit (or any match when no duration is known) wins
    // immediately, so the common case costs small JSON calls, not pages.
    let mut api = ytm_search_ids(&client, &song, &artist, &q).await;
    api.extend(youtubei_search_ids(&client, &song, &artist, &q).await);
    let quick = rank_ids(&api, duration_secs, 1).into_iter().next();
    let quick_ok = quick
        .as_deref()
        .map(|id| duration_fit(&api, id, duration_secs))
        .unwrap_or(false);
    if quick.is_some() && (quick_ok || duration_secs.filter(|exp| *exp > 0.0).is_none()) {
        eprintln!(
            "[yt-search] single q=\"{q}\" via=structured picked={}",
            quick.as_deref().unwrap_or("none")
        );
        return Ok(quick);
    }

    // Strategies 1-3: HTML search pages (also backstop a blocked youtubei).
    // NOTE: no blind first-videoId fallback — an unrelated id poisons the
    // lyrics lookup (and its 30-day cache) worse than an honest NotFound.
    let mut all = api;
    let api_len = all.len();
    all.extend(youtube_search_pages(&client, &song, &artist, &q, clean_q.as_deref()).await);
    let picked = rank_ids(&all, duration_secs, 1).into_iter().next();
    eprintln!(
        "[yt-search] single q=\"{q}\" via=pages api={api_len} total={} picked={}",
        all.len(),
        picked.as_deref().unwrap_or("none")
    );
    Ok(picked)
}

pub(super) fn urlencoding_fallback(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ── YouTube Music login ───────────────────────────────────────────────────────

/// YouTube Music itself, opened in the system browser. This is the only
/// login entry Vey hands to a browser: a hand-assembled
/// `accounts.google.com/v3/signin/accountchooser` URL lacks the page-issued
/// `dsh` token and Google answers it with "This browser or app might not be
/// secure" — the page's own Sign in button always carries a valid token.
/// Google owns the whole login flow; Vey sends no credentials.
pub(crate) const YTM_LOGIN_URL: &str = "https://music.youtube.com/";

/// Opens YouTube Music in the user's default browser. After the user signs
/// in there, `pair_with_browser_session` adopts that browser session as the
/// Vey-paired YouTube Music account (the "callback" half of the flow).
pub fn open_ytm_login() -> Result<(), String> {
    open_url(YTM_LOGIN_URL)
}

pub fn open_url(url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "Invalid URL".to_string())?;
    if !matches!(parsed.scheme(), "https" | "http")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Invalid browser URL".into());
    }
    #[cfg(target_os = "android")]
    {
        crate::android::open_url(url)
    }
    #[cfg(target_os = "windows")]
    {
        // ShellExecuteW "open" goes through the default browser association
        // (rundll32's FileProtocolHandler is deprecated and silently no-ops
        // on some Windows 11 setups).
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let url_w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let op_w: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op_w.as_ptr()),
                PCWSTR(url_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (result.0 as isize) > 32 {
            return Ok(());
        }
        return Err(format!(
            "Could not open the system browser (ShellExecute {})",
            result.0 as isize
        ));
    }
    #[cfg(all(not(target_os = "android"), not(target_os = "windows")))]
    {
        let mut command = if cfg!(target_os = "macos") {
            std::process::Command::new("open")
        } else {
            std::process::Command::new("xdg-open")
        };
        command
            .arg(url)
            .spawn()
            .map(drop)
            .map_err(|error| format!("Could not open the system browser: {error}"))
    }
}

// ── Entry ─────────────────────────────────────────────────────────────────────
