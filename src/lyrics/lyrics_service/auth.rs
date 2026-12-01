use super::*;
#[derive(Default, Serialize, Deserialize)]
pub struct JwtCache {
    pub(super) token: String,
    pub(super) exp: u64,
}
impl JwtCache {
    pub fn token(&self) -> Option<String> {
        self.usable(crate::services::now_ms() / 1000)
            .then(|| self.token.clone())
    }
    pub fn usable(&self, now: u64) -> bool {
        !self.token.is_empty() && self.exp > now
    }
    pub fn should_renew(&self, now: u64) -> bool {
        self.exp <= now.saturating_add(3600)
    }
    pub fn accept(&mut self, token: String) -> Result<(), String> {
        let token = normalize_token(&token);
        let exp = jwt_exp(&token).ok_or("Некоректний JWT")?;
        if exp <= crate::services::now_ms() / 1000 {
            return Err("JWT прострочено".into());
        }
        self.token = token;
        self.exp = exp;
        Ok(())
    }
    pub fn load() -> Self {
        let mut cached = std::fs::read(storage::data_dir().join("lyrics-auth.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .unwrap_or_default();
        // Derive expiry from the actual token rather than trusting a stale side field.
        cached.token = normalize_token(&cached.token);
        cached.exp = jwt_exp(&cached.token).unwrap_or(0);
        cached
    }
    pub(super) fn save(&self) -> Result<(), String> {
        std::fs::create_dir_all(storage::data_dir()).map_err(|e| e.to_string())?;
        std::fs::write(
            storage::data_dir().join("lyrics-auth.json"),
            serde_json::to_vec(self).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
    pub fn clear(&mut self) {
        self.token.clear();
        self.exp = 0;
        let _ = std::fs::remove_file(storage::data_dir().join("lyrics-auth.json"));
    }
    pub async fn exchange(&mut self, token: String) -> Result<(), String> {
        let token = normalize_token(&token);
        if token.is_empty() {
            return Err("Порожній Turnstile token".into());
        }
        // The original app also accepts an already-issued JWT without exchanging it.
        let jwt = if jwt_exp(&token).is_some() {
            token
        } else {
            native::verify_turnstile(token, Some(BASE.into())).await?
        };
        self.accept(jwt)?;
        self.save()
    }
}

pub(crate) fn normalize_token(raw: &str) -> String {
    let mut raw = raw.trim().to_owned();
    for _ in 0..8 {
        if raw
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("bearer "))
        {
            raw = raw[7..].trim().to_owned();
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            break;
        };
        let next = if let Some(text) = value.as_str() {
            Some(text.to_owned())
        } else {
            [
                "jwt",
                "token",
                "access_token",
                "accessToken",
                "data",
                "result",
            ]
            .iter()
            .filter_map(|key| value.get(key))
            .find(|v| v.is_string() || v.is_object())
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string())
            })
        };
        let Some(next) = next else {
            break;
        };
        raw = next.trim().to_owned();
    }
    raw
}

pub(super) fn jwt_exp(token: &str) -> Option<u64> {
    let segments = token.split('.').collect::<Vec<_>>();
    if segments.len() != 3 || segments.iter().any(|s| s.is_empty()) {
        return None;
    }
    let payload = segments[1];
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()?
        .get("exp")?
        .as_u64()
}

pub(super) const MANUAL_AUTH_REQUIRED: &str =
    "Dacubeking: потрібна ручна перевірка Turnstile у налаштуваннях слів";

// There is no silent Turnstile flow: use a valid saved token, or ask for the
// existing user-initiated browser verification. Other sources run independently.
pub(super) async fn ensure_jwt() -> Result<String, String> {
    saved_token_or_manual(&JwtCache::load())
}

pub(super) fn saved_token_or_manual(cache: &JwtCache) -> Result<String, String> {
    cache.token().ok_or_else(|| MANUAL_AUTH_REQUIRED.into())
}

/// Check the locally saved credential; verification is user initiated.
pub async fn prewarm_authentication() -> Result<JwtCache, String> {
    ensure_jwt().await?;
    Ok(JwtCache::load())
}

pub(super) fn invalidate_jwt(rejected: &str) {
    let mut cached = JwtCache::load();
    if cached.token == rejected {
        cached.clear();
    }
}

pub(super) fn valid_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// Exact URLSearchParams fields used by the WebStorm app's buildV2LyricsBody.
pub fn v2_lyrics_form(track: &Track, video_id: &str, token: &str) -> HashMap<String, String> {
    let album = regex::Regex::new(r"(?i)\s*-\s*(Single|EP|Album|Deluxe|Remix)\b.*$")
        .unwrap()
        .replace(&track.album, "")
        .trim()
        .to_string();
    let duration = if track.duration_secs.is_finite() {
        track.duration_secs.max(0.).round() as u64
    } else {
        0
    };
    HashMap::from([
        ("videoId".into(), video_id.into()),
        ("song".into(), track.title.trim().into()),
        ("artist".into(), track.artist.trim().into()),
        ("album".into(), album),
        ("duration".into(), duration.to_string()),
        ("alwaysFetchMetadata".into(), "false".into()),
        ("token".into(), token.into()),
    ])
}

