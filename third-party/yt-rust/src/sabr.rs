//! Native SABR audio extraction engine.
//!
//! Replicates what the YouTube web player does to stream audio, without
//! any browser:
//!
//! 1. Fetch the signed-in watch page and extract its BotGuard
//!    attestation context (`window.ytAtN`/`ytAtR` challenge + the
//!    `EVENT_ID` from `ytcfg.set`).
//! 2. Fetch the BotGuard interpreter named by the challenge, run it in
//!    a Node vm context to produce a snapshot, exchange the snapshot
//!    at the `GenerateIT` endpoint, and mint two PO tokens (bound to
//!    the visitorData and to the videoId) — the same attestation flow
//!    Metrolist/InnerTubeX uses with a hidden WebView.
//! 3. Request the player (WEB_REMIX) with the visitor-bound token in
//!    `serviceIntegrityDimensions.poToken`, decipher the format's
//!    `sig`/`n` by evaluating the player's URL-enhancer function
//!    (extracted from the current `base.js`, executed in the same Node
//!    subprocess via the vendored yt-dlp EJS solver core — the
//!    transforms are VM-obfuscated inside base.js, so a pure-Rust
//!    reimplementation is not viable), then walk the file with
//!    sequential `range=` POSTs carrying the video-bound token as
//!    `pot`, stitching UMP media parts back together by stream offset.
//!
//! The engine fast-fails with [`SabrError::Stub`] on the first stub
//! response so callers can fall back to another strategy immediately.

use serde_json::Value;
use std::collections::HashMap;
use thiserror::Error;

/// Errors returned by the SABR extraction engine.
#[derive(Debug, Error)]
pub enum SabrError {
    #[error("invalid video id")]
    InvalidId,
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("watch page has no embedded player response")]
    NoPlayerResponse,
    #[error("no Opus WebM audio format in player response")]
    NoFormat,
    #[error("player JS (base.js) not found on watch page")]
    NoBaseJs,
    #[error("node runtime not found (needed to decipher SABR URLs)")]
    NodeMissing,
    #[error("JS challenge solver failed: {0}")]
    Solver(String),
    #[error("SABR session stubbed by the server (entitlement)")]
    Stub,
    #[error("attestation failed: {0}")]
    Attestation(String),
    #[error("SABR HTTP {0}")]
    Status(u16),
    #[error("incomplete stream: {0}")]
    Incomplete(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

pub type SabrResult<T> = Result<T, SabrError>;

/// One fully extracted audio track as a WebM container.
pub struct ExtractedWebm {
    pub webm: Vec<u8>,
    pub duration_secs: u64,
    pub title: String,
    pub artist: String,
    /// Session format itag (and dimensions for video sessions; see
    /// `extract_video_mp4`, which runs the same walk over an MP4 format).
    pub itag: u64,
    pub width: u32,
    pub height: u32,
}

/// One fully extracted muted-preview video track as an MP4 container.
/// [`extract_video_mp4`] picks a low-resolution adaptive MP4 (the stage
/// surface only ever renders ~480x270), so these stay in the low tens of
/// MB even for long clips.
pub struct ExtractedVideo {
    pub mp4: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub itag: u64,
}

const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
const CHUNK: u64 = 262_144;
/// First prefix handed to the caller: a smaller opening range (~4s of
/// Opus) starts playback sooner, then full-size ranges catch up behind it.
const FIRST_CHUNK: u64 = 65_536;
const FIRST_PREFIX: u64 = FIRST_CHUNK;
const SOLVER_LIB: &str = include_str!("../assets/yt_solver_lib.min.js");

/// One-entry caches: the player base.js and the BotGuard interpreter are
/// large versioned scripts that repeat across tracks in a session, so
/// refetching them per track only adds time-to-first-audio.
static BASE_JS_CACHE: std::sync::Mutex<Option<(String, String)>> =
    std::sync::Mutex::new(None);
static INTERP_CACHE: std::sync::Mutex<Option<(String, String)>> =
    std::sync::Mutex::new(None);

fn cached_script(
    cache: &std::sync::Mutex<Option<(String, String)>>,
    url: &str,
) -> Option<String> {
    {
        let guard = cache.lock().ok()?;
        if let Some(hit) = guard
            .as_ref()
            .filter(|(cached_url, _)| cached_url == url)
            .map(|(_, script)| script.clone())
        {
            return Some(hit);
        }
    }
    // Disk layer: scripts are versioned by URL, so a hit from a previous
    // run is exact — skipping two large downloads on cold starts.
    let (url_path, js_path) = disk_script_paths(url);
    let stored_url = std::fs::read_to_string(&url_path).ok()?;
    if stored_url.trim() != url {
        return None;
    }
    let script = std::fs::read_to_string(&js_path).ok()?;
    if !(1024..=8 * 1024 * 1024).contains(&script.len()) {
        return None;
    }
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((url.to_string(), script.clone()));
    }
    Some(script)
}

fn store_script(
    cache: &std::sync::Mutex<Option<(String, String)>>,
    url: &str,
    script: &str,
) {
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((url.to_string(), script.to_string()));
    }
    let (url_path, js_path) = disk_script_paths(url);
    if let Some(dir) = js_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp_js = js_path.with_extension(format!("js.part-{}", std::process::id()));
    if std::fs::write(&tmp_js, script).is_ok() {
        let _ = std::fs::rename(&tmp_js, &js_path);
    }
    let _ = std::fs::write(&url_path, url);
}

fn disk_script_paths(url: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join("vey-script-cache");
    // fnv1a_hex carries a `:` separator, which is invalid in Windows
    // filenames; sanitize it so the disk cache actually hits across runs.
    let stem = fnv1a_hex(url.as_bytes()).replace(':', "-");
    (dir.join(format!("{stem}.url")), dir.join(format!("{stem}.js")))
}

// ---------------------------------------------------------------------------
// Session bootstrap from the signed-in watch page
// ---------------------------------------------------------------------------

struct SabrSession {
    cipher_url: String,
    s: Option<String>,
    n_raw: String,
    clen: u64,
    duration_secs: u64,
    title: String,
    artist: String,
    /// Format itag the range walk reassembles (Opus audio or MP4 video).
    itag: u64,
    /// Video dimensions; zero for audio sessions.
    width: u32,
    height: u32,
}

fn extract_js_url(html: &str) -> Option<String> {
    let marker = "\"jsUrl\":\"";
    let start = html.find(marker)? + marker.len();
    let rest = &html[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

async fn fetch_bootstrap_html(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
) -> SabrResult<String> {
    // The embed page carries the same attestation context, visitorData and
    // player script URL as the watch page but is ~10x smaller (153 KB vs
    // 1.6 MB raw), so it downloads in ~150 ms instead of ~1 s. Fall back
    // to the full watch page if the embed shell lacks any of the pieces.
    let origin = "https://www.youtube.com";
    let mut req = client
        .get(format!("https://www.youtube.com/embed/{video_id}?hl=en"))
        .header("User-Agent", USER_AGENT)
        .header("Origin", origin)
        .header("Referer", format!("{origin}/"))
        .header("X-Origin", origin)
        .header("X-Goog-AuthUser", "0")
        .header("Accept-Language", "en-US,en;q=0.9");
    if let Some(c) = cookie {
        req = req.header("Cookie", c);
        if let Some(sapisid) =
            cookie_value(c, "SAPISID").or_else(|| cookie_value(c, "__Secure-3PAPISID"))
        {
            req = req.header(
                "Authorization",
                format!("SAPISIDHASH {}", sapisid_hash(&sapisid, origin)),
            );
        }
    }
    let html = req.send().await?.text().await?;
    if extract_attestation_context(&html).is_some()
        && extract_js_url(&html).is_some()
        && !extract_visitor_data(&html).is_empty()
    {
        return Ok(html);
    }
    fetch_watch_page(client, video_id, cookie).await
}

async fn fetch_watch_page(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
) -> SabrResult<String> {
    // The www watch page embeds ytInitialPlayerResponse (the music SPA
    // shell does not), so the entitled session comes from www.
    let origin = "https://www.youtube.com";
    let mut req = client
        .get(format!("https://www.youtube.com/watch?v={video_id}&hl=en"))
        .header("User-Agent", USER_AGENT)
        .header("Origin", origin)
        .header("Referer", format!("{origin}/"))
        .header("X-Origin", origin)
        .header("X-Goog-AuthUser", "0")
        .header("Accept-Language", "en-US,en;q=0.9");
    if let Some(c) = cookie {
        req = req.header("Cookie", c);
        if let Some(sapisid) =
            cookie_value(c, "SAPISID").or_else(|| cookie_value(c, "__Secure-3PAPISID"))
        {
            req = req.header(
                "Authorization",
                format!("SAPISIDHASH {}", sapisid_hash(&sapisid, origin)),
            );
        }
    }
    Ok(req.send().await?.text().await?)
}

fn cookie_value(header: &str, name: &str) -> Option<String> {
    for part in header.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            if k.trim() == name {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn sapisid_hash(sapisid: &str, origin: &str) -> String {
    use sha1::Digest;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut hasher = sha1::Sha1::new();
    hasher.update(format!("{ts} {sapisid} {origin}").as_bytes());
    format!("{ts}_{:x}", hasher.finalize())
}

async fn fetch_base_js_from_html(
    client: &reqwest::Client,
    html: &str,
) -> SabrResult<String> {
    let base_js_url = extract_js_url(html).ok_or(SabrError::NoBaseJs)?;
    // Embed shells point at playable_embed_*; the regular player script shares
    // the same version hash and is what the challenge solver expects. Strip
    // the embed segment before the ias normalization below.
    let base_js_url = base_js_url.replace("player_embed_es6", "player_es6");
    // The ias player variant slices cleanly for the challenge solver;
    // es6 variants share the same version hash and content lineage.
    let ias_url = base_js_url
        .replace("player_es6_tcl", "player_ias")
        .replace("player_es6", "player_ias");
    let chosen_url = if ias_url != base_js_url {
        ias_url
    } else {
        base_js_url.clone()
    };
    let full_js_url = if chosen_url.starts_with("http") {
        chosen_url
    } else {
        format!("https://www.youtube.com{chosen_url}")
    };
    if let Ok(mut last) = LAST_BASE_URL.lock() {
        *last = full_js_url.clone();
    }
    if let Some(cached) = cached_script(&BASE_JS_CACHE, &full_js_url) {
        return Ok(cached);
    }
    let script = client
        .get(&full_js_url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await?
        .text()
        .await?;
    store_script(&BASE_JS_CACHE, &full_js_url, &script);
    Ok(script)
}

async fn fetch_interp_js(
    client: &reqwest::Client,
    interp_url: &str,
) -> SabrResult<String> {
    if let Some(cached) = cached_script(&INTERP_CACHE, interp_url) {
        return Ok(cached);
    }
    let script = client
        .get(interp_url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await?
        .text()
        .await?;
    if script.len() > 8 * 1024 * 1024 {
        return Err(SabrError::Attestation("interpreter too large".into()));
    }
    store_script(&INTERP_CACHE, interp_url, &script);
    Ok(script)
}

// ---------------------------------------------------------------------------
// BotGuard attestation: page challenge -> interpreter -> PO tokens
// (protocol mirrors the public bgutil/InnerTubeX flow; see module docs)
// ---------------------------------------------------------------------------

struct AttestationContext {
    challenge: String,
    event_id: String,
}

fn extract_attestation_context(html: &str) -> Option<AttestationContext> {
    let challenge = extract_yt_at_n(html).or_else(|| extract_yt_at_r(html))?;
    let event_id = extract_event_id(html)?;
    Some(AttestationContext {
        challenge,
        event_id,
    })
}

fn validated_challenge(raw: &str) -> Option<String> {
    let root: Value = serde_json::from_str(raw).ok()?;
    let challenge = root.get("bgChallenge")?;
    let mut out = serde_json::Map::new();
    out.insert("bgChallenge".to_string(), challenge.clone());
    serde_json::to_string(&Value::Object(out)).ok()
}

/// Extract a balanced {...} JS object starting at or after `start`
/// (quote-aware). Returns (text, index just past the closing brace).
fn extract_js_object(source: &str, start: usize) -> Option<(String, usize)> {
    let bytes = source.as_bytes();
    let mut i = start;
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'{' {
        return None;
    }
    let object_start = i;
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    while i < bytes.len() {
        let c = bytes[i];
        i += 1;
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            b'"' | b'\'' => quote = Some(c),
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((source[object_start..i].to_string(), i));
                }
            }
            _ => {}
        }
    }
    None
}

fn decode_js_string(source: &str, start: usize) -> Option<(String, usize)> {
    let bytes = source.as_bytes();
    if start >= bytes.len() || (bytes[start] != b'"' && bytes[start] != b'\'') {
        return None;
    }
    let quote = bytes[start];
    let mut i = start + 1;
    let mut out = String::new();
    while i < bytes.len() {
        let c = bytes[i];
        i += 1;
        if c == quote {
            return Some((out, i));
        }
        if c != b'\\' {
            out.push(c as char);
            continue;
        }
        if i >= bytes.len() {
            return None;
        }
        let e = bytes[i];
        i += 1;
        match e {
            b'\'' | b'"' | b'\\' | b'/' => out.push(e as char),
            b'b' => out.push('\u{8}'),
            b'f' => out.push('\u{c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' | b'x' => {
                let digits = if e == b'u' { 4 } else { 2 };
                if i + digits > bytes.len() {
                    return None;
                }
                let hex = &source[i..i + digits];
                let cp = u32::from_str_radix(hex, 16).ok()?;
                out.push(char::from_u32(cp)?);
                i += digits;
            }
            b'\n' => {}
            _ => out.push(e as char),
        }
    }
    None
}

fn find_window_member(html: &str, member: &str) -> Option<usize> {
    // Matches `window . member` with optional whitespace around the dot.
    let mut from = 0usize;
    while let Some(rel) = html[from..].find("window") {
        let at = from + rel;
        let mut i = at + "window".len();
        let bytes = html.as_bytes();
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            while i < bytes.len() && (bytes[i] as char).is_whitespace() {
                i += 1;
            }
            if html[i..].starts_with(member) {
                return Some(i + member.len());
            }
        }
        from = at + 6;
    }
    None
}

fn extract_yt_at_n(html: &str) -> Option<String> {
    let mut pos = find_window_member(html, "ytAtN")?;
    loop {
        // Find '(' then the first '{' outside strings after it; a ')'
        // first means this occurrence is not a data-carrying call
        // (e.g. the Promise resolver registration) — keep scanning.
        let bytes = html.as_bytes();
        let paren = html[pos..].find('(')? + pos;
        let mut i = paren + 1;
        let mut quote: Option<u8> = None;
        let mut escaped = false;
        let mut next_pos: Option<usize> = None;
        let obj_start = loop {
            if i >= bytes.len() {
                return None;
            }
            let c = bytes[i];
            if let Some(q) = quote {
                if escaped {
                    escaped = false;
                } else if c == b'\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
                i += 1;
                continue;
            }
            match c {
                b'"' | b'\'' => {
                    quote = Some(c);
                    i += 1;
                }
                b'{' => break i,
                b')' => {
                    next_pos = Some(i + 1);
                    break usize::MAX;
                }
                _ => i += 1,
            }
        };
        if obj_start == usize::MAX {
            pos = find_window_member(&html[next_pos.unwrap()..], "ytAtN")? + next_pos.unwrap();
            continue;
        }
        let (wrapper, end) = extract_js_object(html, obj_start)?;
        if let Some(raw) = extract_r_value(&wrapper) {
            if let Some(v) = validated_challenge(&raw) {
                return Some(v);
            }
        }
        // Continue scanning after this call site.
        match find_window_member(&html[end..], "ytAtN") {
            Some(off) => pos = end + off,
            None => return None,
        }
    }
}

fn extract_r_value(wrapper: &str) -> Option<String> {
    // Textual search for the R key (`"R":` / `'R':` / bare `R:`), mirroring
    // the Kotlin regex — keys inside quotes must not be skipped over.
    let bytes = wrapper.as_bytes();
    let mut best: Option<usize> = None; // index just past ':'
    for pat in ["\"R\"", "'R'"] {
        let mut from = 0usize;
        while let Some(rel) = wrapper[from..].find(pat) {
            let at = from + rel;
            let mut j = at + pat.len();
            while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b':' {
                let cand = j + 1;
                if best.is_none() || cand < best.unwrap() {
                    best = Some(cand);
                }
                break;
            }
            from = at + pat.len();
        }
    }
    // Bare R key: preceded by non-identifier char, followed by ws* ':'.
    {
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'R'
                && (i == 0
                    || !(bytes[i - 1] as char).is_ascii_alphanumeric() && bytes[i - 1] != b'_')
            {
                let mut j = i + 1;
                while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b':' {
                    let cand = j + 1;
                    if best.is_none() || cand < best.unwrap() {
                        best = Some(cand);
                    }
                    break;
                }
            }
            i += 1;
        }
    }
    let colon_end = best?;
    let mut j = colon_end;
    while j < bytes.len() && (bytes[j] as char).is_whitespace() {
        j += 1;
    }
    if j >= bytes.len() {
        return None;
    }
    match bytes[j] {
        b'"' | b'\'' => decode_js_string(wrapper, j).map(|(s, _)| s),
        b'{' => extract_js_object(wrapper, j).map(|(s, _)| s),
        _ => None,
    }
}

fn extract_yt_at_r(html: &str) -> Option<String> {
    let after = find_window_member(html, "ytAtR")?;
    let eq = html[after..].find('=')? + after;
    let mut i = eq + 1;
    let bytes = html.as_bytes();
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    let (decoded, _) = decode_js_string(html, i)?;
    validated_challenge(&decoded)
}

fn extract_event_id(html: &str) -> Option<String> {
    let mut pos = 0usize;
    loop {
        let call = find_ytcfg_set(html, pos)?;
        let paren = html[call..].find('(')? + call;
        let Some((raw, end)) = extract_js_object(html, paren + 1) else {
            pos = paren + 1;
            continue;
        };
        pos = end;
        if let Ok(cfg) = serde_json::from_str::<Value>(&raw) {
            if let Some(id) = cfg.get("EVENT_ID").and_then(|v| v.as_str()) {
                if !id.is_empty() && id.len() <= 1024 {
                    return Some(id.to_string());
                }
            }
        }
    }
}

fn find_ytcfg_set(html: &str, from: usize) -> Option<usize> {
    let mut search = from;
    loop {
        let rel = html[search..].find("ytcfg")?;
        let at = search + rel;
        let bytes = html.as_bytes();
        let mut i = at + "ytcfg".len();
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            while i < bytes.len() && (bytes[i] as char).is_whitespace() {
                i += 1;
            }
            if html[i..].starts_with("set") {
                return Some(i + 3);
            }
        }
        search = at + 5;
    }
}

fn extract_visitor_data(html: &str) -> String {
    let marker = "\"VISITOR_DATA\":\"";
    let Some(start) = html.find(marker) else {
        return String::new();
    };
    let rest = &html[start + marker.len()..];
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some(n) => out.push(n),
                None => break,
            },
            _ => out.push(c),
        }
    }
    out
}

