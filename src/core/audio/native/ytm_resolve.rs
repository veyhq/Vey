use super::*;

/// Extract a JSON array/object starting at `from` (must point at `[`/`{`),
/// respecting strings and backslash escapes.
fn extract_json_bracket(html: &str, from: usize) -> Option<String> {
    let bytes = html.as_bytes();
    if from >= bytes.len() {
        return None;
    }
    let open = bytes[from];
    let close = if open == b'[' {
        b']'
    } else if open == b'{' {
        b'}'
    } else {
        return None;
    };
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escape = false;
    let mut i = from;
    while i < bytes.len() {
        let c = bytes[i];
        if in_str {
            if escape {
                escape = false;
            } else if c == b'\\' {
                escape = true;
            } else if c == b'"' {
                in_str = false;
            }
        } else if c == b'"' {
            in_str = true;
        } else if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                // from/i both sit on ASCII brackets: char boundaries are safe.
                return Some(html[from..=i].to_string());
            }
        }
        i += 1;
    }
    None
}

pub(super) fn normalize_search_text(s: &str) -> String {
    let mut raw = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_alphanumeric() {
            for l in c.to_lowercase() {
                raw.push(l);
            }
        } else if c.is_whitespace() {
            raw.push(' ');
        }
    }
    let filler = [
        "topic", "official", "video", "audio", "lyric", "lyrics", "clip", "hq", "mv", "mvs",
    ];
    raw.split_whitespace()
        .map(|w| w.to_lowercase())
        .filter(|w| !filler.iter().any(|f| *f == w.as_str()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Transliterate Cyrillic to Latin (Russian + Ukrainian + Belarusian).
/// Input is expected lowercased already; Latin chars pass through, so the
/// function is safe to apply to either side of a comparison.
pub(super) fn transliterate_cyrillic_to_latin(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        let latin: Option<&str> = match c {
            'а' => Some("a"),
            'б' => Some("b"),
            'в' => Some("v"),
            'г' => Some("g"),
            'д' => Some("d"),
            'е' => Some("e"),
            'ё' => Some("yo"),
            'ж' => Some("zh"),
            'з' => Some("z"),
            'и' => Some("i"),
            'й' => Some("y"),
            'к' => Some("k"),
            'л' => Some("l"),
            'м' => Some("m"),
            'н' => Some("n"),
            'о' => Some("o"),
            'п' => Some("p"),
            'р' => Some("r"),
            'с' => Some("s"),
            'т' => Some("t"),
            'у' => Some("u"),
            'ф' => Some("f"),
            'х' => Some("kh"),
            'ц' => Some("ts"),
            'ч' => Some("ch"),
            'ш' => Some("sh"),
            'щ' => Some("shch"),
            'ъ' => Some(""),
            'ы' => Some("y"),
            'ь' => Some(""),
            'э' => Some("e"),
            'ю' => Some("yu"),
            'я' => Some("ya"),
            'і' => Some("i"),
            'ї' => Some("yi"),
            'є' => Some("ye"),
            'ґ' => Some("g"),
            'ў' => Some("u"),
            _ => None,
        };
        match latin {
            Some(s) => out.push_str(s),
            None => out.push(c),
        }
    }
    out
}

/// Title/byline match that also bridges Latin ↔ Cyrillic spellings: file
/// tags are often transliterated ("Korol I Shut") while YouTube titles are
/// native script ("Король и Шут"). Both inputs must already be normalized.
pub(super) fn texts_match(candidate_norm: &str, query_norm: &str) -> bool {
    if query_norm.is_empty() {
        return true;
    }
    if candidate_norm.contains(query_norm) || query_norm.contains(candidate_norm) {
        return true;
    }
    let candidate_t = transliterate_cyrillic_to_latin(candidate_norm);
    let query_t = transliterate_cyrillic_to_latin(query_norm);
    candidate_t.contains(&query_t)
        || query_t.contains(&candidate_t)
        || candidate_norm.contains(&query_t)
        || query_norm.contains(&candidate_t)
        || words_overlap(candidate_norm, query_norm) >= 0.6
        || words_overlap(&candidate_t, &query_t) >= 0.6
}

/// True when two normalized words match: equal, contained, or sharing a stem
/// ("молния" vs "молнией"). Last-resort insurance for reworded titles.
pub(super) fn words_match(a: &str, b: &str) -> bool {
    if a == b || a.contains(b) || b.contains(a) {
        return true;
    }
    let shared = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let shortest = a.chars().count().min(b.chars().count());
    shared >= 5 && shared >= shortest.saturating_sub(2)
}

/// Fraction of query words found in the candidate (0.0..=1.0).
pub(super) fn words_overlap(candidate_norm: &str, query_norm: &str) -> f64 {
    let query_words: Vec<&str> = query_norm.split_whitespace().collect();
    if query_words.is_empty() {
        return 1.0;
    }
    let candidate_words: Vec<&str> = candidate_norm.split_whitespace().collect();
    let hits = query_words
        .iter()
        .filter(|word| candidate_words.iter().any(|cand| words_match(cand, word)))
        .count();
    hits as f64 / query_words.len() as f64
}

pub(super) fn read_json_string_at(html: &str, from: usize) -> Option<String> {
    let bytes = html.as_bytes();
    if from >= bytes.len() || bytes[from] != b'"' {
        return None;
    }
    let mut i = from + 1;
    let mut out = String::new();
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            return Some(out);
        }
        if c == b'\\' {
            if i + 1 >= bytes.len() {
                return None;
            }
            let next = bytes[i + 1];
            match next {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'b' => out.push('\u{0008}'),
                b'f' => out.push('\u{000c}'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    if i + 6 > bytes.len() {
                        return None;
                    }
                    let hex = std::str::from_utf8(&bytes[i + 2..i + 6]).ok()?;
                    let code = u32::from_str_radix(hex, 16).ok()?;
                    let ch = char::from_u32(code)?;
                    out.push(ch);
                    i += 6;
                    continue;
                }
                _ => return None,
            }
            i += 2;
        } else {
            let rest = &html[i..];
            let ch = rest.chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    None
}

/// Parse a YouTube `lengthText` ("3:17", "1:02:03") into seconds.
/// Returns None for live/upcoming badges ("LIVE") or unparseable text.
pub(super) fn parse_yt_length(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(|c| c.is_alphabetic()) {
        return None;
    }
    let parts: Vec<&str> = text.split(':').collect();
    let mut nums = Vec::with_capacity(parts.len());
    for part in parts {
        nums.push(part.trim().parse::<f64>().ok()?);
    }
    match nums.len() {
        1 => Some(nums[0]),
        2 => Some(nums[0] * 60.0 + nums[1]),
        3 => Some(nums[0] * 3600.0 + nums[1] * 60.0 + nums[2]),
        _ => None,
    }
}

/// Collect every title/artist-matching `videoRenderer` in page order with its
/// optional `lengthText` duration. Shared by the single and plural resolvers.
/// Slice of `window` starting just past `"key"`.
pub(super) fn section_after_key<'a>(window: &'a str, key: &str) -> Option<&'a str> {
    let pattern = format!("\"{key}\"");
    let pos = window.find(&pattern)?;
    Some(&window[pos + pattern.len()..])
}