/// v2 can answer SSE, direct lyrics, or a JSON-wrapped lyric payload.
pub fn parse_lyrics_response(raw: &str) -> Vec<LyricsAlternative> {
    parse_lyrics_response_depth(raw, 0)
}
pub(super) fn parse_lyrics_response_depth(raw: &str, depth: usize) -> Vec<LyricsAlternative> {
    if depth > 8 {
        return vec![];
    }
    let raw = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if raw.starts_with("```") || raw.starts_with("~~~") {
        if let Some(body) = crate::lyrics::code_fence_body(raw) {
            return parse_lyrics_response_depth(body, depth + 1);
        }
        return crate::lyrics::recover_ttml(raw)
            .map(|document| parse_lyrics_response_depth(&document, depth + 1))
            .unwrap_or_default();
    }
    if let Some(document) = crate::lyrics::recover_ttml(raw) {
        return parse_lyrics_response_depth(&document, depth + 1);
    }
    if raw.starts_with('"') {
        return serde_json::from_str::<String>(raw)
            .map(|body| parse_lyrics_response_depth(&body, depth + 1))
            .unwrap_or_default();
    }
    if matches!(raw, "" | "null" | "{}" | "[DONE]") {
        return vec![];
    }
    let is_sse = raw
        .lines()
        .any(|l| l.starts_with("data:") || l.starts_with("event:"));
    let mut alternatives = parse_provider_sse(raw);
    if is_sse {
        return alternatives;
    }
    if alternatives.is_empty() {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) {
            if value.get("results").is_some() {
                alternatives = parse_provider_sse(&format!("data: {raw}\n\n"));
            }
            // API gateways may wrap the same provider records in data/result arrays.
            // Keep every provider alternative instead of treating the envelope as text.
            if alternatives.is_empty() {
                if let Some(records) = value.as_array() {
                    if records
                        .iter()
                        .any(|v| v.get("results").is_some() || v.get("provider").is_some())
                    {
                        for record in records {
                            alternatives.extend(parse_lyrics_response_depth(
                                &record.to_string(),
                                depth + 1,
                            ));
                        }
                    }
                } else {
                    for field in ["data", "result", "response", "payload"] {
                        if let Some(inner) =
                            value.get(field).filter(|v| v.is_object() || v.is_array())
                        {
                            alternatives
                                .extend(parse_lyrics_response_depth(&inner.to_string(), depth + 1));
                            if !alternatives.is_empty() {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    if alternatives.is_empty() {
        if let Some(parsed) = alternative("dacubeking", raw) {
            alternatives.push(parsed);
        }
    }
    alternatives
}
pub(super) fn cache_path(track: &Track) -> PathBuf {
    use sha1::{Digest, Sha1};
    storage::data_dir()
        .join("lyrics")
        .join(format!("{:x}.json", Sha1::digest(track.path.as_bytes())))
}
#[derive(Serialize, Deserialize)]
pub(super) struct Cached {
    #[serde(default)]
    version: u32,
    saved: u64,
    alternatives: Vec<LyricsAlternative>,
}
pub fn save_cache(track: &Track, alternatives: &[LyricsAlternative]) -> Result<(), String> {
    let path = cache_path(track);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(
        path,
        serde_json::to_vec(&Cached {
            version: 4,
            saved: crate::services::now_ms(),
            alternatives: alternatives.to_vec(),
        })
        .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
pub fn load_cache(track: &Track) -> Option<Vec<LyricsAlternative>> {
    let c: Cached = serde_json::from_slice(&std::fs::read(cache_path(track)).ok()?).ok()?;
    (c.version == 4
        && crate::services::now_ms().saturating_sub(c.saved) < 30 * 24 * 3600 * 1000
        && !c.alternatives.is_empty())
    .then_some(c.alternatives)
}
pub fn parse(raw: &str) -> ParsedLyrics {
    parse_payload(raw)
        .map(|(lyrics, _, _)| lyrics)
        .unwrap_or_else(|| parse_plain(""))
}
pub(super) fn alternative(provider: &str, raw: &str) -> Option<LyricsAlternative> {
    let (lyrics, format, sync_type) = parse_payload(raw)?;
    Some(LyricsAlternative {
        provider: provider.into(),
        sync_type,
        format: format.into(),
        lyrics,
    })
}
pub fn migrated_cache(
    store: &crate::services::Store,
    track: &Track,
) -> Option<Vec<LyricsAlternative>> {
    let id = track.video_id.as_deref()?;
    let entry = store.legacy.get(&format!("pvf:lyrics:video:{id}"))?;
    let saved = entry.get("savedAt").and_then(|v| v.as_u64()).unwrap_or(0);
    if entry.get("version").and_then(|v| v.as_u64()) != Some(3)
        || crate::services::now_ms().saturating_sub(saved) > 30 * 24 * 3600 * 1000
    {
        return None;
    }
    if let Some(sse) = entry.get("sseRaw").and_then(|v| v.as_str()) {
        let alts = parse_provider_sse(sse);
        if !alts.is_empty() {
            return Some(alts);
        }
    }
    let raw = entry.get("result")?.get("raw")?.as_str()?;
    alternative("Перенесений кеш", raw).map(|a| vec![a])
}