fn parse_challenge(challenge_json: &str) -> SabrResult<(String, Value)> {
    let root: Value =
        serde_json::from_str(challenge_json).map_err(|e| SabrError::Attestation(e.to_string()))?;
    let challenge = root
        .get("bgChallenge")
        .ok_or_else(|| SabrError::Attestation("no bgChallenge".into()))?;
    let raw_url = challenge
        .pointer("/interpreterUrl/privateDoNotAccessOrElseTrustedResourceUrlWrappedValue")
        .and_then(|v| v.as_str())
        .ok_or_else(|| SabrError::Attestation("no interpreterUrl".into()))?;
    let url = trusted_interpreter_url(raw_url)?;
    Ok((url, challenge.clone()))
}

fn trusted_interpreter_url(value: &str) -> SabrResult<String> {
    if value.len() > 2048 {
        return Err(SabrError::Attestation("interpreter URL too long".into()));
    }
    let raw = if let Some(stripped) = value.strip_prefix("//") {
        format!("https://{stripped}")
    } else {
        value.to_string()
    };
    let url = reqwest::Url::parse(&raw)
        .map_err(|e| SabrError::Attestation(e.to_string()))?;
    let host = url.host_str().unwrap_or_default();
    let path = url.path();
    let trusted_path = path == "/botguard.js"
        || (host == "www.google.com"
            && path.starts_with("/js/th/")
            && path.ends_with(".js")
            && path[7..path.len() - 3]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && path.len() >= 7 + 20 + 3
            && path.len() <= 7 + 256 + 3);
    if url.scheme() != "https"
        || url.port().is_some_and(|p| p != 443)
        || !matches!(host, "www.google.com" | "www.gstatic.com")
        || !trusted_path
    {
        return Err(SabrError::Attestation("untrusted interpreter URL".into()));
    }
    Ok(url.to_string())
}

fn build_challenge_data(
    challenge: &Value,
    interpreter_js: &str,
    interpreter_url: &str,
) -> SabrResult<Value> {
    let get = |k: &str| {
        challenge
            .get(k)
            .cloned()
            .ok_or_else(|| SabrError::Attestation(format!("challenge missing {k}")))
    };
    Ok(serde_json::json!({
        "interpreterJavascript": {
            "privateDoNotAccessOrElseSafeScriptWrappedValue": interpreter_js,
            "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue": interpreter_url,
        },
        "interpreterHash": get("interpreterHash")?,
        "program": get("program")?,
        "globalName": get("globalName")?,
    }))
}

fn base64url_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Mint PO tokens: run the BotGuard interpreter in a Node vm context,
/// exchange its snapshot at the GenerateIT endpoint, then mint one
/// token bound to the visitorData (player requests) and one bound to
/// the videoId (streaming URLs). Returns (player_token, streaming_token)
/// already base64url-encoded.
// ---------------------------------------------------------------------------
// PO-token minting via headless Chromium (CDP), mirroring the Metrolist
// harness: BotGuard's VM registers its minter factory only in a real
// browser environment, so we drive a sandbox Chromium over the DevTools
// protocol on about:blank (no page load, no visible window) and run the
// snapshot/minter protocol there. The HTTP exchanges (attestation
// interpreter fetch, GenerateIT) stay in Rust.
// ---------------------------------------------------------------------------