/// Read a `"..."` string after `"key"`, tolerating whitespace around the
/// colon (`"videoId" : "..."` as well as `"videoId":"..."`).
pub(super) fn find_key_string(window: &str, key: &str) -> Option<String> {
    let rest = section_after_key(window, key)?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    read_json_string_at(rest, 0)
}

/// First `"text":"..."` under an already-descended JSON section.
pub(super) fn first_text(section: &str) -> Option<String> {
    find_key_string(section, "text")
}

pub(super) fn collect_renderers(
    html: &str,
    song: &str,
    artist: &str,
) -> Vec<(String, Option<f64>)> {
    let song_norm = normalize_search_text(song);
    let artist_norm = normalize_search_text(artist);
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut scanned = 0usize;
    while let Some(pos) = html[start..].find("\"videoRenderer\"") {
        let abs = start + pos;
        start = abs + 15; // len("\"videoRenderer\"")
        scanned += 1;
        if scanned > 300 {
            break;
        }
        // abs is a char boundary (find + ASCII offset), but abs + 12000 may
        // land inside a multi-byte char (Cyrillic titles) — slicing there
        // panics and takes down the tokio worker. Clamp down to a boundary.
        let window_end = html.floor_char_boundary((abs + 12000).min(html.len()));
        let window = &html[abs..window_end];
        let id = match find_key_string(window, "videoId") {
            Some(id) => id,
            None => continue,
        };
        if id.len() != 11
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        let title = section_after_key(window, "title")
            .and_then(first_text)
            .unwrap_or_default();
        let byline = section_after_key(window, "longBylineText")
            .and_then(first_text)
            .or_else(|| section_after_key(window, "shortBylineText").and_then(first_text))
            .unwrap_or_default();
        let t_norm = normalize_search_text(&title);
        let a_norm = normalize_search_text(&byline);
        if texts_match(&t_norm, &song_norm) && texts_match(&a_norm, &artist_norm) {
            let len_secs = section_after_key(window, "lengthText")
                .and_then(first_text)
                .and_then(|text| parse_yt_length(&text));
            out.push((id, len_secs));
        }
    }
    out
}

