use super::*;
// ── Dacubeking cf-api v2 proxy ───────────────────────────────────────────────
// Spoofs Origin https://music.youtube.com (required CORS origin) and carries
// cf_clearance cookies automatically via reqwest cookie store.

pub(super) fn lyrics_http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::Client, String>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .cookie_store(true)
                .timeout(Duration::from_secs(18))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub async fn verify_turnstile(token: String, base_url: Option<String>) -> Result<String, String> {
    let base = base_url.unwrap_or_else(|| "https://lyrics.api.dacubeking.com".to_string());
    let url = format!("{}/verify-turnstile", base.trim_end_matches('/'));
    let client = lyrics_http_client()?;
    let res = client
        .post(&url)
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&serde_json::json!({ "token": token }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("verify-turnstile HTTP {}", res.status()));
    }
    let data: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
    let jwt = crate::lyrics_service::normalize_token(&data.to_string());
    if jwt.is_empty() || jwt.starts_with(['{', '[']) {
        return Err("verify-turnstile returned no jwt".to_string());
    }
    Ok(jwt)
}

pub async fn fetch_lyrics_get(
    query_params: std::collections::HashMap<String, String>,
    base_url: Option<String>,
) -> Result<Option<String>, String> {
    // cf-api v2: POST {base}/v2/lyrics with a form body
    // (videoId, song, artist, duration, album, alwaysFetchMetadata, token).
    // The legacy boidu.dev GET /getLyrics?s=&a=&d=&al= endpoint now answers
    // 401, so old base URLs are routed to the v2 host. Origin/Referer
    // https://music.youtube.com is required (v2 CORS only allows that origin).
    let base = base_url.unwrap_or_else(|| "https://lyrics.api.dacubeking.com".to_string());
    let base = base.trim_end_matches('/');
    let url = if base.contains("boidu.dev") {
        "https://lyrics.api.dacubeking.com/v2/lyrics".to_string()
    } else if base.ends_with("/v2/lyrics") {
        base.to_string()
    } else {
        format!("{base}/v2/lyrics")
    };
    let client = lyrics_http_client()?;
    // Hand-rolled urlencoding (no `form` feature on reqwest): the v2 API
    // expects application/x-www-form-urlencoded, same shape as the browser
    // URLSearchParams body.
    let mut pairs: Vec<(&str, &str)> = Vec::with_capacity(query_params.len());
    for (key, value) in query_params.iter() {
        pairs.push((key.as_str(), value.as_str()));
    }
    pairs.sort_by(|a, b| a.0.cmp(b.0));
    let body = pairs
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                urlencoding_fallback(key),
                urlencoding_fallback(value)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    let res = client
        .post(&url)
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .header(
            "Content-Type",
            "application/x-www-form-urlencoded;charset=UTF-8",
        )
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = res.status().as_u16();
    if status == 401 {
        return Err("v2/lyrics HTTP 401".into());
    }
    if status == 404 || status == 204 {
        return Ok(None);
    }
    if !res.status().is_success() {
        return Err(format!("v2/lyrics HTTP {}", res.status()));
    }
    let body = res.text().await.map_err(|e| e.to_string())?;
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed == "null" || trimmed == "{}" {
        return Ok(None);
    }
    Ok(Some(body))
}