fn find_chromium() -> Option<std::path::PathBuf> {
    if let Ok(explicit) = std::env::var("INNERTUBEX_CHROMIUM") {
        let p = std::path::PathBuf::from(&explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(var) {
                for rel in [
                    "Google\\Chrome\\Application\\chrome.exe",
                    "Microsoft\\Edge\\Application\\msedge.exe",
                    "Chromium\\Application\\chrome.exe",
                ] {
                    let cand = std::path::PathBuf::from(&base).join(rel);
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in [
                "chromium",
                "chromium.exe",
                "google-chrome",
                "google-chrome-stable",
                "chrome",
                "chrome.exe",
                "microsoft-edge",
                "msedge",
                "msedge.exe",
            ] {
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    for cand in [
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/snap/bin/chromium",
    ] {
        let p = std::path::PathBuf::from(cand);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

struct Cdp {
    cmd_tx: tokio::sync::mpsc::Sender<String>,
    pending: std::sync::Arc<
        std::sync::Mutex<
            std::collections::HashMap<u64, tokio::sync::oneshot::Sender<Value>>,
        >,
    >,
    next_id: std::sync::atomic::AtomicU64,
}

impl Cdp {
    async fn connect(url: &str) -> SabrResult<Self> {
        #[allow(unused_imports)]
        use futures_util::{SinkExt, StreamExt};
        let (ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .map_err(|e| SabrError::Attestation(format!("cdp connect: {e}")))?;
        let (mut write, mut read) = ws.split();
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<String>(64);
        let pending: std::sync::Arc<
            std::sync::Mutex<
                std::collections::HashMap<u64, tokio::sync::oneshot::Sender<Value>>,
            >,
        > = std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
        let pending_writer = std::sync::Arc::clone(&pending);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    cmd = cmd_rx.recv() => {
                        match cmd {
                            Some(text) => {
                                if write.send(tokio_tungstenite::tungstenite::Message::Text(text.into())).await.is_err() {
                                    break;
                                }
                            }
                            None => break,
                        }
                    }
                    msg = read.next() => {
                        match msg {
                            Some(Ok(tokio_tungstenite::tungstenite::Message::Text(text))) => {
                                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                                    if let Some(id) = v.get("id").and_then(|x| x.as_u64()) {
                                        let sender = pending_writer.lock().ok().and_then(|mut m| m.remove(&id));
                                        if let Some(sender) = sender {
                                            let _ = sender.send(v);
                                        }
                                    }
                                }
                            }
                            Some(Ok(_)) => {}
                            _ => break,
                        }
                    }
                }
            }
        });
        Ok(Self {
            cmd_tx,
            pending,
            next_id: std::sync::atomic::AtomicU64::new(1),
        })
    }

    async fn call(&self, method: &str, params: Value) -> SabrResult<Value> {
        let id = self.next_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.pending
            .lock()
            .map_err(|e| SabrError::Attestation(e.to_string()))?
            .insert(id, tx);
        let msg = serde_json::json!({"id": id, "method": method, "params": params}).to_string();
        self.cmd_tx
            .send(msg)
            .await
            .map_err(|_| SabrError::Attestation("cdp channel closed".into()))?;
        let v = tokio::time::timeout(std::time::Duration::from_secs(30), rx)
            .await
            .map_err(|_| SabrError::Attestation(format!("cdp timeout on {method}")))?
            .map_err(|_| SabrError::Attestation("cdp response lost".into()))?;
        if let Some(err) = v.get("error") {
            return Err(SabrError::Attestation(format!("cdp {method}: {err}")));
        }
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn eval(&self, expression: &str) -> SabrResult<String> {
        let r = self
            .call(
                "Runtime.evaluate",
                serde_json::json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": false,
                }),
            )
            .await?;
        if r.get("exceptionDetails").is_some() {
            return Err(SabrError::Attestation("browser JS failed".into()));
        }
        // returnByValue yields real JSON values: normalize booleans and
        // numbers to their text form (comparisons like `ready === "true"`
        // depend on it — a boolean true is not a string).
        Ok(match r.pointer("/result/value") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Bool(b)) => b.to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        })
    }

    async fn poll_ready(&self) -> SabrResult<String> {
        for _ in 0..1600 {
            let raw = self.eval("JSON.stringify(globalThis.__po || null)").await?;
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                match v.get("state").and_then(|s| s.as_str()) {
                    Some("ready") => {
                        return Ok(v
                            .get("value")
                            .and_then(|x| x.as_str())
                            .unwrap_or_default()
                            .to_string())
                    }
                    Some("error") => {
                        let detail = v
                            .get("error")
                            .and_then(|x| x.as_str())
                            .unwrap_or("browser token computation failed");
                        return Err(SabrError::Attestation(detail.to_string()));
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        Err(SabrError::Attestation("browser token computation timed out".into()))
    }
}

const CDP_PAGE_BOUND_SCRIPT: &str = r###"
var bgVmFunctions = null;
var poTokenMinter = null;
function loadBotGuard(challengeData) {
  var bgVm = window[challengeData.globalName];
  bgVmFunctions = null;
  if (!bgVm || !bgVm.a) throw new Error("BotGuard VM is unavailable");
  var vmLoad = bgVm.a(challengeData.program, function(asyncSnapshotFunction, shutdownFunction, passEventFunction, checkCameraFunction) {
    bgVmFunctions = { asyncSnapshotFunction: asyncSnapshotFunction, shutdownFunction: shutdownFunction, passEventFunction: passEventFunction, checkCameraFunction: checkCameraFunction };
  }, true, undefined, function() {}, [[], []], undefined, false,
    [function() {}, function() {}, function() {}, function() {}, function() {}]);
  return Promise.resolve(vmLoad).then(function() {
    return new Promise(function(resolve, reject) {
      var attempts = 0;
      var interval = setInterval(function() {
        if (bgVmFunctions && bgVmFunctions.asyncSnapshotFunction) { clearInterval(interval); resolve(bgVmFunctions); }
        else if (++attempts >= 10000) { clearInterval(interval); reject(new Error("Timed out waiting for BotGuard snapshot")); }
      }, 1);
    });
  });
}
function snapshot(vmFunctions, webPoSignalOutput) {
  return new Promise(function(resolve, reject) {
    try { vmFunctions.asyncSnapshotFunction(function(response) { resolve(response); }, [undefined, undefined, webPoSignalOutput, undefined]); }
    catch (error) { reject(error); }
  });
}
function runBotGuard(challengeData) {
  var interpreter = challengeData.interpreterJavascript.privateDoNotAccessOrElseSafeScriptWrappedValue;
  if (!interpreter) throw new Error("BotGuard interpreter is unavailable");
  new Function(interpreter)();
  var webPoSignalOutput = [];
  return loadBotGuard({ globalName: challengeData.globalName, program: challengeData.program })
    .then(function(vmFunctions) { return snapshot(vmFunctions, webPoSignalOutput); })
    .then(function(response) { return { webPoSignalOutput: webPoSignalOutput, botguardResponse: response }; });
}
async function createPoTokenMinter(webPoSignalOutput, integrityToken) {
  var getMinter = webPoSignalOutput[0];
  if (typeof getMinter !== "function") throw new Error("BotGuard minter factory is unavailable: [len=" + webPoSignalOutput.length + " types=" + webPoSignalOutput.map(function (x) { return x === null ? 'null' : typeof x; }).join(",") + "]");
  poTokenMinter = await getMinter(integrityToken);
  if (typeof poTokenMinter !== "function") throw new Error("BotGuard minter is unavailable");
}
async function obtainPoToken(identifier) {
  if (!poTokenMinter) throw new Error("BotGuard minter has not been initialized");
  var result = await poTokenMinter(identifier);
  if (!(result instanceof Uint8Array)) throw new Error("BotGuard returned an invalid token");
  return Array.from(result).join(",");
}
"###;

fn decode_base64_tolerant(s: &str) -> Vec<u8> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    let vals: Vec<u32> = s
        .bytes()
        .filter_map(|c| if c == b'=' { None } else { val(c) })
        .collect();
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        let mut n: u32 = 0;
        for (i, v) in chunk.iter().enumerate() {
            n |= v << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

struct CdpBrowser {
    child: std::process::Child,
    cdp: Cdp,
    profile: std::path::PathBuf,
}

/// One long-lived headless Chromium reused across mints (spawn cost and
/// profile setup paid once per process, like the Metrolist harness).
static CDP_BROWSER: tokio::sync::Mutex<Option<CdpBrowser>> =
    tokio::sync::Mutex::const_new(None);

/// Spawn a tiny watchdog that kills the browser when this process
/// exits (the yt-rust crate forbids unsafe code, so no Win32 job
/// objects; a sleeping PowerShell loop is the safe equivalent).
#[cfg(windows)]
fn spawn_parent_watchdog(browser_pid: u32) {
    let parent_pid = std::process::id();
    let script = format!(
        "while (Get-Process -Id {parent_pid} -ErrorAction SilentlyContinue) {{ Start-Sleep -Seconds 1 }}; Stop-Process -Id {browser_pid} -Force -ErrorAction SilentlyContinue"
    );
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(not(windows))]
fn spawn_parent_watchdog(_browser_pid: u32) {}
async fn spawn_cdp_with_profile(
    client: &reqwest::Client,
    chromium: &std::path::Path,
    profile: &std::path::Path,
) -> SabrResult<Option<CdpBrowser>> {
    #[cfg(debug_assertions)]
    let started = std::time::Instant::now();
    std::fs::create_dir_all(profile)?;
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    drop(listener);
    let mut child = std::process::Command::new(chromium)
        .arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-background-networking")
        .arg("--disable-extensions")
        .arg("--disable-component-update")
        .arg("--variations-server-url=")
        .arg("--disable-features=Translate,MediaRouter,OptimizationHints")
        .arg("--disable-hang-monitor")
        .arg("--lang=en-US")
        .arg("--mute-audio")
        .arg(format!("--remote-debugging-port={port}"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--user-agent={USER_AGENT}"))
        .arg("about:blank")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    spawn_parent_watchdog(child.id());
    let list_url = format!("http://127.0.0.1:{port}/json/list");
    let mut ws_url: Option<String> = None;
    for _ in 0..500 {
        if let Ok(resp) = client.get(&list_url).send().await {
            if let Ok(targets) = resp.json::<Value>().await {
                if let Some(arr) = targets.as_array() {
                    for t in arr {
                        if t.get("type").and_then(|v| v.as_str()) == Some("page") {
                            if let Some(u) =
                                t.get("webSocketDebuggerUrl").and_then(|v| v.as_str())
                            {
                                ws_url = Some(u.to_string());
                                break;
                            }
                        }
                    }
                }
            }
        }
        if ws_url.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let ws_url = match ws_url {
        Some(u) => u,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
    };
    let cdp = Cdp::connect(&ws_url).await?;
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] chromium devtools ready in {:?}", started.elapsed());
    Ok(Some(CdpBrowser {
        child,
        cdp,
        profile: profile.to_path_buf(),
    }))
}

async fn spawn_cdp_browser(client: &reqwest::Client) -> SabrResult<CdpBrowser> {
    let chromium = find_chromium().ok_or(SabrError::NodeMissing)?;
    // A reused profile skips Chromium's slow first-run setup on later
    // launches; if another instance holds it (or it is wedged), fall
    // back to a throwaway per-process profile.
    let fixed_profile = std::env::temp_dir().join("vey-cdp");
    if let Some(browser) = spawn_cdp_with_profile(client, &chromium, &fixed_profile).await? {
        return Ok(browser);
    }
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] shared chromium profile unavailable; using temp profile");
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let profile = std::env::temp_dir().join(format!(
        "vey-cdp-{}-{serial}",
        std::process::id()
    ));
    spawn_cdp_with_profile(client, &chromium, &profile)
        .await?
        .ok_or_else(|| SabrError::Attestation("chromium devtools unavailable".into()))
}

/// A PO minter initialized once (snapshot + GenerateIT) can mint fresh
/// identifiers on demand: the visitor-bound player token is cached and
/// only the video-bound streaming token is re-minted per track. That
/// skips the whole BotGuard snapshot exchange for follow-up tracks.
struct MintReuse {
    visitor: String,
    player_token: String,
    base_url: String,
    expires_at: std::time::Instant,
}

static MINT_REUSE: std::sync::Mutex<Option<MintReuse>> = std::sync::Mutex::new(None);
static LAST_BASE_URL: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn decode_token_csv(csv: &str) -> SabrResult<String> {
    let bytes: Vec<u8> = csv
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.trim()
                .parse::<u8>()
                .map_err(|e| SabrError::Attestation(e.to_string()))
        })
        .collect::<SabrResult<Vec<u8>>>()?;
    if bytes.is_empty() || bytes.len() > 64 * 1024 {
        return Err(SabrError::Attestation("token byte list out of range".into()));
    }
    Ok(base64url_encode(&bytes))
}

async fn mint_one_cdp(cdp: &Cdp, identifier: &str) -> SabrResult<String> {
    let bytes: Vec<String> = identifier.bytes().map(|b| b.to_string()).collect();
    cdp.eval(&format!(
        "globalThis.__po = {{state:'running'}}; obtainPoToken(new Uint8Array([{}])).then(t => {{ globalThis.__po = {{state:'ready', value:t}}; }}).catch(e => {{ globalThis.__po = {{state:'error', error:String(e && e.stack || e).slice(0, 400)}}; }}); 'started';",
        bytes.join(",")
    ))
    .await?;
    cdp.poll_ready().await
}

async fn mint_streaming_only(cdp: &Cdp, video_id: &str) -> SabrResult<String> {
    let csv = mint_one_cdp(cdp, video_id).await?;
    decode_token_csv(&csv)
}

/// Mint both tokens from the already-initialized page minter (no
/// snapshot/GenerateIT round). Used by the fast path; callers fall back
/// to a full mint on any failure.
async fn mint_tokens_reuse_only(
    visitor: &str,
    video_id: &str,
) -> SabrResult<(String, String)> {
    let mut guard = CDP_BROWSER.lock().await;
    let alive = match guard.as_mut() {
        Some(b) => b.child.try_wait().map(|s| s.is_none()).unwrap_or(false),
        None => false,
    };
    if !alive {
        return Err(SabrError::Attestation("no live po minter".into()));
    }
    let cdp = &guard.as_mut().expect("alive above").cdp;
    let player_csv = mint_one_cdp(cdp, visitor).await?;
    let streaming_csv = mint_one_cdp(cdp, video_id).await?;
    Ok((decode_token_csv(&player_csv)?, decode_token_csv(&streaming_csv)?))
}

async fn ensure_cdp_browser_in(
    guard: &mut Option<CdpBrowser>,
    client: &reqwest::Client,
) -> SabrResult<()> {
    let alive = match guard.as_mut() {
        Some(b) => b.child.try_wait().map(|s| s.is_none()).unwrap_or(false),
        None => false,
    };
    if !alive {
        if let Some(mut old) = guard.take() {
            let _ = old.child.kill();
            let _ = old.child.wait();
            for _ in 0..5 {
                if std::fs::remove_dir_all(&old.profile).is_ok() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
        // A fresh page has no initialized minter: never reuse across it.
        if let Ok(mut state) = MINT_REUSE.lock() {
            *state = None;
        }
        *guard = Some(spawn_cdp_browser(client).await?);
    }
    Ok(())
}

async fn ensure_cdp_browser(client: &reqwest::Client) -> SabrResult<()> {
    let mut guard = CDP_BROWSER.lock().await;
    ensure_cdp_browser_in(&mut guard, client).await
}

async fn mint_po_tokens_cdp(
    client: &reqwest::Client,
    challenge_data: &Value,
    event_id: &str,
    visitor_data: &str,
    video_id: &str,
) -> SabrResult<(String, String, u64)> {
    let mut guard = CDP_BROWSER.lock().await;
    ensure_cdp_browser_in(&mut guard, client).await?;
    let browser = guard.as_mut().expect("ensured above");
    // Fast path: reuse the initialized minter for this visitor — only
    // the video-bound streaming token is minted fresh.
    let reusable_player = {
        let state = MINT_REUSE.lock().ok();
        state
            .as_ref()
            .and_then(|s| s.as_ref())
            .filter(|s| s.visitor == visitor_data && std::time::Instant::now() < s.expires_at)
            .map(|s| s.player_token.clone())
    };
    if let Some(player_token) = reusable_player {
        match mint_streaming_only(&browser.cdp, video_id).await {
            Ok(streaming_token) => {
                #[cfg(debug_assertions)]
                eprintln!("[yt-sabr] po minter reused (streaming token only)");
                return Ok((player_token, streaming_token, 0));
            }
            Err(e) => {
                #[cfg(debug_assertions)]
                eprintln!("[yt-sabr] po minter reuse failed ({e}); full mint");
                if let Ok(mut state) = MINT_REUSE.lock() {
                    *state = None;
                }
            }
        }
    }
    match mint_with_browser(
        client,
        &browser.cdp,
        challenge_data,
        event_id,
        visitor_data,
        video_id,
    )
    .await
    {
        Ok((player_token, streaming_token, lifetime)) => {
            let ttl_secs = if lifetime == 0 {
                300
            } else {
                lifetime.clamp(30, 600)
            };
            if let Ok(mut state) = MINT_REUSE.lock() {
                *state = Some(MintReuse {
                    visitor: visitor_data.to_string(),
                    player_token: player_token.clone(),
                    base_url: LAST_BASE_URL.lock().map(|u| u.clone()).unwrap_or_default(),
                    expires_at: std::time::Instant::now()
                        + std::time::Duration::from_secs(ttl_secs),
                });
            }
            Ok((player_token, streaming_token, lifetime))
        }
        Err(e) => {
            if let Some(mut dead) = guard.take() {
                let _ = dead.child.kill();
                let _ = dead.child.wait();
            }
            Err(e)
        }
    }
}

async fn mint_with_browser(
    client: &reqwest::Client,
    cdp: &Cdp,
    challenge_data: &Value,
    event_id: &str,
    visitor_data: &str,
    video_id: &str,
) -> SabrResult<(String, String, u64)> {
    let _ = client;
    #[cfg(debug_assertions)]
    let started = std::time::Instant::now();
    cdp.call("Runtime.enable", serde_json::json!({})).await?;
    // The BotGuard VM only registers its minter factory on a
    // youtube.com origin; navigate to the tiny robots.txt document
    // first (same trick as the Metrolist harness). Warm mints reuse
    // the page the previous mint left behind instead of paying
    // another navigation.
    let already_there = cdp
        .eval("location.href === 'https://www.youtube.com/robots.txt' && document.readyState !== 'loading'")
        .await
        .unwrap_or_default();
    if already_there != "true" {
        cdp.call("Page.enable", serde_json::json!({})).await?;
        cdp.call(
            "Page.navigate",
            serde_json::json!({"url": "https://www.youtube.com/robots.txt"}),
        )
        .await?;
        for _ in 0..1000 {
            let ready = cdp
                .eval("location.href === 'https://www.youtube.com/robots.txt' && document.readyState !== 'loading'")
                .await
                .unwrap_or_default();
            if ready == "true" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] mint page ready in {:?}", started.elapsed());
    cdp.eval(CDP_PAGE_BOUND_SCRIPT).await?;
    cdp.eval(&format!(
        "globalThis.yt = {{ config_: {{ EVENT_ID: {} }} }}; window.yt = globalThis.yt; globalThis.__po = {{state:'running'}}; runBotGuard({}).then(r => {{ globalThis.__signal = r.webPoSignalOutput; globalThis.__po = {{state:'ready', value:r.botguardResponse}}; }}).catch(e => {{ globalThis.__po = {{state:'error', error:String(e && e.stack || e).slice(0, 400)}}; }}); 'started';",
        serde_json::to_string(event_id)?,
        serde_json::to_string(challenge_data)?
    ))
    .await?;
    let snapshot = cdp.poll_ready().await?;
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] mint snapshot ready in {:?}", started.elapsed());
    // Exchange the snapshot for an integrity token.
    let resp = client
        .post("https://www.youtube.com/api/jnn/v1/GenerateIT")
        .header("Content-Type", "application/json+protobuf")
        .header("Accept", "application/json")
        .header("User-Agent", USER_AGENT)
        .header("x-goog-api-key", "AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw")
        .header("x-user-agent", "grpc-web-javascript/0.1")
        .body(serde_json::json!(["O43z0dpjhgX20SCx4KAo", snapshot]).to_string())
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(SabrError::Status(resp.status().as_u16()));
    }
    let integrity: Value = resp.json().await?;
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] mint GenerateIT done in {:?}", started.elapsed());
    let arr = integrity
        .as_array()
        .ok_or_else(|| SabrError::Attestation("GenerateIT response is not an array".into()))?;
    let token_b64 = arr
        .iter()
        .find_map(|v| v.as_str().filter(|s| s.len() > 20))
        .ok_or_else(|| SabrError::Attestation("GenerateIT token missing".into()))?;
    let lifetime = arr.iter().find_map(|v| v.as_u64()).unwrap_or(3600);
    let token_bytes = decode_base64_tolerant(token_b64);
    let token_js = format!(
        "new Uint8Array([{}])",
        token_bytes
            .iter()
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    // The VM registers its minter factory in the signal array
    // asynchronously after snapshot; wait for it before minting.
    for _ in 0..3000 {
        let t = cdp
            .eval("typeof (globalThis.__signal || [])[0]")
            .await
            .unwrap_or_default();
        if t == "function" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] mint factory ready in {:?}", started.elapsed());
    cdp.eval(&format!(
        "globalThis.__po = {{state:'running'}}; createPoTokenMinter(globalThis.__signal, {token_js}).then(() => {{ globalThis.__po = {{state:'ready', value:'ready'}}; }}).catch(e => {{ globalThis.__po = {{state:'error', error:String(e && e.stack || e).slice(0, 400)}}; }}); 'started';"
    ))
    .await?;
    cdp.poll_ready().await?;
    let mint_one = |identifier: &str| -> String {
        let bytes: Vec<String> = identifier.bytes().map(|b| b.to_string()).collect();
        format!(
            "globalThis.__po = {{state:'running'}}; obtainPoToken(new Uint8Array([{}])).then(t => {{ globalThis.__po = {{state:'ready', value:t}}; }}).catch(e => {{ globalThis.__po = {{state:'error', error:String(e && e.stack || e).slice(0, 400)}}; }}); 'started';",
            bytes.join(",")
        )
    };
    cdp.eval(&mint_one(visitor_data)).await?;
    let player_csv = cdp.poll_ready().await?;
    cdp.eval(&mint_one(video_id)).await?;
    let streaming_csv = cdp.poll_ready().await?;
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] mint tokens ready in {:?}", started.elapsed());
    let decode_csv = |csv: &str| -> SabrResult<String> {
        let bytes: Vec<u8> = csv
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.trim()
                    .parse::<u8>()
                    .map_err(|e| SabrError::Attestation(e.to_string()))
            })
            .collect::<SabrResult<Vec<u8>>>()?;
        if bytes.is_empty() || bytes.len() > 64 * 1024 {
            return Err(SabrError::Attestation("token byte list out of range".into()));
        }
        Ok(base64url_encode(&bytes))
    };
    Ok((decode_csv(&player_csv)?, decode_csv(&streaming_csv)?, lifetime))
}


fn mint_po_tokens_sync(
    challenge_data: &Value,
    event_id: &str,
    visitor_data: &str,
    video_id: &str,
) -> SabrResult<(String, String, u64)> {
    let node = find_node().ok_or(SabrError::NodeMissing)?;
    let input = serde_json::json!({
        "challengeData": challenge_data,
        "eventId": event_id,
        "visitorData": visitor_data,
        "videoId": video_id,
        "userAgent": USER_AGENT,
    });
    let script = format!(
        "globalThis.__INPUT__ = {};\n{BOTGUARD_HARNESS}",
        input.to_string()
    );
    use std::io::Write;
    let mut child = std::process::Command::new(&node)
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or(SabrError::NodeMissing)?;
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(script.as_bytes());
    });
    let output = child.wait_with_output()?;
    let _ = writer.join();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let last_line = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .ok_or_else(|| {
            let stderr = String::from_utf8_lossy(&output.stderr);
            SabrError::Attestation(format!(
                "botguard harness produced no output: {}",
                stderr.trim().chars().take(300).collect::<String>()
            ))
        })?;
    let parsed: Value =
        serde_json::from_str(last_line).map_err(|e| SabrError::Attestation(e.to_string()))?;
    if let Some(err) = parsed.get("error").and_then(|v| v.as_str()) {
        return Err(SabrError::Attestation(err.to_string()));
    }
    let decode_csv = |csv: Option<&str>| -> SabrResult<String> {
        let csv = csv.ok_or_else(|| SabrError::Attestation("missing token bytes".into()))?;
        let bytes: Vec<u8> = csv
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.trim()
                    .parse::<u8>()
                    .map_err(|e| SabrError::Attestation(e.to_string()))
            })
            .collect::<SabrResult<Vec<u8>>>()?;
        if bytes.is_empty() || bytes.len() > 64 * 1024 {
            return Err(SabrError::Attestation("token byte list out of range".into()));
        }
        Ok(base64url_encode(&bytes))
    };
    let player = decode_csv(parsed.get("player").and_then(|v| v.as_str()).map(|s| s))?;
    let streaming = decode_csv(parsed.get("streaming").and_then(|v| v.as_str()).map(|s| s))?;
    let lifetime = parsed
        .get("lifetime")
        .and_then(|v| v.as_u64())
        .unwrap_or(3600);
    Ok((player, streaming, lifetime))
}