/// Rank candidates: duration fits first (page order), then the rest in page
/// order, deduplicated. Powers the "try next video" cycling.
pub(super) fn rank_ids(
    candidates: &[(String, Option<f64>)],
    expected_secs: Option<f64>,
    limit: usize,
) -> Vec<String> {
    let tolerance = expected_secs
        .filter(|exp| *exp > 0.0)
        .map(|exp| (exp * 0.06).max(8.0));
    let mut seen = std::collections::HashSet::new();
    let mut ordered = Vec::new();
    if let (Some(exp), Some(tol)) = (expected_secs.filter(|e| *e > 0.0), tolerance) {
        for (id, len) in candidates {
            if ordered.len() >= limit {
                break;
            }
            if let Some(duration) = len {
                if (duration - exp).abs() <= tol && seen.insert(id.clone()) {
                    ordered.push(id.clone());
                }
            }
        }
    }
    for (id, _) in candidates {
        if ordered.len() >= limit {
            break;
        }
        if seen.insert(id.clone()) {
            ordered.push(id.clone());
        }
    }
    ordered
}

/// Returns the best `videoRenderer` whose parsed title and byline match the
/// requested song/artist. This keeps us from grabbing an unrelated channel or
/// playlist id that happens to appear earlier in the page.
///
/// When the expected track length is known, an upload whose `lengthText` is
/// within tolerance wins over an earlier title-only match — this rejects
/// wrong-video picks (covers, lyric re-uploads) that otherwise poison the
/// lyrics lookup with a degraded provider set.
#[allow(dead_code)]
pub(super) fn extract_matching_youtube_video_id(
    html: &str,
    song: &str,
    artist: &str,
    expected_secs: Option<f64>,
) -> Option<String> {
    rank_ids(&collect_renderers(html, song, artist), expected_secs, 1)
        .into_iter()
        .next()
}

pub(super) async fn search_page_ids(
    client: &reqwest::Client,
    url: &str,
    song: &str,
    artist: &str,
) -> Vec<(String, Option<f64>)> {
    let host = url
        .split("//")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("page");
    let res = match client
        .get(url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .header("Accept-Language", "en-US,en;q=0.9,uk;q=0.8")
        .header("Cookie", "SOCS=CAI; CONSENT=YES+1")
        .send()
        .await
    {
        Ok(res) => res,
        Err(_) => {
            eprintln!("[yt-search] page {host} transport error");
            return Vec::new();
        }
    };
    let status = res.status();
    let html = match res.text().await {
        Ok(html) => html,
        Err(_) => return Vec::new(),
    };
    eprintln!("[yt-search] page {host} HTTP {status} bytes={}", html.len());
    if !status.is_success() {
        return Vec::new();
    }
    collect_renderers(&html, song, artist)
}

/// Concatenate a runs[{text}] array into plain text.
pub(super) fn runs_text(value: &serde_json::Value) -> String {
    value
        .get("runs")
        .and_then(|runs| runs.as_array())
        .map(|runs| {
            runs.iter()
                .filter_map(|run| run.get("text").and_then(|text| text.as_str()))
                .collect::<String>()
        })
        .unwrap_or_default()
}

pub(super) fn length_text_secs(renderer: &serde_json::Value) -> Option<f64> {
    if let Some(simple) = renderer
        .get("lengthText")
        .and_then(|length| length.get("simpleText"))
        .and_then(|text| text.as_str())
    {
        return parse_yt_length(simple);
    }
    let runs = renderer
        .get("lengthText")
        .map(runs_text)
        .unwrap_or_default();
    if runs.is_empty() {
        None
    } else {
        parse_yt_length(&runs)
    }
}

/// Pure extraction of matching (id, length) pairs from a youtubei search
/// response. Skips non-video items (channels, playlists, ads).
pub(super) fn parse_youtubei_results(
    json: &serde_json::Value,
    song: &str,
    artist: &str,
) -> Vec<(String, Option<f64>)> {
    let song_norm = normalize_search_text(song);
    let artist_norm = normalize_search_text(artist);
    let mut out = Vec::new();
    let sections = json
        .pointer(
            "/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents",
        )
        .and_then(|contents| contents.as_array());
    let sections = match sections {
        Some(sections) => sections,
        None => return out,
    };
    for section in sections {
        let items = section
            .get("itemSectionRenderer")
            .and_then(|renderer| renderer.get("contents"))
            .and_then(|contents| contents.as_array());
        let items = match items {
            Some(items) => items,
            None => continue,
        };
        for item in items {
            let renderer = match item.get("videoRenderer") {
                Some(renderer) => renderer,
                None => continue,
            };
            let id = renderer
                .get("videoId")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if id.len() != 11
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                continue;
            }
            let title = renderer.get("title").map(runs_text).unwrap_or_default();
            let byline = renderer
                .get("longBylineText")
                .map(runs_text)
                .filter(|text| !text.is_empty())
                .or_else(|| renderer.get("shortBylineText").map(runs_text))
                .unwrap_or_default();
            let title_norm = normalize_search_text(&title);
            let byline_norm = normalize_search_text(&byline);
            if texts_match(&title_norm, &song_norm) && texts_match(&byline_norm, &artist_norm) {
                out.push((id.to_string(), length_text_secs(renderer)));
            }
        }
    }
    out
}