// ── YouTube captions (independent fallback à la upstream yt-captions) ────────
// The watch page embeds captionTracks JSON; each track's baseUrl serves
// timedtext in several formats. json3 is the cheapest to parse natively.

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionLine {
    pub start_ms: u64,
    pub dur_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeCaptions {
    pub track_name: String,
    pub language: String,
    pub kind: String,
    pub lines: Vec<CaptionLine>,
}

/// Extract a JSON array/object starting at `from` (must point at `[`/`{`),
/// respecting strings and backslash escapes.
pub(super) fn extract_json_bracket(html: &str, from: usize) -> Option<String> {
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

pub(super) fn extract_caption_tracks(html: &str) -> Option<Vec<serde_json::Value>> {
    let marker = "\"captionTracks\":";
    let pos = html.find(marker)?;
    let rest = &html[pos + marker.len()..];
    let trimmed = rest.trim_start();
    if !trimmed.starts_with('[') {
        return None;
    }
    let abs = pos + marker.len() + (rest.len() - trimmed.len());
    let raw = extract_json_bracket(html, abs)?;
    serde_json::from_str::<Vec<serde_json::Value>>(&raw).ok()
}

pub(super) fn caption_track_str<'a>(track: &'a serde_json::Value, key: &str) -> &'a str {
    track.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

pub(super) fn caption_track_name(track: &serde_json::Value) -> String {
    if let Some(simple) = track
        .get("name")
        .and_then(|n| n.get("simpleText"))
        .and_then(|s| s.as_str())
    {
        return simple.to_string();
    }
    track
        .get("name")
        .and_then(|n| n.get("runs"))
        .and_then(|r| r.as_array())
        .and_then(|runs| runs.first())
        .and_then(|run| run.get("text"))
        .and_then(|text| text.as_str())
        .unwrap_or("")
        .to_string()
}

/// Pick (base_url, name, language, is_asr): manual tracks first, preferred
/// language first, auto-generated ("asr") only as a last resort.
pub(super) fn pick_caption_track(
    tracks: &[serde_json::Value],
    prefer_lang: Option<&str>,
) -> Option<(String, String, String, bool)> {
    let want = prefer_lang.unwrap_or("en").to_lowercase();
    let mut entries: Vec<(String, String, String, bool)> = Vec::new();
    for track in tracks {
        let url = caption_track_str(track, "baseUrl");
        if url.is_empty() {
            continue;
        }
        let lang = caption_track_str(track, "languageCode").to_string();
        let asr = caption_track_str(track, "kind") == "asr";
        entries.push((url.to_string(), caption_track_name(track), lang, asr));
    }
    let by = |asr: bool, lang_match: bool| {
        entries
            .iter()
            .find(|entry| entry.3 == asr && (!lang_match || entry.2.to_lowercase() == want))
    };
    by(false, true)
        .or_else(|| by(false, false))
        .or_else(|| by(true, true))
        .or_else(|| by(true, false))
        .cloned()
}

pub(super) fn json_u64(value: Option<&serde_json::Value>) -> u64 {
    match value {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(serde_json::Value::String(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

pub(super) fn parse_json3_captions(body: &str) -> Vec<CaptionLine> {
    let parsed: serde_json::Value = match serde_json::from_str(body) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let events = parsed
        .get("events")
        .and_then(|events| events.as_array())
        .cloned()
        .unwrap_or_default();
    let mut lines = Vec::new();
    for event in &events {
        if lines.len() >= 1500 {
            break;
        }
        let text: String = event
            .get("segs")
            .and_then(|segs| segs.as_array())
            .map(|segs| {
                segs.iter()
                    .filter_map(|seg| seg.get("utf8").and_then(|text| text.as_str()))
                    .collect::<String>()
            })
            .unwrap_or_default()
            .replace('\n', " ");
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        lines.push(CaptionLine {
            start_ms: json_u64(event.get("tStartMs")),
            dur_ms: json_u64(event.get("dDurationMs")),
            text,
        });
    }
    lines
}

pub async fn fetch_youtube_captions(
    video_id: String,
    lang: Option<String>,
) -> Result<Option<YoutubeCaptions>, String> {
    let id = video_id.trim().to_string();
    if id.len() != 11
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Ok(None);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let watch = client
        .get(format!("https://www.youtube.com/watch?v={id}"))
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !watch.status().is_success() {
        return Ok(None);
    }
    let html = watch.text().await.map_err(|e| e.to_string())?;
    let tracks = extract_caption_tracks(&html).unwrap_or_default();
    if tracks.is_empty() {
        return Ok(None);
    }
    let Some((base_url, name, language, asr)) = pick_caption_track(&tracks, lang.as_deref()) else {
        return Ok(None);
    };
    let separator = if base_url.contains('?') { "&" } else { "?" };
    let captions = client
        .get(format!("{base_url}{separator}fmt=json3"))
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !captions.status().is_success() {
        return Ok(None);
    }
    let body = captions.text().await.map_err(|e| e.to_string())?;
    let lines = parse_json3_captions(&body);
    if lines.is_empty() {
        return Ok(None);
    }
    Ok(Some(YoutubeCaptions {
        track_name: name,
        language,
        kind: if asr {
            "asr".to_string()
        } else {
            "standard".to_string()
        },
        lines,
    }))
}

// ── YouTube Music songs + streams (get/play only) ───────────────────────────
// Ported from yt_music_api (search/get-players; charts/albums/playlists/
// lyrics/download-to-disk deliberately excluded). No new dependencies.