const BOTGUARD_HARNESS: &str = r###"(() => {
  const inp = globalThis.__INPUT__;
  const vm = require('vm');
  const ctx = {
    console: console,
    URL: URL,
    URLSearchParams: URLSearchParams,
    setTimeout: setTimeout, clearTimeout: clearTimeout,
    setInterval: setInterval, clearInterval: clearInterval,
    fetch: fetch,
    TextEncoder: TextEncoder, TextDecoder: TextDecoder,
    atob: atob, btoa: btoa,
    Uint8Array: Uint8Array, Uint8ClampedArray: Uint8ClampedArray, ArrayBuffer: ArrayBuffer,
    Promise: Promise, Error: Error, JSON: JSON, Math: Math, Date: Date,
    Object: Object, Array: Array, String: String, Number: Number, Boolean: Boolean,
    RegExp: RegExp, Symbol: Symbol, Map: Map, Set: Set, WeakMap: WeakMap, WeakSet: WeakSet,
    performance: { now: function () { return Date.now(); } },
    location: new URL('https://www.youtube.com/watch?v=yt-dlp-wins'),
    navigator: {
      userAgent: inp.userAgent,
      platform: 'Win32',
      languages: ['en-US', 'en'],
      language: 'en-US',
      hardwareConcurrency: 8,
      maxTouchPoints: 0,
      vendor: 'Google Inc.',
      vendorSub: '',
      product: 'Gecko',
      productSub: '20030107',
      appCodeName: 'Mozilla',
      appName: 'Netscape',
      appVersion: '5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36',
      cookieEnabled: true,
      onLine: true,
      webdriver: false,
      userAgentData: {
        brands: [
          { brand: 'Chromium', version: '134' },
          { brand: 'Google Chrome', version: '134' },
          { brand: 'Not:A-Brand', version: '24' },
        ],
        mobile: false,
        platform: 'Windows',
        getHighEntropyValues: async function () {
          return {
            architecture: 'x86',
            bitness: '64',
            brands: [
              { brand: 'Chromium', version: '134' },
              { brand: 'Google Chrome', version: '134' },
              { brand: 'Not:A-Brand', version: '24' },
            ],
            fullVersionList: [{ brand: 'Google Chrome', version: '134.0.0.0' }],
            mobile: false,
            model: '',
            platform: 'Windows',
            platformVersion: '19.0.0',
            uaFullVersion: '134.0.0.0',
            wow64: false,
          };
        },
      },
      plugins: { length: 0 },
      mimeTypes: { length: 0 },
    },
    screen: { width: 1920, height: 1080, availWidth: 1920, availHeight: 1040, availTop: 0, availLeft: 0, colorDepth: 24, pixelDepth: 24, isExtended: false },
    innerWidth: 1920, innerHeight: 1040, outerWidth: 1920, outerHeight: 1080,
    screenX: 0, screenY: 0, devicePixelRatio: 1,
    document: Object.create(null),
  };
  ctx.document.createElement = function () {
    return {
      style: {},
      width: 300, height: 150,
      getContext: function () {
        return {
          canvas: {},
          fillStyle: '', fillRect: function () {}, fillText: function () {},
          getParameter: function () { return ''; },
          getExtension: function () { return null; },
          getSupportedExtensions: function () { return []; },
          measureText: function () { return { width: 0 }; },
        };
      },
      toDataURL: function () { return 'data:,'; },
      setAttribute: function () {},
      appendChild: function () {},
      addEventListener: function () {},
    };
  };
  ctx.document.createElementNS = ctx.document.createElement;
  ctx.document.documentElement = { style: {}, clientWidth: 1920, clientHeight: 1040 };
  ctx.document.head = { appendChild: function () {} };
  ctx.document.body = { appendChild: function () {} };
  ctx.document.addEventListener = function () {};
  ctx.document.getElementById = function () { return null; };
  ctx.document.querySelector = function () { return null; };
  ctx.document.querySelectorAll = function () { return []; };
  ctx.document.visibilityState = 'visible';
  ctx.document.hidden = false;
  ctx.document.referrer = '';
  ctx.XMLHttpRequest = function () {
    this.open = function () {};
    this.send = function () {};
    this.setRequestHeader = function () {};
    this.addEventListener = function () {};
  };
  ctx.globalThis = ctx;
  ctx.window = ctx;
  ctx.self = ctx;
  vm.createContext(ctx);
  const code = `
    var __mkEl = function () {
      var el = { style: {}, width: 300, height: 150, childNodes: [], children: [],
        getContext: function (kind) {
          if (kind === 'webgl' || kind === 'experimental-webgl') {
            return { canvas: el, VERSION: 7938, VENDOR: 7936, RENDERER: 7937,
              getParameter: function (p) {
                if (p === 7936) return 'Google Inc. (Intel)';
                if (p === 7937) return 'ANGLE (Intel, Intel(R) UHD Graphics 620, OpenGL 4.5)';
                if (p === 7938) return 'WebGL 1.0';
                return null;
              },
              getExtension: function () { return null; },
              getSupportedExtensions: function () { return ['WEBGL_debug_renderer_info']; },
              getShaderPrecisionFormat: function () { return { rangeMin: 127, rangeMax: 127, precision: 23 }; },
              fillStyle: '', fillRect: function () {}, fillText: function () {}, measureText: function () { return { width: 42 }; } };
          }
          return { canvas: el, fillStyle: '', fillRect: function () {}, fillText: function () {},
            getParameter: function () { return ''; }, getExtension: function () { return null; },
            getSupportedExtensions: function () { return []; }, measureText: function () { return { width: 42 }; },
            getImageData: function (x, y, w, h) { return { data: new Uint8ClampedArray(w * h * 4), width: w, height: h }; },
            putImageData: function () {}, drawImage: function () {}, save: function () {}, restore: function () {},
            translate: function () {}, scale: function () {}, rotate: function () {}, beginPath: function () {},
            moveTo: function () {}, lineTo: function () {}, closePath: function () {}, stroke: function () {}, fill: function () {}, arc: function () {} };
        },
        toDataURL: function () { return 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='; },
        setAttribute: function () {}, getAttribute: function () { return null; },
        appendChild: function (c) { return c; }, removeChild: function (c) { return c; },
        addEventListener: function () {}, removeEventListener: function () {},
        getBoundingClientRect: function () { return { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0 }; },
        querySelector: function () { return null; }, querySelectorAll: function () { return []; },
        cloneNode: function () { return __mkEl(); } };
      return el;
    };
    var HTMLElement = function () {};
    var Element = function () {};
    var Node = function () {};
    var document = {
      createElement: __mkEl, createElementNS: __mkEl,
      getElementById: function () { return null; },
      querySelector: function () { return null; },
      querySelectorAll: function () { return []; },
      documentElement: { style: {}, clientWidth: 1920, clientHeight: 1040, appendChild: function () {} },
      head: { appendChild: function () {} },
      body: { appendChild: function () {}, style: {} },
      addEventListener: function () {}, removeEventListener: function () {},
      visibilityState: 'visible', hidden: false, readyState: 'complete', referrer: '', cookie: '',
    };
    var navigator = {
      userAgent: __USER_AGENT__,
      platform: 'Win32', languages: ['en-US', 'en'], language: 'en-US',
      hardwareConcurrency: 8, maxTouchPoints: 0, vendor: 'Google Inc.', vendorSub: '',
      product: 'Gecko', productSub: '20030107', appCodeName: 'Mozilla', appName: 'Netscape',
      appVersion: '5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36',
      cookieEnabled: true, onLine: true, webdriver: false,
      userAgentData: {
        brands: [{ brand: 'Chromium', version: '134' }, { brand: 'Google Chrome', version: '134' }, { brand: 'Not:A-Brand', version: '24' }],
        mobile: false, platform: 'Windows',
        getHighEntropyValues: async function () { return { architecture: 'x86', bitness: '64', brands: [{ brand: 'Chromium', version: '134' }, { brand: 'Google Chrome', version: '134' }, { brand: 'Not:A-Brand', version: '24' }], fullVersionList: [{ brand: 'Google Chrome', version: '134.0.0.0' }], mobile: false, model: '', platform: 'Windows', platformVersion: '19.0.0', uaFullVersion: '134.0.0.0', wow64: false }; },
      },
      plugins: { length: 0 }, mimeTypes: { length: 0 },
    };
    var screen = { width: 1920, height: 1080, availWidth: 1920, availHeight: 1040, availTop: 0, availLeft: 0, colorDepth: 24, pixelDepth: 24, isExtended: false };
    var location = new URL('https://www.youtube.com/watch?v=yt-dlp-wins');
    globalThis.window = globalThis;
    globalThis.self = globalThis;
    globalThis.addEventListener = function () {};
    globalThis.removeEventListener = function () {};
    globalThis.localStorage = { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} };
    globalThis.sessionStorage = globalThis.localStorage;
    globalThis.chrome = { runtime: {} };
    globalThis.OfflineAudioContext = function () {
      this.createOscillator = function () { return { type: '', frequency: { value: 0 }, connect: function () {}, start: function () {}, stop: function () {} }; };
      this.createDynamicsCompressor = function () { return { threshold: { value: 0 }, knee: { value: 0 }, ratio: { value: 0 }, attack: { value: 0 }, release: { value: 0 }, connect: function () {} }; };
      this.createGain = function () { return { gain: { value: 0 }, connect: function () {} }; };
      this.destination = {};
      this.startRendering = function () { return Promise.resolve({ getChannelData: function () { return new Float32Array(16); } }); };
    };
    globalThis.AudioContext = globalThis.OfflineAudioContext;
    if (globalThis.document) {
      globalThis.document.fonts = { check: function () { return true; }, load: function () { return Promise.resolve([]); } };
    }
    globalThis.innerWidth = 1920; globalThis.innerHeight = 1040;
    globalThis.outerWidth = 1920; globalThis.outerHeight = 1080;
    globalThis.screenX = 0; globalThis.screenY = 0; globalThis.devicePixelRatio = 1;
    globalThis.yt = { config_: { EVENT_ID: __EVENT_ID__ } };
    var bgVmFunctions = null;
    var poTokenMinter = null;
    function loadBotGuard(challengeData) {
      var bgVm = window[challengeData.globalName];
      bgVmFunctions = null;
      if (!bgVm || !bgVm.a) throw new Error("BotGuard VM is unavailable");
      var vmLoad = bgVm.a(challengeData.program, function (asyncSnapshotFunction, shutdownFunction, passEventFunction, checkCameraFunction) {
        bgVmFunctions = { asyncSnapshotFunction: asyncSnapshotFunction, shutdownFunction: shutdownFunction, passEventFunction: passEventFunction, checkCameraFunction: checkCameraFunction };
      }, true, undefined, function () {}, [[], []], undefined, false,
        [function () {}, function () {}, function () {}, function () {}, function () {}]);
      return Promise.resolve(vmLoad).then(function () {
        return new Promise(function (resolve, reject) {
          var attempts = 0;
          var interval = setInterval(function () {
            if (bgVmFunctions && bgVmFunctions.asyncSnapshotFunction) { clearInterval(interval); resolve(bgVmFunctions); }
            else if (++attempts >= 10000) { clearInterval(interval); reject(new Error("Timed out waiting for BotGuard snapshot")); }
          }, 1);
        });
      });
    }
    function snapshot(vmFunctions, webPoSignalOutput) {
      return new Promise(function (resolve, reject) {
        try { vmFunctions.asyncSnapshotFunction(function (response) { resolve(response); }, [undefined, undefined, webPoSignalOutput, undefined]); }
        catch (error) { reject(error); }
      });
    }
    function runBotGuard(challengeData) {
      var interpreter = challengeData.interpreterJavascript.privateDoNotAccessOrElseSafeScriptWrappedValue;
      if (!interpreter) throw new Error("BotGuard interpreter is unavailable");
      new Function(interpreter)();
      var webPoSignalOutput = [];
      return loadBotGuard({ globalName: challengeData.globalName, program: challengeData.program })
        .then(function (vmFunctions) { return snapshot(vmFunctions, webPoSignalOutput); })
        .then(function (response) { return { webPoSignalOutput: webPoSignalOutput, botguardResponse: response }; });
    }
    async function createPoTokenMinter(webPoSignalOutput, integrityToken) {
      var getMinter = webPoSignalOutput[0];
      if (typeof getMinter !== "function") throw new Error("BotGuard minter factory is unavailable: [" + webPoSignalOutput.map(function (x) { return x === null ? 'null' : typeof x; }).join(",") + "] len=" + webPoSignalOutput.length);
      poTokenMinter = await getMinter(integrityToken);
      if (typeof poTokenMinter !== "function") throw new Error("BotGuard minter is unavailable");
    }
    async function obtainPoToken(identifier) {
      if (!poTokenMinter) throw new Error("BotGuard minter has not been initialized");
      var result = await poTokenMinter(identifier);
      if (!(result instanceof Uint8Array)) throw new Error("BotGuard returned an invalid token");
      return Array.from(result).join(",");
    }
    globalThis.__mintAll = async function () {
      const r = await runBotGuard(__CHALLENGE_DATA__);
      const resp = await fetch('https://www.youtube.com/api/jnn/v1/GenerateIT', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json+protobuf',
          'Accept': 'application/json',
          'User-Agent': __USER_AGENT__,
          'x-goog-api-key': 'AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw',
          'x-user-agent': 'grpc-web-javascript/0.1',
        },
        body: JSON.stringify(["O43z0dpjhgX20SCx4KAo", r.botguardResponse]),
      });
      const integrity = await resp.json();
      if (!resp.ok || !Array.isArray(integrity)) {
        throw new Error('GenerateIT failed status=' + resp.status + ' body=' + JSON.stringify(integrity).slice(0, 200));
      }
      if (typeof integrity[0] !== 'string') {
        const alt = integrity.find((v) => typeof v === 'string' && v.length > 20);
        const life = integrity.find((v) => typeof v === 'number');
        if (!alt) {
          throw new Error('GenerateIT token missing: ' + JSON.stringify(integrity).slice(0, 300));
        }
        integrity[0] = alt;
        if (life !== undefined) integrity[1] = life;
      }
      let rawB64 = String(integrity[0]);
      let b64 = '';
      for (const ch of rawB64) {
        const c = ch.charCodeAt(0);
        const ok = (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || (c >= 48 && c <= 57) || ch === '-' || ch === '_' || ch === '.';
        if (ok) b64 += ch;
      }
      b64 = b64.split('-').join('+').split('_').join('/').split('.').join('=');
      while (b64.length % 4) b64 += '=';
      let bin;
      try { bin = atob(b64); } catch (e) {
        throw new Error('atob fail len=' + b64.length + ' cleanedHead=' + b64.slice(0, 80) + ' rawHead=' + String(integrity[0]).slice(0, 80));
      }
      const tokenBytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
      for (let attempt = 0; attempt < 100 && typeof r.webPoSignalOutput[0] !== 'function'; attempt++) {
        await new Promise(function (res) { setTimeout(res, 50); });
      }
      await createPoTokenMinter(r.webPoSignalOutput, tokenBytes);
      const enc = new TextEncoder();
      const player = await obtainPoToken(enc.encode(__VISITOR__));
      const streaming = await obtainPoToken(enc.encode(__VIDEO_ID__));
      return { player: player, streaming: streaming, lifetime: integrity[1] };
    };
  `.split('__EVENT_ID__').join(JSON.stringify(inp.eventId))
   .split('__CHALLENGE_DATA__').join(JSON.stringify(inp.challengeData))
   .split('__USER_AGENT__').join(JSON.stringify(inp.userAgent))
   .split('__VISITOR__').join(JSON.stringify(inp.visitorData))
   .split('__VIDEO_ID__').join(JSON.stringify(inp.videoId));
  vm.runInContext(code, ctx, { timeout: 30000 });
  Promise.resolve()
    .then(() => vm.runInContext('globalThis.__mintAll()', ctx, { timeout: 110000 }))
    .then((r) => { console.log(JSON.stringify(r)); process.exit(0); })
    .catch((e) => { console.log(JSON.stringify({ error: String(e && e.stack || e).slice(0, 400) })); process.exit(0); });
  setTimeout(() => process.exit(3), 115000);
})();
"###;