/// Transliterated query variant ("Дурак и молния ..." -> "durak i molniya ...").
/// None for pure-Latin queries (no second attempt needed).
pub(super) fn transliterated_query_variant(query: &str) -> Option<String> {
    let lowered = query.to_lowercase();
    let translit = transliterate_cyrillic_to_latin(&lowered);
    if translit == lowered {
        None
    } else {
        Some(translit)
    }
}

/// Proven client snapshots (mirrors the reference yt_music_api defaults).
/// Dynamic/future versions get "Requested entity was not found" 404s —
/// Innertube only recognizes shipped client releases.
pub(super) const YT_REMIX_VERSION: &str = "1.20250310.01.00";
pub(super) const YT_WEB_VERSION: &str = "2.20250310.01.00";
/// Proven Android client release. Older releases get HTTP 400
/// ("Precondition check failed"); this one returns plain (non-ciphered)
/// audio URLs where WEB_REMIX answers UNPLAYABLE or cipher-only.
pub(super) const YT_ANDROID_VERSION: &str = "20.10.38";
pub(super) const YT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
pub(super) const YT_SEC_CH_UA_FULL: &str = "134.0.6998.44";

/// Base Innertube context with an optional visitor id.
pub(super) fn innertube_context(
    client_name: &str,
    client_version: &str,
    visitor: Option<&str>,
) -> serde_json::Value {
    let mut client = serde_json::json!({
        "clientName": client_name,
        "clientVersion": client_version,
        "hl": "en",
        "gl": "US",
    });
    if client_name == "WEB_REMIX" {
        client["originalUrl"] = serde_json::Value::String("https://music.youtube.com".to_string());
    }
    if client_name == "ANDROID" {
        client["androidSdkVersion"] = serde_json::Value::from(30);
    }
    if let Some(data) = visitor {
        client["visitorData"] = serde_json::Value::String(data.to_string());
    }
    serde_json::json!({
        "client": client,
        "user": { "lockedSafetyMode": false },
    })
}

pub(super) const YT_API_KEY_DEFAULT: &str = "AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8";

#[derive(Debug, Clone)]
pub(super) struct YtApiAuth {
    pub(super) visitor: Option<String>,
    pub(super) api_key: String,
}

pub(super) static YT_AUTH: std::sync::Mutex<Option<YtApiAuth>> = std::sync::Mutex::new(None);

/// Homepage context scraped once per process: visitorData + the page's own
/// INNERTUBE_API_KEY. Hardcoded keys rot (404s) — the live page always knows
/// the current one. A failed scrape must not poison the whole process: the
/// cache is replaceable, and callers that got no usable response can force
/// one fresh fetch via `youtube_auth_fresh`.
pub(super) async fn youtube_auth(client: &reqwest::Client) -> YtApiAuth {
    if let Ok(guard) = YT_AUTH.lock() {
        if let Some(cached) = guard.as_ref() {
            return cached.clone();
        }
    }
    youtube_auth_fresh(client).await
}

/// Re-scrape the homepage context and replace the cached auth.
pub(super) async fn youtube_auth_fresh(client: &reqwest::Client) -> YtApiAuth {
    let (visitor, api_key) = fetch_homepage_context(client).await;
    let from_homepage = api_key.is_some();
    let auth = YtApiAuth {
        visitor: visitor.clone(),
        api_key: api_key.unwrap_or_else(|| YT_API_KEY_DEFAULT.to_string()),
    };
    eprintln!(
        "[yt-search] auth key={} visitor={}",
        if from_homepage { "homepage" } else { "default" },
        if visitor.is_some() { "ok" } else { "missing" }
    );
    if let Ok(mut guard) = YT_AUTH.lock() {
        *guard = Some(auth.clone());
    }
    auth
}

