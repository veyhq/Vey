use super::*;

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
    let parent = path
        .parent()
        .ok_or_else(|| "invalid cache path".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    std::fs::write(
        path,
        serde_json::to_vec(&Cached {
            version: 5,
            saved: crate::services::now_ms(),
            alternatives: alternatives.to_vec(),
        })
        .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

pub fn load_cache(track: &Track) -> Option<Vec<LyricsAlternative>> {
    let c: Cached = serde_json::from_slice(&std::fs::read(cache_path(track)).ok()?).ok()?;
    (c.version == 5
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
    
            ..Default::default()})
}