// ---------------------------------------------------------------------------
// JS challenge solving (sig / n transforms) via system Node
// ---------------------------------------------------------------------------

struct ClientSpec {
    name: &'static str,
    version: &'static str,
    header_name: &'static str,
    host: &'static str,
    origin: &'static str,
    api_key: &'static str,
    user_agent: &'static str,
}

const SPEC_WEB_REMIX: ClientSpec = ClientSpec {
    name: "WEB_REMIX",
    version: "1.20261208.11.00",
    header_name: "67",
    host: "https://music.youtube.com",
    origin: "https://music.youtube.com",
    api_key: "AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30",
    user_agent: USER_AGENT,
};

const SPEC_ANDROID_VR: ClientSpec = ClientSpec {
    name: "ANDROID_VR",
    version: "1.62.27",
    header_name: "28",
    host: "https://youtubei.googleapis.com",
    origin: "https://www.youtube.com",
    api_key: "AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8",
    user_agent: "com.google.android.apps.youtube.vr.oculus/1.62.27 (Linux; U; Android 12L; en_US; Quest 3 Build/SQ3A.220605.009.A1) gzip",
};

/// Pick the adaptive MP4 video format for a muted stage preview. The
/// surface only renders 480x270 and the whole file downloads before the
/// first frame, so time-to-first-frame is dominated by bytes: prefer the
/// *smallest file* that is still at least ~240p and within `max_height`,
/// instead of the sharpest-but-largest format under the cap. The tiny
/// 144p/240p itags (160/133) only win when nothing else exists: their UMP
/// media parts did not parse in live probing, while 134+ do.
fn pick_video_format<'a>(formats: &'a [Value], max_height: u32) -> Option<&'a Value> {
    let usable = |f: &&Value| {
        f.get("mimeType")
            .and_then(|v| v.as_str())
            .is_some_and(|m| m.contains("video/mp4"))
            && f.get("contentLength")
                .and_then(|v| v.as_str())
                .is_some_and(|v| v.parse::<u64>().is_ok_and(|n| n > 0))
            && f.get("height").and_then(|v| v.as_u64()).is_some_and(|h| h > 0)
    };
    let mut candidates: Vec<&Value> = formats.iter().filter(|f| usable(f)).collect();
    let preferred: Vec<&Value> = candidates
        .iter()
        .copied()
        .filter(|f| !matches!(f.get("itag").and_then(|v| v.as_u64()), Some(133 | 160)))
        .collect();
    if !preferred.is_empty() {
        candidates = preferred;
    }
    let height = |f: &Value| f.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let clen = |f: &Value| {
        f.get("contentLength")
            .and_then(|v| v.as_str())
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(u64::MAX)
    };
    // Tier 0: 360p-class within the cap at a modest size — streaming
    // starts playback after the first chunks regardless, so spend bytes
    // on sharpness when the file stays small.
    let tier0 = candidates
        .iter()
        .copied()
        .filter(|f| {
            (360..=max_height).contains(&height(f)) && clen(f) <= 12_000_000
        })
        .min_by_key(|f| (clen(f), std::cmp::Reverse(height(f))));
    if let Some(fmt) = tier0 {
        return Some(fmt);
    }
    // Tier 1: at least 240p and within the cap — smallest download wins,
    // sharpest breaks ties between same-size encodes.
    let tier1 = candidates
        .iter()
        .copied()
        .filter(|f| (240..=max_height).contains(&height(f)))
        .min_by_key(|f| (clen(f), std::cmp::Reverse(height(f))));
    if let Some(fmt) = tier1 {
        return Some(fmt);
    }
    // Tier 2: anything within the cap — closest to 240p, then smallest.
    let tier2 = candidates
        .iter()
        .copied()
        .filter(|f| height(f) <= max_height)
        .min_by_key(|f| (height(f).abs_diff(240), clen(f)));
    if let Some(fmt) = tier2 {
        return Some(fmt);
    }
    // Tier 3: only over-cap formats exist — take the smallest of those.
    candidates
        .into_iter()
        .min_by_key(|f| (height(f), clen(f)))
}

async fn fetch_api_session(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
    visitor_data: &str,
    player_token: &str,
    spec: &ClientSpec,
    signature_timestamp: Option<u64>,
    // `Some(max_height)` picks a low-resolution adaptive MP4 video format
    // instead of the Opus audio format (see `extract_video_mp4`).
    video_max_height: Option<u32>,
) -> SabrResult<SabrSession> {
    let origin = spec.origin;
    let mut client_ctx = serde_json::json!({
        "clientName": spec.name,
        "clientVersion": spec.version,
        "hl": "en",
        "gl": "US",
        "visitorData": visitor_data,
        "userAgent": spec.user_agent,
    });
    if spec.name == "WEB_REMIX" {
        client_ctx["originalUrl"] = serde_json::Value::String(origin.to_string());
    }
    if spec.name == "ANDROID_VR" {
        client_ctx["deviceMake"] = serde_json::Value::String("Oculus".to_string());
        client_ctx["deviceModel"] = serde_json::Value::String("Quest 3".to_string());
        client_ctx["osName"] = serde_json::Value::String("Android".to_string());
        client_ctx["osVersion"] = serde_json::Value::String("12L".to_string());
        client_ctx["androidSdkVersion"] = serde_json::Value::from(32);
    }
    let mut body = serde_json::json!({
        "context": {
            "client": client_ctx,
            "user": { "lockedSafetyMode": false },
        },
        "serviceIntegrityDimensions": { "poToken": player_token },
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    if spec.name == "WEB_REMIX" {
        let mut content_ctx = serde_json::json!({
            "referer": format!("https://music.youtube.com/watch?v={video_id}")
        });
        if let Some(sts) = signature_timestamp {
            content_ctx["signatureTimestamp"] = serde_json::Value::from(sts);
        }
        body["playbackContext"] = serde_json::json!({
            "contentPlaybackContext": content_ctx
        });
    }
    let endpoint = format!(
        "{}/youtubei/v1/player?key={}&prettyPrint=false",
        spec.host, spec.api_key
    );
    let mut req = client
        .post(&endpoint)
        .header("User-Agent", spec.user_agent)
        .header("Content-Type", "application/json")
        .header("Origin", origin)
        .header("Referer", format!("{origin}/"))
        .header("x-youtube-client-name", spec.header_name)
        .header("x-youtube-client-version", spec.version)
        .header("X-Goog-Visitor-Id", visitor_data);
    if spec.name == "WEB_REMIX" {
        req = req
            .header("X-Goog-AuthUser", "0")
            .header(
                "sec-ch-ua",
                "\"Chromium\";v=\"136\", \"Google Chrome\";v=\"136\", \"Not:A-Brand\";v=\"24\"",
            )
            .header("sec-ch-ua-mobile", "?0")
            .header("sec-ch-ua-platform", "\"Windows\"")
            .header("sec-ch-ua-full-version", "\"136.0.0.0\"");
    }
    if let Some(c) = cookie {
        req = req.header("Cookie", c);
        if let Some(sapisid) =
            cookie_value(c, "SAPISID").or_else(|| cookie_value(c, "__Secure-3PAPISID"))
        {
            req = req.header(
                "Authorization",
                format!("SAPISIDHASH {}", sapisid_hash(&sapisid, origin)),
            );
        }
    }
    #[cfg(debug_assertions)]
    let req_started = std::time::Instant::now();
    let res = req.json(&body).send().await?;
    let status = res.status();
    let len = res.content_length();
    let raw = res.bytes().await?;
    #[cfg(debug_assertions)]
    let body_len = raw.len();
    let json: Value = serde_json::from_slice(&raw)?;
    #[cfg(debug_assertions)]
    eprintln!(
        "[yt-sabr] player response {} B (wire {:?}) in {:?}",
        body_len,
        len,
        req_started.elapsed()
    );
    if !status.is_success() {
        return Err(SabrError::Status(status.as_u16()));
    }
    if json.pointer("/playabilityStatus/status").and_then(|v| v.as_str()) != Some("OK") {
        return Err(SabrError::Solver(format!(
            "player playability: {}",
            json.pointer("/playabilityStatus/reason")
                .and_then(|v| v.as_str())
                .unwrap_or("not OK")
        )));
    }
    let duration_secs = json
        .pointer("/videoDetails/lengthSeconds")
        .and_then(|v| v.as_str())
        .and_then(|t| t.parse().ok())
        .unwrap_or(0);
    let title = json
        .pointer("/videoDetails/title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let artist = json
        .pointer("/videoDetails/author")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let formats = json
        .pointer("/streamingData/adaptiveFormats")
        .and_then(|v| v.as_array())
        .ok_or(SabrError::NoFormat)?;
    let fmt = match video_max_height {
        None => [251u64, 250, 249].iter().find_map(|itag| {
            formats.iter().find(|f| {
                f.get("itag").and_then(|v| v.as_u64()) == Some(*itag)
                    && f.get("mimeType")
                        .and_then(|v| v.as_str())
                        .is_some_and(|m| m.contains("audio/webm"))
            })
        }),
        Some(max_height) => pick_video_format(formats, max_height),
    };
    let fmt = fmt.ok_or(SabrError::NoFormat)?;
    let itag = fmt.get("itag").and_then(|v| v.as_u64()).unwrap_or(0);
    let width = fmt.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let height = fmt.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let clen: u64 = fmt
        .get("contentLength")
        .and_then(|v| v.as_str())
        .and_then(|t| t.parse().ok())
        .ok_or(SabrError::NoFormat)?;
    let (s, cipher_url) = if let Some(cipher) =
        fmt.get("signatureCipher").and_then(|v| v.as_str())
    {
        let parsed = reqwest::Url::parse(&format!("https://x/?{cipher}"))
            .map_err(|e| SabrError::Solver(e.to_string()))?;
        let mut s: Option<String> = None;
        let mut url: Option<String> = None;
        for (k, v) in parsed.query_pairs() {
            match &*k {
                "s" => s = Some(v.into_owned()),
                "url" => url = Some(v.into_owned()),
                _ => {}
            }
        }
        (s, url.ok_or(SabrError::NoFormat)?)
    } else if let Some(plain) = fmt.get("url").and_then(|v| v.as_str()) {
        (None, plain.to_string())
    } else {
        return Err(SabrError::NoFormat);
    };
    let n_raw = reqwest::Url::parse(&cipher_url)
        .ok()
        .and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| &**k == "n")
                .map(|(_, v)| v.into_owned())
        })
        .unwrap_or_default();
    Ok(SabrSession {
        cipher_url,
        s,
        n_raw,
        clen,
        duration_secs,
        title,
        artist,
        itag,
        width,
        height,
    })
}