pub(super) async fn fetch_homepage_context(
    client: &reqwest::Client,
) -> (Option<String>, Option<String>) {
    let html = match client
        .get("https://music.youtube.com/")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .header("Cookie", "SOCS=CAI; CONSENT=YES+1")
        .send()
        .await
    {
        Ok(res) => match res.text().await {
            Ok(html) => html,
            Err(_) => return (None, None),
        },
        Err(_) => return (None, None),
    };
    let marker = "ytcfg.set(";
    let pos = match html.find(marker) {
        Some(pos) => pos,
        None => return (None, None),
    };
    let rest = html[pos + marker.len()..].trim_start();
    if !rest.starts_with('{') {
        return (None, None);
    }
    let abs = pos + marker.len() + (html[pos + marker.len()..].len() - rest.len());
    let raw = match extract_json_bracket(&html, abs) {
        Some(raw) => raw,
        None => return (None, None),
    };
    let json: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(json) => json,
        Err(_) => return (None, None),
    };
    let visitor = json
        .pointer("/INNERTUBE_CONTEXT/client/visitorData")
        .and_then(|value| value.as_str())
        .filter(|data| !data.is_empty())
        .map(str::to_string);
    let api_key = json
        .pointer("/INNERTUBE_API_KEY")
        .and_then(|value| value.as_str())
        .filter(|key| !key.is_empty())
        .map(str::to_string);
    (visitor, api_key)
}

/// Structured search via the Innertube WEB client: ~20 JSON results with
/// reliable title/byline/length. Falls back to empty (HTML strategies cover).
pub(super) async fn youtubei_search_ids(
    client: &reqwest::Client,
    song: &str,
    artist: &str,
    query: &str,
) -> Vec<(String, Option<f64>)> {
    let found = youtubei_search_query(client, song, artist, query).await;
    if !found.is_empty() {
        return found;
    }
    // A Cyrillic query can miss Latin-titled uploads entirely — retry once
    // fully transliterated before giving up on the structured API.
    match transliterated_query_variant(query) {
        Some(alt) => {
            eprintln!("[yt-search] retrying transliterated query");
            youtubei_search_query(client, song, artist, &alt).await
        }
        None => Vec::new(),
    }
}

pub(super) async fn youtubei_search_query(
    client: &reqwest::Client,
    song: &str,
    artist: &str,
    query: &str,
) -> Vec<(String, Option<f64>)> {
    let auth = youtube_auth(client).await;
    let visitor = auth.visitor.clone();
    let body = serde_json::json!({
        "context": innertube_context("WEB", YT_WEB_VERSION, visitor.as_deref()),
        "query": query,
    });
    let mut req = client
        .post(format!(
            "https://www.youtube.com/youtubei/v1/search?key={}&prettyPrint=false",
            auth.api_key
        ))
        .header("User-Agent", YT_UA)
        .header("Content-Type", "application/json")
        .header("Origin", "https://www.youtube.com")
        .header("Referer", "https://www.youtube.com/")
        .header("x-youtube-client-name", "1")
        .header("x-youtube-client-version", YT_WEB_VERSION)
        .header("sec-ch-ua-full-version", YT_SEC_CH_UA_FULL);
    if let Some(data) = visitor.as_deref() {
        req = req.header("X-Goog-Visitor-Id", data);
    }
    let res = match req.json(&body).send().await {
        Ok(res) => res,
        Err(_) => {
            eprintln!("[yt-search] youtubei transport error");
            return Vec::new();
        }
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
            "[yt-search] youtubei HTTP {status} key=..{} body={snippet:?}",
            &auth.api_key[auth.api_key.len().saturating_sub(4)..]
        );
        return Vec::new();
    }
    let body = match res.text().await {
        Ok(body) => body,
        Err(_) => return Vec::new(),
    };
    let json: serde_json::Value = match serde_json::from_str(&body) {
        Ok(json) => json,
        Err(_) => {
            eprintln!("[yt-search] youtubei bad json bytes={}", body.len());
            return Vec::new();
        }
    };
    let found = parse_youtubei_results(&json, song, artist);
    if found.is_empty() {
        eprintln!(
            "[yt-search] youtubei empty bytes={} sections={} hasVideoRenderer={}",
            body.len(),
            youtubei_section_kinds(&json),
            body.contains("videoRenderer")
        );
    }
    found
}