fn find_node() -> Option<std::path::PathBuf> {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in ["node.exe", "node"] {
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

struct SolvedCandidate {
    sig: Option<String>,
    n: Option<String>,
}

struct SolverProc {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    lines_rx: std::sync::mpsc::Receiver<String>,
    player_hash: String,
}

static SOLVER_PROC: std::sync::Mutex<Option<SolverProc>> = std::sync::Mutex::new(None);

fn fnv1a_hex(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}:{}", data.len())
}

fn spawn_solver_proc(player_hash: String) -> SabrResult<SolverProc> {
    use std::io::BufRead;
    let node = find_node().ok_or(SabrError::NodeMissing)?;
    let script = format!(
        "{SOLVER_LIB}\nObject.assign(globalThis, lib.lib || lib);\n{SOLVER_PERSISTENT}"
    );
    // The solver script itself reads protocol lines from stdin, so
    // it must be launched from a file (not via `node -`).
    let script_path = std::env::temp_dir().join(format!(
        "vey-solver-{}.js",
        std::process::id()
    ));
    std::fs::write(&script_path, &script)?;
    let mut child = std::process::Command::new(&node)
        .arg(&script_path)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let stdin = child.stdin.take().ok_or(SabrError::NodeMissing)?;
    let mut stdout_reader = std::io::BufReader::new(
        child
            .stdout
            .take()
            .ok_or_else(|| SabrError::Solver("solver stdout missing".into()))?,
    );
    let (lines_tx, lines_rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match stdout_reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if lines_tx.send(line.clone()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    Ok(SolverProc {
        child,
        stdin,
        lines_rx,
        player_hash,
    })
}

fn solve_transforms_sync(
    base_js: &str,
    sig_input: Option<&str>,
    n_input: &str,
) -> SabrResult<Vec<SolvedCandidate>> {
    solve_transforms_sync_inner(base_js, sig_input, n_input, true)
}

fn solve_transforms_sync_inner(
    base_js: &str,
    sig_input: Option<&str>,
    n_input: &str,
    allow_retry: bool,
) -> SabrResult<Vec<SolvedCandidate>> {
    use std::io::Write;
    let hash = fnv1a_hex(base_js.as_bytes());
    let mut guard = SOLVER_PROC
        .lock()
        .map_err(|e| SabrError::Solver(e.to_string()))?;
    let needs_spawn = match guard.as_ref() {
        Some(p) => p.player_hash != hash,
        None => true,
    };
    if needs_spawn {
        if let Some(mut old) = guard.take() {
            let _ = old.child.kill();
            let _ = old.child.wait();
        }
        // First request carries the player; the process loads it once
        // and keeps the evaluated context for later solves.
        let mut proc = spawn_solver_proc(hash.clone())?;
        let first = serde_json::json!({
            "player": base_js,
            "sig": sig_input,
            "n": if n_input.is_empty() { None } else { Some(n_input) },
        });
        let line = first.to_string();
        proc.stdin.write_all(line.as_bytes())?;
        proc.stdin.write_all(b"\n")?;
        proc.stdin.flush()?;
        let resp = match proc
            .lines_rx
            .recv_timeout(std::time::Duration::from_secs(180))
        {
            Ok(l) => l,
            Err(_) => {
                let _ = proc.child.kill();
                return Err(SabrError::Solver("solver timed out".into()));
            }
        };
        *guard = Some(proc);
        return parse_solver_response(&resp);
    }
    let write_failed = {
        let proc = guard.as_mut().expect("spawned above");
        let req = serde_json::json!({
            "sig": sig_input,
            "n": if n_input.is_empty() { None } else { Some(n_input) },
        });
        proc.stdin
            .write_all(req.to_string().as_bytes())
            .and_then(|()| proc.stdin.write_all(b"\n"))
            .and_then(|()| proc.stdin.flush())
            .is_err()
    };
    if write_failed {
        #[cfg(debug_assertions)]
        eprintln!("[yt-sabr] solver pipe dead on write; respawning");
        // The persistent process died since it was spawned: drop it and
        // respawn once (the retry carries the player and reloads).
        if let Some(mut dead) = guard.take() {
            let _ = dead.child.kill();
            let _ = dead.child.wait();
        }
        drop(guard);
        if allow_retry {
            return solve_transforms_sync_inner(base_js, sig_input, n_input, false);
        }
        return Err(SabrError::Solver("solver process exited".into()));
    }
    let proc = guard.as_mut().expect("spawned above");
    match proc
        .lines_rx
        .recv_timeout(std::time::Duration::from_secs(180))
    {
        Ok(resp) => parse_solver_response(&resp),
        Err(_) => {
            #[cfg(debug_assertions)]
            eprintln!("[yt-sabr] solver response lost; respawning");
            // Process died or wedged; drop it so the next call respawns
            // (or respawn right away on the single allowed retry).
            if let Some(mut dead) = guard.take() {
                let _ = dead.child.kill();
                let _ = dead.child.wait();
            }
            drop(guard);
            if allow_retry {
                return solve_transforms_sync_inner(base_js, sig_input, n_input, false);
            }
            Err(SabrError::Solver("solver process exited or timed out".into()))
        }
    }
}

/// Load the player into the persistent solver process without solving
/// anything yet, so the expensive base.js evaluation overlaps the PO
/// token mint instead of serializing after it. Failures are soft: the
/// first real solve will respawn and report them properly.
fn warm_solver_sync(base_js: &str) -> SabrResult<()> {
    use std::io::Write;
    let hash = fnv1a_hex(base_js.as_bytes());
    let mut guard = SOLVER_PROC
        .lock()
        .map_err(|e| SabrError::Solver(e.to_string()))?;
    let alive = match guard.as_mut() {
        Some(p) if p.player_hash == hash => {
            p.child.try_wait().map(|s| s.is_none()).unwrap_or(false)
        }
        _ => false,
    };
    if alive {
        return Ok(());
    }
    #[cfg(debug_assertions)]
    if guard.is_some() {
        eprintln!("[yt-sabr] solver warmup: stored process dead or stale; respawning");
    }
    if let Some(mut old) = guard.take() {
        let _ = old.child.kill();
        let _ = old.child.wait();
    }
    let mut proc = spawn_solver_proc(hash)?;
    let req = serde_json::json!({ "player": base_js });
    proc.stdin.write_all(req.to_string().as_bytes())?;
    proc.stdin.write_all(b"\n")?;
    proc.stdin.flush()?;
    match proc
        .lines_rx
        .recv_timeout(std::time::Duration::from_secs(180))
    {
        Ok(resp) => {
            let parsed: Value = serde_json::from_str(resp.trim())
                .map_err(|e| SabrError::Solver(e.to_string()))?;
            if let Some(err) = parsed.get("error").and_then(|v| v.as_str()) {
                let _ = proc.child.kill();
                return Err(SabrError::Solver(err.to_string()));
            }
            *guard = Some(proc);
            Ok(())
        }
        Err(_) => {
            let _ = proc.child.kill();
            Err(SabrError::Solver("solver warmup timed out".into()))
        }
    }
}

fn parse_solver_response(line: &str) -> SabrResult<Vec<SolvedCandidate>> {
    let parsed: Value =
        serde_json::from_str(line.trim()).map_err(|e| SabrError::Solver(e.to_string()))?;
    if let Some(err) = parsed.get("error").and_then(|v| v.as_str()) {
        return Err(SabrError::Solver(err.to_string()));
    }
    let mut candidates = Vec::new();
    if let Some(results) = parsed.get("results").and_then(|v| v.as_array()) {
        for r in results {
            let cand = SolvedCandidate {
                sig: r.get("sig").and_then(|v| v.as_str()).map(str::to_string),
                n: r.get("n").and_then(|v| v.as_str()).map(str::to_string),
            };
            if cand.sig.is_some() || cand.n.is_some() {
                candidates.push(cand);
            }
        }
    }
    Ok(candidates)
}

const SOLVER_PERSISTENT: &str = r###"(() => {
  const meriyah = globalThis.meriyah;
  const astring = globalThis.astring;
  const vm = require('vm');
  const readline = require('readline');
  // Player code can throw asynchronously (generator-driven enhancers
  // rejecting after the synchronous solve returned); never let that
  // kill the persistent process between requests.
  process.on('uncaughtException', function (e) { console.error('solver-uncaught', String(e).slice(0, 200)); });
  process.on('unhandledRejection', function (e) { console.error('solver-unhandled', String(e).slice(0, 200)); });
  function containsAlrSet(fnNode) {
    let found = false;
    const walk = (node) => {
      if (!node || typeof node !== 'object' || found) return;
      if (node.type === 'CallExpression' && node.callee && node.callee.type === 'MemberExpression' &&
          node.callee.property && node.callee.property.name === 'set' &&
          node.arguments && node.arguments[0] && node.arguments[0].type === 'Literal' && node.arguments[0].value === 'alr') {
        found = true;
        return;
      }
      for (const k of Object.keys(node)) {
        if (k === 'loc' || k === 'start' || k === 'end') continue;
        const v = node[k];
        if (Array.isArray(v)) v.forEach(walk);
        else if (v && typeof v === 'object') walk(v);
      }
    };
    walk(fnNode);
    return found;
  }
  function definedNames(stmt) {
    const out = [];
    if (stmt.type === 'FunctionDeclaration' && stmt.id) out.push(stmt.id.name);
    else if (stmt.type === 'VariableDeclaration') {
      for (const d of stmt.declarations) if (d.id && d.id.type === 'Identifier') out.push(d.id.name);
    } else if (stmt.type === 'ExpressionStatement' && stmt.expression.type === 'AssignmentExpression' &&
               stmt.expression.left.type === 'Identifier') {
      out.push(stmt.expression.left.name);
    }
    return out;
  }
  function stmtFunctionNode(stmt) {
    if (stmt.type === 'FunctionDeclaration') return stmt;
    if (stmt.type === 'VariableDeclaration') return stmt.declarations[0] && stmt.declarations[0].init;
    if (stmt.type === 'ExpressionStatement') return stmt.expression.right;
    return null;
  }
  function referencedNames(node) {
    const names = new Set();
    const walk = (n) => {
      if (!n || typeof n !== 'object') return;
      if (n.type === 'Identifier') { names.add(n.name); return; }
      if (n.type === 'MemberExpression') {
        walk(n.object);
        if (n.computed) walk(n.property);
        return;
      }
      if (n.type === 'Property') {
        if (n.computed) walk(n.key);
        walk(n.value);
        return;
      }
      if (n.type === 'FunctionDeclaration' || n.type === 'FunctionExpression' || n.type === 'ArrowFunctionExpression') {
        walk(n.body);
        return;
      }
      for (const k of Object.keys(n)) {
        if (k === 'loc' || k === 'start' || k === 'end') continue;
        const v = n[k];
        if (Array.isArray(v)) v.forEach(walk);
        else if (v && typeof v === 'object') walk(v);
      }
    };
    walk(node);
    return names;
  }
  function loadPlayer(playerCode) {
    const program = meriyah.parse(playerCode);
    let blockBody;
    let gName = 'g';
    if (program.body.length === 1) {
      const callee = program.body[0].expression.callee;
      blockBody = callee.object.body.body;
      if (callee.object.params && callee.object.params[0]) gName = callee.object.params[0].name;
    } else if (program.body.length === 2) {
      const callee = program.body[1].expression.callee;
      blockBody = callee.body.body.slice(1);
      if (callee.params && callee.params[0]) gName = callee.params[0].name;
    } else {
      throw new Error('unexpected player structure');
    }
    const stmts = blockBody.filter((node) => {
      if (node.type === 'ExpressionStatement') {
        if (node.expression.type === 'AssignmentExpression') return true;
        return node.expression.type === 'Literal';
      }
      return true;
    });
    const enhancers = [];
    for (const s of stmts) {
      const fn = stmtFunctionNode(s);
      if (fn && fn.type === 'FunctionExpression' && containsAlrSet(fn)) {
        for (const n of definedNames(s)) enhancers.push(n);
      }
    }
    const ctx = {
      console: console,
      URL: URL,
      URLSearchParams: URLSearchParams,
      setTimeout: setTimeout, clearTimeout: clearTimeout,
      setInterval: setInterval, clearInterval: clearInterval,
      location: new URL('https://www.youtube.com/watch?v=yt-dlp-wins'),
      document: Object.create(null),
      navigator: Object.create(null),
      XMLHttpRequest: { prototype: {} },
    };
    ctx.globalThis = ctx;
    ctx.window = ctx;
    ctx.self = ctx;
    ctx[gName] = ctx;
    vm.createContext(ctx);
    const codes = stmts.map(function (s) { try { return astring.generate(s); } catch (e) { return null; } });
    const failedIdx = [];
    // Batching statements cuts ~14.5k vm.runInContext calls (~2.6s) down to
    // a couple hundred (~0.2s). A chunk that throws falls back to
    // per-statement execution so one bad statement cannot skip the rest.
    const CHUNK_STMTS = 128;
    for (let base = 0; base < stmts.length; base += CHUNK_STMTS) {
      const end = Math.min(stmts.length, base + CHUNK_STMTS);
      const chunk = [];
      for (let i = base; i < end; i++) if (codes[i]) chunk.push(codes[i]);
      if (!chunk.length) continue;
      try {
        vm.runInContext(chunk.join('\n'), ctx, { timeout: 5000 });
      } catch (e) {
        for (let i = base; i < end; i++) {
          if (!codes[i]) continue;
          try { vm.runInContext(codes[i], ctx, { timeout: 5000 }); } catch (e2) { failedIdx.push(i); }
        }
      }
    }
    for (const i of failedIdx) {
      try { vm.runInContext(codes[i], ctx, { timeout: 5000 }); } catch (e) {}
    }
    return { ctx: ctx, enhancers: enhancers };
  }
  let loaded = null;
  let idleTimer = null;
  const armIdle = function () {
    if (idleTimer) clearTimeout(idleTimer);
    idleTimer = setTimeout(function () { process.exit(0); }, 600000);
    if (idleTimer.unref) idleTimer.unref();
  };
  armIdle();
  const rl = readline.createInterface({ input: process.stdin });
  rl.on('line', (line) => {
    armIdle();
    try {
      const req = JSON.parse(line);
      if (req.player) loaded = loadPlayer(req.player);
      if (!loaded) throw new Error('player not loaded');
      const results = [];
      for (const name of loaded.enhancers) {
        const r = { name: name };
        try {
          const solve = vm.runInContext('(function (sig, n) {' +
            'const url = (' + name + ')("https://youtube.com/watch?v=yt-dlp-wins", "s", sig ? encodeURIComponent(sig) : undefined);' +
            'url.set("n", n);' +
            'const proto = Object.getPrototypeOf(url);' +
            'const keys = Object.keys(proto).concat(Object.getOwnPropertyNames(proto));' +
            'for (const key of keys) { if (!["constructor", "set", "get", "clone"].includes(key)) { url[key](); break; } }' +
            'const s = url.get("s");' +
            'return { sig: s ? decodeURIComponent(s) : null, n: url.get("n") ?? null };' +
            '})', loaded.ctx);
          if (req.sig) { try { r.sig = solve(req.sig, undefined).sig; } catch (e) { r.error = String(e).slice(0, 200); } }
          if (req.n) { try { r.n = solve(undefined, req.n).n; } catch (e) { r.error = String(e).slice(0, 200); } }
        } catch (e) {
          r.error = String(e).slice(0, 200);
        }
        results.push(r);
      }
      process.stdout.write(JSON.stringify({ results: results }) + '\n');
    } catch (e) {
      process.stdout.write(JSON.stringify({ error: String(e && e.stack || e).slice(0, 400) }) + '\n');
    }
  });
  rl.on('close', () => process.exit(0));
})();
"###;


fn random_cpn() -> String {
    static SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut x = SEED.load(std::sync::atomic::Ordering::Relaxed)
        ^ std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x853c49e6748fea9b)
        ^ u64::from(std::process::id()) << 32;
    let charset = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
    let mut out = String::with_capacity(16);
    for _ in 0..16 {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        let v = x.wrapping_mul(0x2545F4914F6CDD1D);
        out.push(charset[(v >> 59) as usize % 64] as char);
    }
    out
}

fn build_format_url(
    session: &SabrSession,
    solved: Option<&SolvedCandidate>,
    pot: Option<&str>,
    range_start: u64,
    range_end: u64,
    rn: u64,
) -> SabrResult<String> {
    let mut url =
        reqwest::Url::parse(&session.cipher_url).map_err(|e| SabrError::Solver(e.to_string()))?;
    let solved_sig = solved.and_then(|c| c.sig.as_deref()).filter(|s| !s.is_empty());
    let solved_n = solved.and_then(|c| c.n.as_deref()).filter(|s| !s.is_empty());
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    {
        let mut qp = url.query_pairs_mut();
        qp.clear();
        for (k, v) in &pairs {
            if k == "pot" || (k == "sig" && solved_sig.is_some()) {
                continue;
            }
            if k == "n" && solved_n.is_some() {
                continue;
            }
            qp.append_pair(k, v);
        }
        if let Some(sig) = solved_sig {
            qp.append_pair("sig", sig);
        }
        if let Some(n) = solved_n {
            qp.append_pair("n", n);
        }
        if let Some(pot) = pot.filter(|s| !s.is_empty()) {
            qp.append_pair("pot", pot);
        }
        qp.append_pair("alr", "yes");
        qp.append_pair("cpn", &random_cpn());
        qp.append_pair("range", &format!("{range_start}-{range_end}"));
        qp.append_pair("rn", &rn.to_string());
        qp.append_pair("rbuf", "0");
        qp.append_pair("ump", "1");
        qp.append_pair("srfvp", "1");
    }
    Ok(url.to_string())
}

/// Extract one track's audio as a complete WebM file through the native
/// SABR client. `cookie` is the optional signed-in session cookie header
/// (from the caller's browser-session import); when absent the watch
/// page fetch is anonymous and the server will stub the stream.
pub async fn extract_audio_webm(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
) -> SabrResult<ExtractedWebm> {
    extract_inner(client, video_id, cookie, &mut |_| {}, None).await
}

/// Like [`extract_audio_webm`], but invokes `on_prefix` with the
/// contiguous assembled prefix whenever it grows past the chunk boundary
/// (first call at >= 64 KiB), enabling progressive playback while the
/// rest of the file downloads.
pub async fn extract_audio_webm_progress<F: FnMut(&[u8]) + Send>(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
    on_prefix: F,
) -> SabrResult<ExtractedWebm> {
    let mut cb = on_prefix;
    extract_inner(client, video_id, cookie, &mut cb, None).await
}

/// Extract a muted-preview video for `video_id` as a complete MP4 file
/// through the same SABR engine audio uses. Ciphered WEB_REMIX format
/// URLs reject plain GETs (403), so the only working route is the SABR
/// range walk; [`pick_video_format`] keeps it at `max_height` or below
/// (the clip surface renders ~480x270), bounding the download.
/// `cookie` is the optional signed-in session header, as for audio.
pub async fn extract_video_mp4(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
    max_height: u32,
) -> SabrResult<ExtractedVideo> {
    let w = extract_inner(client, video_id, cookie, &mut |_| {}, Some(max_height)).await?;
    Ok(ExtractedVideo {
        mp4: w.webm,
        width: w.width,
        height: w.height,
        itag: w.itag,
    })
}

/// Like [`extract_video_mp4`], but invokes `on_prefix` with the contiguous
/// assembled prefix as ranges land (first call at >= 64 KiB, then whenever
/// it grows by at least that much). YouTube MP4s are faststart (`moov`
/// first), so a caller streaming the prefix to a file can start decoding
/// long before the whole clip has downloaded.
pub async fn extract_video_mp4_progress<F: FnMut(&[u8]) + Send>(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
    max_height: u32,
    on_prefix: F,
) -> SabrResult<ExtractedVideo> {
    let mut cb = on_prefix;
    let w = extract_inner(client, video_id, cookie, &mut cb, Some(max_height)).await?;
    Ok(ExtractedVideo {
        mp4: w.webm,
        width: w.width,
        height: w.height,
        itag: w.itag,
    })
}

/// Warm every expensive one-time cost while the user is still opening
/// the app: fetch/cache the player scripts, spawn Chromium, initialize
/// the PO minter, and load base.js into the persistent solver. After
/// this, a first click only pays the per-track session + first range.
/// Best-effort: any failure is swallowed (the normal path retries).
pub async fn prewarm_engine() {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
    {
        Ok(c) => c,
        Err(_) => return,
    };
    prewarm_engine_with_client(&client).await;
}

/// Same as [`prewarm_engine`], but reuses the caller's HTTP client so the
/// warmed connections (including the API host used by the fast path) stay
/// in the pool for the first real extraction.
pub async fn prewarm_engine_with_client(client: &reqwest::Client) {
    let _gate = PREWARM_GATE.lock().await;
    let _ = prewarm_inner(client).await;
}

/// Held for the duration of prewarm so an early first click waits for the
/// one-time bootstrap and then reuses it instead of launching a duplicate
/// watch-page/mint flow.
static PREWARM_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Whether the fast path (reused PO minter + cached player script) is
/// already live, so a play request can expect a ~0.4s resolve instead of a
/// cold bootstrap.
pub fn fast_path_ready() -> bool {
    MINT_REUSE
        .lock()
        .ok()
        .and_then(|state| {
            state
                .as_ref()
                .filter(|s| !s.base_url.is_empty() && std::time::Instant::now() < s.expires_at)
                .map(|_| ())
        })
        .is_some()
}

async fn prewarm_inner(client: &reqwest::Client) -> SabrResult<()> {
    #[cfg(debug_assertions)]
    let started = std::time::Instant::now();
    // Warm the API host connection while the rest of prewarm runs so the
    // first track's player request skips DNS/TCP/TLS setup.
    let warm_client = client.clone();
    let api_conn_warm = tokio::spawn(async move {
        if let Ok(resp) = warm_client
            .get("https://music.youtube.com/robots.txt")
            .header("User-Agent", USER_AGENT)
            .send()
            .await
        {
            let _ = resp.bytes().await;
        }
    });
    // Chromium's cold start (~0.5s) is the single longest bootstrap step;
    // start it now so it overlaps the page fetch and script cache reads.
    let browser_client = client.clone();
    let browser_warm = tokio::spawn(async move {
        let _ = ensure_cdp_browser(&browser_client).await;
    });
    // A dummy track bootstraps visitor/scripts/minter/solver; the
    // streaming token minted for it is simply discarded.
    let video_id = "dQw4w9WgXcQ";
    let html = fetch_bootstrap_html(client, video_id, None).await?;
    let att = extract_attestation_context(&html)
        .ok_or_else(|| SabrError::Attestation("no attestation context on page".into()))?;
    let visitor = extract_visitor_data(&html);
    let (interp_url, challenge_value) = parse_challenge(&att.challenge)?;
    let (interp_res, base_res) = tokio::join!(
        fetch_interp_js(client, &interp_url),
        fetch_base_js_from_html(client, &html)
    );
    let interp_js = interp_res?;
    let base_js = base_res?;
    let challenge_data = build_challenge_data(&challenge_value, &interp_js, &interp_url)?;
    let mint_fut = mint_po_tokens_cdp(client, &challenge_data, &att.event_id, &visitor, video_id);
    let warm_fut = {
        let base_js_c = base_js.clone();
        tokio::task::spawn_blocking(move || warm_solver_sync(&base_js_c))
    };
    let (mint_res, _warm_res) = tokio::join!(mint_fut, warm_fut);
    let _ = api_conn_warm.await;
    let _ = browser_warm.await;
    mint_res?;
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] engine prewarmed in {:?}", started.elapsed());
    Ok(())
}

/// One fast-path attempt reusing the initialized PO minter and the
/// cached player script. Returns Err on any mismatch (stale visitor,
/// expired minter, server rejection) so the caller runs the full
/// protocol; the prefix callback may already have fired for a partial
/// attempt, which is harmless (same track bytes).
async fn try_fast_extract<F: FnMut(&[u8]) + Send>(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
    on_prefix: &mut F,
    video_max_height: Option<u32>,
) -> SabrResult<ExtractedWebm> {
    let (visitor, base_url) = {
        let state = MINT_REUSE
            .lock()
            .map_err(|e| SabrError::Attestation(e.to_string()))?;
        let s = state
            .as_ref()
            .filter(|s| !s.base_url.is_empty() && std::time::Instant::now() < s.expires_at)
            .ok_or_else(|| SabrError::Attestation("no reusable minter state".into()))?;
        (s.visitor.clone(), s.base_url.clone())
    };
    #[cfg(debug_assertions)]
    let mint_started = std::time::Instant::now();
    let base_js = cached_script(&BASE_JS_CACHE, &base_url).ok_or(SabrError::NoBaseJs)?;
    let (player_token, streaming_token) = mint_tokens_reuse_only(&visitor, video_id).await?;
    #[cfg(debug_assertions)]
    eprintln!(
        "[yt-sabr] fast path: tokens minted via reused minter in {:?}",
        mint_started.elapsed()
    );
    let mut last_err: Option<SabrError> = None;
    for spec in [&SPEC_WEB_REMIX, &SPEC_ANDROID_VR] {
        match try_extract_with_client(
            client,
            video_id,
            cookie,
            &visitor,
            &player_token,
            &streaming_token,
            &base_js,
            spec,
            &mut *on_prefix,
            video_max_height,
        )
        .await
        {
            Ok(w) => return Ok(w),
            Err(e) => {
                #[cfg(debug_assertions)]
                eprintln!("[yt-sabr] fast client {} failed: {e}", spec.name);
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or(SabrError::Stub))
}

async fn extract_inner<F: FnMut(&[u8]) + Send>(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
    on_prefix: &mut F,
    video_max_height: Option<u32>,
) -> SabrResult<ExtractedWebm> {
    if video_id.len() != 11
        || !video_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(SabrError::InvalidId);
    }
    #[cfg(debug_assertions)]
    let started = std::time::Instant::now();
    // Fast path: a live minter + cached player from an earlier track in
    // this process can mint this track's tokens directly, skipping the
    // watch-page fetch and BotGuard snapshot exchange entirely. Any
    // failure falls through to the full protocol below.
    if let Ok(w) = try_fast_extract(client, video_id, cookie, on_prefix, video_max_height).await {
        #[cfg(debug_assertions)]
        eprintln!("[yt-sabr] fast path done in {:?}", started.elapsed());
        return Ok(w);
    }
    // If the startup prewarm is still running, wait for it and then use
    // its minter/scripts instead of duplicating the watch-page fetch and
    // BotGuard setup on an early first click.
    let prewarm_running = match PREWARM_GATE.try_lock() {
        Ok(guard) => {
            drop(guard);
            false
        }
        Err(_) => true,
    };
    if prewarm_running {
        let gate = PREWARM_GATE.lock().await;
        drop(gate);
        if let Ok(w) = try_fast_extract(client, video_id, cookie, on_prefix, video_max_height).await {
            #[cfg(debug_assertions)]
            eprintln!(
                "[yt-sabr] fast path after prewarm wait done in {:?}",
                started.elapsed()
            );
            return Ok(w);
        }
    }
    let browser_client = client.clone();
    let _browser_warm = tokio::spawn(async move {
        let _ = ensure_cdp_browser(&browser_client).await;
    });
    let html = fetch_bootstrap_html(client, video_id, cookie).await?;
    let att = extract_attestation_context(&html)
        .ok_or_else(|| SabrError::Attestation("no attestation context on page".into()))?;
    let visitor = extract_visitor_data(&html);
    let (interp_url, challenge_value) = parse_challenge(&att.challenge)?;
    // The BotGuard interpreter and the player base.js are independent
    // downloads (both usually cached after the first track) — fetch them
    // concurrently instead of serializing two large scripts.
    let (interp_res, base_res) = tokio::join!(
        fetch_interp_js(client, &interp_url),
        fetch_base_js_from_html(client, &html)
    );
    let interp_js = interp_res?;
    let base_js = base_res?;
    let challenge_data = build_challenge_data(&challenge_value, &interp_js, &interp_url)?;
    #[cfg(debug_assertions)]
    eprintln!(
        "[yt-sabr] page+scripts ready in {:?} (base.js {} B)",
        started.elapsed(),
        base_js.len()
    );
    // Minting PO tokens and loading base.js into the persistent solver
    // are independent — overlap them so the multi-second player
    // evaluation hides inside the BotGuard mint instead of adding to it.
    let mint_fut = async {
        match mint_po_tokens_cdp(
            client,
            &challenge_data,
            &att.event_id,
            &visitor,
            video_id,
        )
        .await
        {
            Ok((p, s, _life)) => Ok::<(String, String), SabrError>((p, s)),
            Err(cdp_err) => {
                let challenge_data = challenge_data.clone();
                let event_id = att.event_id.clone();
                let visitor_c = visitor.clone();
                let video_id_owned = video_id.to_string();
                match tokio::task::spawn_blocking(move || {
                    mint_po_tokens_sync(&challenge_data, &event_id, &visitor_c, &video_id_owned)
                })
                .await
                {
                    Ok(Ok((p, s, _life))) => Ok((p, s)),
                    _ => Err(cdp_err),
                }
            }
        }
    };
    let warm_fut = {
        let base_js_c = base_js.clone();
        tokio::task::spawn_blocking(move || warm_solver_sync(&base_js_c))
    };
    let mint_res = mint_fut.await;
    // Do not wait for the solver warmup here: the session fetch below
    // overlaps the remaining player load, and the first solve blocks
    // on the solver mutex until the load finishes either way.
    drop(warm_fut);
    let (player_token, streaming_token) = mint_res?;
    #[cfg(debug_assertions)]
    eprintln!("[yt-sabr] po tokens minted in {:?}", started.elapsed());
    let mut last_err: Option<SabrError> = None;
    for spec in [&SPEC_WEB_REMIX, &SPEC_ANDROID_VR] {
        match try_extract_with_client(
            client,
            video_id,
            cookie,
            &visitor,
            &player_token,
            &streaming_token,
            &base_js,
            spec,
            &mut *on_prefix,
            video_max_height,
        )
        .await
        {
            Ok(w) => return Ok(w),
            Err(e) => {
                #[cfg(debug_assertions)]
                eprintln!("[yt-sabr] client {} failed: {e}", spec.name);
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or(SabrError::Stub))
}

fn extract_signature_timestamp(base_js: &str) -> Option<u64> {
    for marker in ["signatureTimestamp", "\"sts\""] {
        let mut from = 0usize;
        while let Some(rel) = base_js[from..].find(marker) {
            let at = from + rel + marker.len();
            let rest = &base_js[at..];
            let colon = rest.find(':')?;
            let after = &rest[colon + 1..];
            let digits: String = after
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(v) = digits.parse::<u64>() {
                if v > 0 {
                    return Some(v);
                }
            }
            from = at + marker.len();
        }
    }
    None
}

async fn try_extract_with_client(
    client: &reqwest::Client,
    video_id: &str,
    cookie: Option<&str>,
    visitor: &str,
    player_token: &str,
    streaming_token: &str,
    base_js: &str,
    spec: &ClientSpec,
    on_prefix: &mut (dyn FnMut(&[u8]) + Send),
    video_max_height: Option<u32>,
) -> SabrResult<ExtractedWebm> {
    #[cfg(debug_assertions)]
    let started = std::time::Instant::now();
    let sts = extract_signature_timestamp(base_js);
    #[cfg(debug_assertions)]
    let session_started = std::time::Instant::now();
    let session = fetch_api_session(
        client,
        video_id,
        cookie,
        visitor,
        player_token,
        spec,
        sts,
        video_max_height,
    )
    .await?;
    // Audio sessions reassemble any Opus part; video sessions only the
    // exact format they requested.
    let part_filter: Option<u64> = video_max_height.map(|_| session.itag);
    // A video file has no prefix callback keeping it latency-critical, and
    // nothing shows until it is whole — pull it with a deeper pipeline.
    // Range size stays 256 KiB: live probing showed the server trickling
    // 1 MiB ranges at ~100 KiB/s while 256 KiB ranges complete promptly.
    let (range_size, pipeline_depth): (u64, usize) = if video_max_height.is_some() {
        (CHUNK, 12)
    } else {
        (CHUNK, 3)
    };
    #[cfg(debug_assertions)]
    let session_elapsed = session_started.elapsed();
    #[cfg(debug_assertions)]
    let solve_started = std::time::Instant::now();
    let candidates = {
        let base_js = base_js.to_string();
        let sig_in = session.s.clone();
        let n_in = session.n_raw.clone();
        tokio::task::spawn_blocking(move || {
            solve_transforms_sync(&base_js, sig_in.as_deref(), &n_in)
        })
        .await
        .map_err(|e| SabrError::Solver(e.to_string()))??
    };
    #[cfg(debug_assertions)]
    eprintln!(
        "[yt-sabr] session {:?}, solver {:?}",
        session_elapsed,
        solve_started.elapsed()
    );
    if session.s.is_some() && candidates.is_empty() {
        return Err(SabrError::Solver("decipher produced no candidates".into()));
    }
    #[cfg(debug_assertions)]
    eprintln!(
        "[yt-sabr] via {} session+solver ready in {:?} (clen {})",
        spec.name,
        started.elapsed(),
        session.clen
    );
    let solved = candidates.first();
    let mut groups: HashMap<u64, Assembly> = HashMap::new();
    let mut rn: u64 = 1;
    let mut next: u64 = 0;
    let mut last_sent: u64 = 0;
    // After the first prefix range, fetch ranges in parallel batches so the
    // rest of the file completes in ~1/3 the round trips. If the server
    // rejects pipelining (error/stub), fall back to sequential ranges.
    let mut pipeline = true;
    while next < session.clen {
        if pipeline && next > 0 {
            let mut urls = Vec::with_capacity(pipeline_depth);
            let mut cursor = next;
            for _ in 0..pipeline_depth {
                if cursor >= session.clen {
                    break;
                }
                let end = (cursor + range_size - 1).min(session.clen.saturating_sub(1));
                urls.push(build_format_url(
                    &session,
                    solved,
                    Some(&streaming_token),
                    cursor,
                    end,
                    rn,
                )?);
                rn += 1;
                cursor = end + 1;
            }
            let results = futures_util::future::join_all(
                urls.iter().map(|url| post_range(client, url, cookie)),
            )
            .await;
            let mut all_ok = true;
            let mut added_total = 0u64;
            for res in results {
                match res {
                    Ok(bytes) => {
                        added_total +=
                            merge_parts(parse_ump_body(&bytes), &mut groups, part_filter);
                    }
                    Err(_) => {
                        all_ok = false;
                    }
                }
            }
            let covered = best_covered(&groups);
            if all_ok && added_total > 0 && covered > next {
                if covered >= FIRST_PREFIX
                    && covered >= last_sent.saturating_add(FIRST_PREFIX)
                {
                    if let Some(best_id) = best_group_id(&groups) {
                        let prefix = groups[&best_id].buf[..covered as usize].to_vec();
                        #[cfg(debug_assertions)]
                        if last_sent == 0 {
                            eprintln!(
                                "[yt-sabr] first prefix {} B in {:?}",
                                prefix.len(),
                                started.elapsed()
                            );
                        }
                        on_prefix(&prefix);
                        last_sent = covered;
                    }
                }
                next = covered;
                continue;
            }
            #[cfg(debug_assertions)]
            eprintln!("[yt-sabr] range pipelining rejected; falling back to sequential");
            pipeline = false;
            continue;
        }
        let chunk = if next == 0 && video_max_height.is_none() {
            FIRST_CHUNK
        } else {
            range_size
        };
        let end = (next + chunk - 1).min(session.clen.saturating_sub(1));
        let url = build_format_url(&session, solved, Some(&streaming_token), next, end, rn)?;
        rn += 1;
        let bytes = post_range(client, &url, cookie).await?;
        let added = merge_parts(parse_ump_body(&bytes), &mut groups, part_filter);
        let covered = best_covered(&groups);
        if covered >= FIRST_PREFIX && covered >= last_sent.saturating_add(FIRST_PREFIX) {
            if let Some(best_id) = best_group_id(&groups) {
                let prefix = groups[&best_id].buf[..covered as usize].to_vec();
                #[cfg(debug_assertions)]
                if last_sent == 0 {
                    eprintln!(
                        "[yt-sabr] first prefix {} B in {:?}",
                        prefix.len(),
                        started.elapsed()
                    );
                }
                on_prefix(&prefix);
                last_sent = covered;
            }
        }
        if added == 0 || covered <= next {
            return Err(SabrError::Stub);
        }
        next = covered;
    }
    // Fill interior gaps with targeted ranges.
    for _ in 0..8 {
        let Some(best_id) = best_group_id(&groups) else {
            break;
        };
        let gaps = groups[&best_id].gaps();
        if gaps.is_empty() {
            break;
        }
        let (gap_start, gap_end) = gaps[0];
        let url = build_format_url(
            &session,
            solved,
            Some(&streaming_token),
            gap_start,
            gap_end - 1,
            rn,
        )?;
        rn += 1;
        let before = groups[&best_id].covered_end();
        let bytes = post_range(client, &url, cookie).await?;
        let _ = merge_parts(parse_ump_body(&bytes), &mut groups, part_filter);
        if best_covered(&groups) == before
            && groups[&best_id].gaps().first().is_some_and(|g| *g == (gap_start, gap_end))
        {
            break;
        }
    }
    let Some(best_id) = best_group_id(&groups) else {
        return Err(SabrError::Stub);
    };
    let assembly = groups
        .remove(&best_id)
        .unwrap_or_else(Assembly::new);
    if !assembly.gaps().is_empty() || assembly.covered_end() == 0 {
        return Err(SabrError::Incomplete(format!(
            "covered {} bytes, gaps {:?}",
            assembly.covered_end(),
            &assembly.gaps()[..assembly.gaps().len().min(4)]
        )));
    }
    Ok(ExtractedWebm {
        webm: assembly.buf,
        duration_secs: session.duration_secs,
        title: session.title,
        artist: session.artist,
        itag: session.itag,
        width: session.width,
        height: session.height,
    })
}

async fn post_range(
    client: &reqwest::Client,
    url: &str,
    cookie: Option<&str>,
) -> SabrResult<Vec<u8>> {
    let mut req = client
        .post(url)
        .header("User-Agent", USER_AGENT)
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/");
    if let Some(c) = cookie {
        req = req.header("Cookie", c);
    }
    let res = req.body(vec![0x78u8, 0x00]).send().await?;
    if !res.status().is_success() {
        return Err(SabrError::Status(res.status().as_u16()));
    }
    Ok(res.bytes().await?.to_vec())
}

// ---------------------------------------------------------------------------
// UMP framing + offset assembly (same wire format the web player speaks)
// ---------------------------------------------------------------------------

struct UmpPart {
    itag: u64,
    offset: u64,
    stream_id: u64,
    payload: Vec<u8>,
}

fn read_varint(buf: &[u8], mut i: usize) -> Option<(u64, usize)> {
    let mut v: u64 = 0;
    let mut shift = 0u32;
    while i < buf.len() {
        let b = buf[i];
        i += 1;
        v |= u64::from(b & 0x7f) << shift;
        shift += 7;
        if b & 0x80 == 0 {
            return Some((v, i));
        }
        if shift >= 64 {
            return None;
        }
    }
    None
}

fn parse_media_header(buf: &[u8], start: usize) -> Option<((u64, u64, u64, u64), usize)> {
    let mut itag: Option<u64> = None;
    let mut offset: Option<u64> = None;
    let mut len: Option<u64> = None;
    let mut stream_id: u64 = 0;
    let mut i = start;
    for _ in 0..64 {
        if i >= buf.len() {
            return None;
        }
        if buf[i] == 0x15 && len.is_some() {
            let (_, ni) = read_varint(buf, i + 1)?;
            return Some(((itag?, offset?, len?, stream_id), ni));
        }
        let (tag, ni) = read_varint(buf, i)?;
        i = ni;
        let field = tag >> 3;
        let wire = tag & 7;
        match wire {
            0 => {
                let (v, ni) = read_varint(buf, i)?;
                i = ni;
                match field {
                    3 => itag = Some(v),
                    4 => stream_id = v,
                    6 => offset = Some(v),
                    14 => len = Some(v),
                    _ => {}
                }
            }
            2 => {
                let (l, ni) = read_varint(buf, i)?;
                i = ni.checked_add(l as usize)?;
                if i > buf.len() {
                    return None;
                }
            }
            5 => i = i.checked_add(4)?,
            1 => i = i.checked_add(8)?,
            _ => return None,
        }
    }
    None
}

fn parse_ump_body(buf: &[u8]) -> Vec<UmpPart> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < buf.len() {
        match buf[i] {
            0x3a => {
                let Some((len, ni)) = read_varint(buf, i + 1) else {
                    break;
                };
                i = ni.saturating_add(len as usize);
            }
            0x14 => {
                let Some(((itag, offset, len, stream_id), after_trailer)) =
                    parse_media_header(buf, i + 2)
                else {
                    break;
                };
                let len = len as usize;
                // The trailer tail after the varint is `08 00` or a bare
                // `00`; the payload ends right before a `16 01 00` trailer
                // (or the body end). Some parts carry five payload bytes
                // beyond the declared length, so try both deltas.
                let mut resolved: Option<(usize, usize)> = None;
                for delta in [0usize, 5] {
                    for cand in [after_trailer + 2, after_trailer + 1, after_trailer] {
                        let end = cand.saturating_add(len + delta);
                        if end <= buf.len()
                            && (end == buf.len()
                                || buf[end..].starts_with(&[0x16, 0x01, 0x00]))
                        {
                            resolved = Some((cand, end));
                            break;
                        }
                    }
                    if resolved.is_some() {
                        break;
                    }
                }
                let Some((media_start, end)) = resolved else {
                    break;
                };
                out.push(UmpPart {
                    itag,
                    offset,
                    stream_id,
                    payload: buf[media_start..end].to_vec(),
                });
                i = end;
                if buf[i..].starts_with(&[0x16, 0x01, 0x00]) {
                    i += 3;
                }
            }
            _ => break,
        }
    }
    out
}

/// Stitches same-stream media parts back into the original file by offset.
struct Assembly {
    buf: Vec<u8>,
    covered: Vec<bool>,
}

impl Assembly {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            covered: Vec::new(),
        }
    }

    fn merge(&mut self, offset: u64, payload: &[u8]) {
        let start = offset as usize;
        let end = start.saturating_add(payload.len());
        if end > self.buf.len() {
            self.buf.resize(end, 0);
            self.covered.resize(end, false);
        }
        self.buf[start..end].copy_from_slice(payload);
        for slot in &mut self.covered[start..end] {
            *slot = true;
        }
    }

    fn covered_end(&self) -> u64 {
        let mut n = 0u64;
        while (n as usize) < self.covered.len() && self.covered[n as usize] {
            n += 1;
        }
        n
    }

    fn gaps(&self) -> Vec<(u64, u64)> {
        let mut gaps = Vec::new();
        let mut i = 0usize;
        while i < self.covered.len() {
            if !self.covered[i] {
                let start = i;
                while i < self.covered.len() && !self.covered[i] {
                    i += 1;
                }
                gaps.push((start as u64, i as u64));
            } else {
                i += 1;
            }
        }
        gaps
    }
}

fn merge_parts(
    parts: Vec<UmpPart>,
    groups: &mut HashMap<u64, Assembly>,
    // `None` accepts the Opus audio itags; `Some(itag)` accepts only that
    // video format (a video session's responses carry just its own itag).
    itag_filter: Option<u64>,
) -> u64 {
    let mut added = 0u64;
    for part in parts {
        if itag_filter.is_some_and(|want| part.itag == want)
            || (itag_filter.is_none() && matches!(part.itag, 249 | 250 | 251))
        {
            groups
                .entry(part.stream_id)
                .or_insert_with(Assembly::new)
                .merge(part.offset, &part.payload);
            added += part.payload.len() as u64;
        }
    }
    added
}

fn best_group_id(groups: &HashMap<u64, Assembly>) -> Option<u64> {
    groups
        .iter()
        .max_by_key(|(_, a)| (a.covered_end(), a.buf.len()))
        .map(|(id, _)| *id)
}

fn best_covered(groups: &HashMap<u64, Assembly>) -> u64 {
    best_group_id(groups)
        .map(|id| groups[&id].covered_end())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                break;
            }
            out.push(b | 0x80);
        }
        out
    }

    #[test]
    fn ump_body_parses_media_part() {
        let mut body = vec![0x3a, 0x02, 0x08, 0x02, 0x14];
        let mut header = Vec::new();
        for (field, value) in [(3u64, 251u64), (6, 1000), (14, 4)] {
            header.push(((field << 3) | 0) as u8);
            header.extend(varint(value));
        }
        body.push(header.len() as u8);
        body.extend(header);
        body.extend([0x15, 0x80, 0x00, 0x08, 0x00]);
        body.extend(b"ABCD");
        body.extend([0x16, 0x01, 0x00]);
        let parts = parse_ump_body(&body);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].itag, 251);
        assert_eq!(parts[0].offset, 1000);
        assert_eq!(parts[0].payload, b"ABCD");
    }

    #[test]
    fn assembly_places_by_offset_and_reports_gaps() {
        let mut a = Assembly::new();
        a.merge(10, b"xy");
        a.merge(0, b"0123456789");
        assert_eq!(a.covered_end(), 12);
        assert!(a.gaps().is_empty());
        a.merge(20, b"z");
        assert_eq!(a.gaps(), vec![(12, 20)]);
    }

    #[test]
    fn js_url_extraction() {
        let html = r#"{"jsUrl":"/s/player/abc123/player_ias.vflset/en_US/base.js"}"#;
        assert_eq!(
            extract_js_url(html).as_deref(),
            Some("/s/player/abc123/player_ias.vflset/en_US/base.js")
        );
    }

    #[tokio::test]
    #[ignore = "live native SABR extraction; run manually"]
    async fn extract_live_track() {
        let cookie_file = std::path::PathBuf::from(std::env::var("APPDATA").unwrap())
            .join("Vey-Rust")
            .join("yt-cookies.txt");
        let text = std::fs::read_to_string(&cookie_file).expect("yt-cookies.txt");
        let cookie: Vec<String> = text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let p: Vec<&str> = l.split('\t').collect();
                if p.len() >= 7 {
                    Some(format!("{}={}", p[5], p[6]))
                } else {
                    None
                }
            })
            .collect();
        let cookie_header = cookie.join("; ");
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap();
        // Two different tracks in one process: the second exercises the
        // warm paths (persistent Chromium/solver, cached scripts, and
        // PO-minter reuse across video ids).
        for (run, video_id) in ["kJQP7kiw5Fk", "DlFXDl_ROAM"].iter().enumerate() {
            let started = std::time::Instant::now();
            let out = extract_audio_webm(&client, video_id, Some(&cookie_header)).await;
            match &out {
                Ok(w) => {
                    eprintln!(
                        "run {run}: extracted {} bytes, {}s in {:?}",
                        w.webm.len(),
                        w.duration_secs,
                        started.elapsed()
                    );
                    if run == 0 {
                        let p = "C:\\Users\\superstilist\\AppData\\Local\\Temp\\opencode\\vey_native.webm";
                        std::fs::write(p, &w.webm).expect("write webm");
                    }
                }
                Err(e) => eprintln!("run {run}: extraction failed fast: {e}"),
            }
            assert!(out.is_ok(), "live extraction should succeed");
        }
    }

    #[tokio::test]
    #[ignore = "live SABR video extraction; run manually"]
    async fn extract_live_video_mp4() {
        let cookie_file = std::path::PathBuf::from(std::env::var("APPDATA").unwrap())
            .join("Vey-Rust")
            .join("yt-cookies.txt");
        let text = std::fs::read_to_string(&cookie_file).expect("yt-cookies.txt");
        let cookie: Vec<String> = text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let p: Vec<&str> = l.split('\t').collect();
                if p.len() >= 7 {
                    Some(format!("{}={}", p[5], p[6]))
                } else {
                    None
                }
            })
            .collect();
        let cookie_header = cookie.join("; ");
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap();
        let out = extract_video_mp4(&client, "6hzrDeceEKc", Some(&cookie_header), 480)
            .await
            .expect("live video extraction should succeed");
        assert!(out.mp4.len() > 1_000_000, "mp4 too small: {} B", out.mp4.len());
        assert_eq!(&out.mp4[4..8], b"ftyp", "not an MP4 container");
        assert!(
            out.height > 0 && out.height <= 480,
            "picked height {} outside cap",
            out.height
        );
        let path = std::env::temp_dir().join("vey-sabr-live.mp4");
        std::fs::write(&path, &out.mp4).expect("write mp4");
        let decoded = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-ss",
                "5",
                "-i",
                path.to_str().unwrap(),
                "-an",
                "-frames:v",
                "1",
                "-f",
                "null",
                "-",
            ])
            .output()
            .expect("ffmpeg available");
        assert!(
            decoded.status.success(),
            "ffmpeg decode failed: {}",
            String::from_utf8_lossy(&decoded.stderr)
        );
    }
}
