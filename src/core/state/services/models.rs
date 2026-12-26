use super::*;
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct CatalogMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: f64,
    pub thumbnail_url: String,
    pub local_source_key: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Track {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: f64,
    pub video_id: Option<String>,
    /// Paired music-video ID used for the visual clip while `video_id` stays the audio source.
    pub clip_video_id: Option<String>,
    pub thumbnail_url: String,
    /// YT Music metadata stays separate from local file tags and artwork.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_metadata: Option<CatalogMetadata>,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Source {
    pub id: String,
    pub kind: String,
    pub path: String,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub tracks: Vec<String>,
    pub author: String,
    pub updated_at: u64,
    pub is_public: bool,
    pub source_playlist_id: String,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct History {
    pub track: Track,
    #[serde(alias = "played_at")]
    pub played_at: u64,
    #[serde(alias = "play_count")]
    pub play_count: u32,
    #[serde(alias = "completion_count")]
    pub completion_count: u32,
    #[serde(alias = "skip_count")]
    pub skip_count: u32,
}
/// Tunable weights of the local mini-algorithm refined by server training batches.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct MiniModelWeights {
    pub play: f32,
    pub completion: f32,
    pub skip: f32,
    pub like: f32,
    pub dislike: f32,
    pub recency: f32,
    pub artist_affinity: f32,
    pub consensus: f32,
    pub bias: f32,
}
impl Default for MiniModelWeights {
    fn default() -> Self {
        Self {
            play: 1.0,
            completion: 2.0,
            skip: 3.0,
            like: 8.0,
            dislike: 12.0,
            recency: 1.0,
            artist_affinity: 1.0,
            consensus: 0.55,
            bias: 0.0,
        }
    }
}
impl MiniModelWeights {
    pub fn sanitized(&self) -> Self {
        let clamp = |v: f32, fallback: f32, min: f32, max: f32| {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                fallback
            }
        };
        let d = Self::default();
        Self {
            play: clamp(self.play, d.play, 0.0, 6.0),
            completion: clamp(self.completion, d.completion, 0.0, 8.0),
            skip: clamp(self.skip, d.skip, 0.0, 10.0),
            like: clamp(self.like, d.like, 0.0, 24.0),
            dislike: clamp(self.dislike, d.dislike, 0.0, 30.0),
            recency: clamp(self.recency, d.recency, 0.0, 6.0),
            artist_affinity: clamp(self.artist_affinity, d.artist_affinity, 0.0, 4.0),
            consensus: clamp(self.consensus, d.consensus, 0.0, 3.0),
            bias: clamp(self.bias, d.bias, -6.0, 6.0),
        }
    }
}

/// Private, compact recommendation profile and its cached public candidates.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RecommendationModel {
    pub schema_version: u16,
    pub updated_at: u64,
    pub profile_updated_at: u64,
    pub personalized: bool,
    pub model_version: u32,
    pub model_updated_at: u64,
    pub trained_samples: u32,
    pub weights: MiniModelWeights,
    /// Stable track identities only when syncing; local paths are filtered out.
    pub track_weights: BTreeMap<String, i16>,
    pub artist_weights: BTreeMap<String, i16>,
    pub server_track_boosts: BTreeMap<String, i16>,
    pub server_artist_boosts: BTreeMap<String, i16>,
    pub disliked_tracks: BTreeSet<String>,
    pub tracks: Vec<Track>,
}
impl Default for RecommendationModel {
    fn default() -> Self {
        Self {
            schema_version: 1,
            updated_at: 0,
            profile_updated_at: 0,
            personalized: false,
            model_version: 0,
            model_updated_at: 0,
            trained_samples: 0,
            weights: MiniModelWeights::default(),
            track_weights: BTreeMap::new(),
            artist_weights: BTreeMap::new(),
            server_track_boosts: BTreeMap::new(),
            server_artist_boosts: BTreeMap::new(),
            disliked_tracks: BTreeSet::new(),
            tracks: Vec::new(),
        }
    }
}
impl RecommendationModel {
    pub fn merge_newer(&mut self, incoming: RecommendationModel) {
        if incoming.profile_updated_at > self.profile_updated_at {
            self.profile_updated_at = incoming.profile_updated_at;
            self.track_weights = incoming.track_weights;
            self.artist_weights = incoming.artist_weights;
            self.disliked_tracks = incoming.disliked_tracks;
        }
        if incoming.model_version > self.model_version
            || (incoming.model_version == self.model_version
                && incoming.model_updated_at > self.model_updated_at)
        {
            self.model_version = incoming.model_version;
            self.model_updated_at = incoming.model_updated_at;
            self.trained_samples = incoming.trained_samples;
            self.weights = incoming.weights.sanitized();
            self.server_track_boosts = incoming.server_track_boosts;
            self.server_artist_boosts = incoming.server_artist_boosts;
        }
        if incoming.updated_at > self.updated_at {
            self.updated_at = incoming.updated_at;
            self.personalized = incoming.personalized;
            self.tracks = incoming.tracks;
        }
        self.schema_version = self.schema_version.max(incoming.schema_version);
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub home_layout: u8,
    pub home_rotate: bool,
    pub language: String,
    pub kawarp: KawarpSettings,
    pub volume: f32,
    pub color_mode: ColorMode,
    pub color_hue: u16,
    // Retained internally for audio/lyric clocks; removed user preference.
    #[serde(skip, default = "normal_playback_rate")]
    pub rate: f32,
    pub art_mode: String,
    /// Clip quality: "auto" (by measured network speed) or a max height
    /// ("240" / "360" / "480") chosen manually in the picker.
    pub video_quality: String,
    pub download_badge_shown: bool,
    pub download_badge_style: String,
    pub download_badge_position: String,
    pub lyrics_provider: String,
    pub lyrics_theme_css: String,
    pub lyrics_font_family: String,
    /// Raw `*.sun` theme file (Vey's own sectioned DSL). When non-empty it
    /// wins over `lyrics_theme_css`: it is parsed and compiled to the same
    /// CSS variables the CSS path consumes.
    pub theme_sun: String,
    pub theme_entire_player: bool,
    pub lyrics_romanization: bool,
    pub lyrics_translation: bool,
    pub lyrics_secondary_gap: f32,
    pub lyrics_translation_language: String,
    pub lyrics_stage: bool,
    pub lyrics_reduced_motion: bool,
    pub navigation_blur: bool,
    pub lyric_scroll_motion: String,
    pub page_motion: String,
    pub artwork_motion: String,
    pub lyrics_passive_scroll: bool,
    pub shuffle: bool,
    pub repeat: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct KawarpSettings {
    pub opacity: f32,
    pub warp: f32,
    pub blur: u32,
    pub saturation: f32,
    pub dithering: f32,
    pub dim_bright: bool,
}
impl Default for KawarpSettings {
    fn default() -> Self {
        Self {
            opacity: 0.28,
            warp: 1.,
            blur: 15,
            saturation: 1.5,
            dithering: 0.02,
            dim_bright: true,
        }
    }
}
impl KawarpSettings {
    pub fn normalized(mut self) -> Self {
        let finite = |value: f32, fallback: f32, max: f32| {
            if value.is_finite() {
                value.clamp(0., max)
            } else {
                fallback
            }
        };
        self.opacity = finite(self.opacity, 0.28, 1.);
        self.warp = finite(self.warp, 1., 1.);
        self.blur = self.blur.clamp(1, 40);
        self.saturation = finite(self.saturation, 1.5, 2.);
        self.dithering = finite(self.dithering, 0.02, 0.05);
        self
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorMode {
    Static,
    Background,
    #[default]
    #[serde(other)]
    Dynamic,
}
impl ColorMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Background => "background",
            Self::Dynamic => "dynamic",
        }
    }
    pub fn from_name(name: &str) -> Self {
        match name {
            "static" => Self::Static,
            "background" => Self::Background,
            _ => Self::Dynamic,
        }
    }
}
pub(super) fn normal_playback_rate() -> f32 {
    1.
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            home_layout: 0,
            home_rotate: false,
            language: "uk".into(),
            kawarp: KawarpSettings::default(),
            volume: 1.,
            color_mode: ColorMode::Static,
            color_hue: 210,
            rate: 1.,
            art_mode: "cover".into(),
            video_quality: "auto".into(),
            download_badge_shown: true,
            download_badge_style: "triangle".into(),
            download_badge_position: "bottom-right".into(),
            lyrics_provider: "auto".into(),
            lyrics_theme_css: String::new(),
            lyrics_font_family: String::new(),
            theme_sun: String::new(),
            theme_entire_player: true,
            lyrics_romanization: true,
            lyrics_translation: true,
            lyrics_secondary_gap: 0.65,
            lyrics_translation_language: "auto".into(),
            lyrics_stage: false,
            lyrics_reduced_motion: false,
            navigation_blur: true,
            lyric_scroll_motion: "smooth".into(),
            page_motion: "slide".into(),
            artwork_motion: "default".into(),
            lyrics_passive_scroll: false,
            shuffle: false,
            repeat: "off".into(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedLyrics {
    #[serde(default)]
    pub parser_version: u32,
    pub saved_at: u64,
    pub alternatives: Vec<crate::lyrics::LyricsAlternative>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricsChoice {
    pub provider: String,
    pub format: String,
    pub sync_type: crate::lyrics::LyricsSyncType,
    pub fingerprint: String,
}
pub(super) fn lyrics_fingerprint(alt: &crate::lyrics::LyricsAlternative) -> String {
    use sha1::{Digest, Sha1};
    format!(
        "{:x}",
        Sha1::digest(serde_json::to_vec(alt).unwrap_or_default())
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub version: u32,
    pub migrated: bool,
    pub settings: Settings,
    pub sources: Vec<Source>,
    pub tracks: Vec<Track>,
    pub likes: BTreeSet<String>,
    pub playlists: Vec<Playlist>,
    pub history: Vec<History>,
    pub recommendations: RecommendationModel,
    pub home_catalog: crate::discovery::Catalog,
    /// Account-specific YouTube recommendations stay in memory on this device.
    #[serde(skip)]
    pub personalized_home_catalog: crate::discovery::Catalog,
    #[serde(skip)]
    pub artist_page_catalog: crate::discovery::Catalog,
    pub offsets: BTreeMap<String, i64>,
    pub legacy: BTreeMap<String, Value>,
    pub lyrics_cache: BTreeMap<String, std::sync::Arc<CachedLyrics>>,
    /// Public track key -> complete permanent local file, never the stream cache.
    pub downloads: BTreeMap<String, String>,
    /// Explicitly hidden local library entries. This is optional in the v1
    /// store so older saves load unchanged.
    #[serde(default)]
    pub library_excluded: BTreeSet<String>,
    pub lyrics_choices: BTreeMap<String, LyricsChoice>,
    pub lyrics_enrichment: BTreeMap<String, crate::lyrics_translation::Enrichment>,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            version: 1,
            migrated: false,
            settings: Settings::default(),
            sources: vec![],
            tracks: vec![],
            likes: BTreeSet::new(),
            playlists: vec![],
            history: vec![],
            recommendations: RecommendationModel::default(),
            home_catalog: crate::discovery::Catalog::default(),
            personalized_home_catalog: crate::discovery::Catalog::default(),
            artist_page_catalog: crate::discovery::Catalog::default(),
            offsets: BTreeMap::new(),
            legacy: BTreeMap::new(),
            lyrics_cache: BTreeMap::new(),
            downloads: BTreeMap::new(),
            library_excluded: BTreeSet::new(),
            lyrics_choices: BTreeMap::new(),
            lyrics_enrichment: BTreeMap::new(),
        }
    }
}
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
/// YouTube video ids are always 11 URL-safe characters.
pub fn video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
/// Keys that identify a stream/cloud entry rather than a local file.
pub fn key_is_remote(key: &str) -> bool {
    key.starts_with("yt://") || key.starts_with("cloud://")
}
pub fn track_video_id(track: &Track) -> Option<&str> {
    track
        .video_id
        .as_deref()
        .filter(|id| video_id(id))
        .or_else(|| track.path.strip_prefix("yt://").filter(|id| video_id(id)))
}
pub(super) fn normalized_track_text(value: &str) -> String {
    value
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|character| character.is_alphanumeric())
        .collect()
}
pub(super) fn same_track_metadata(a: &Track, b: &Track) -> bool {
    let title_a = normalized_track_text(&a.title);
    let title_b = normalized_track_text(&b.title);
    let artist_a = normalized_track_text(&a.artist);
    let artist_b = normalized_track_text(&b.artist);
    !title_a.is_empty()
        && !artist_a.is_empty()
        && title_a == title_b
        && artist_a == artist_b
        && a.duration_secs.is_finite()
        && b.duration_secs.is_finite()
        && a.duration_secs > 0.0
        && b.duration_secs > 0.0
        && (a.duration_secs - b.duration_secs).abs() <= 5.0
}
/// Match canonical YouTube IDs first. When only one side has an ID, use an
/// unambiguous exact metadata/duration match to pair a local file with its web
/// result. Two different IDs always represent separate versions.
pub fn same_track_identity(a: &Track, b: &Track) -> bool {
    match (track_video_id(a), track_video_id(b)) {
        (Some(left), Some(right)) => left == right,
        _ => same_track_metadata(a, b),
    }
}
pub(super) fn merge_track_metadata(existing: &mut Track, mut incoming: Track) {
    if normalize_path(&existing.path) == normalize_path(&incoming.path) {
        // A new scan may not contain the identity or artwork found earlier.
        // Keep them only while the file still describes the same recording.
        if same_track_metadata(existing, &incoming)
            && (track_video_id(&incoming).is_none()
                || track_video_id(&incoming) == track_video_id(existing))
        {
            if track_video_id(&incoming).is_none() {
                incoming.video_id = track_video_id(existing).map(str::to_owned);
            }
            if incoming.clip_video_id.is_none() {
                incoming.clip_video_id = existing.clip_video_id.clone();
            }
            if incoming.thumbnail_url.is_empty() {
                incoming.thumbnail_url = existing.thumbnail_url.clone();
            }
            if incoming.catalog_metadata.is_none() {
                incoming.catalog_metadata = existing.catalog_metadata.clone();
            }
        }
        *existing = incoming;
        return;
    }
    if key_is_remote(&existing.path) && !key_is_remote(&incoming.path) {
        existing.path = incoming.path.clone();
    }
    if track_video_id(existing).is_none() {
        existing.video_id = track_video_id(&incoming).map(str::to_owned);
    }
    if existing.clip_video_id.is_none() {
        existing.clip_video_id = incoming.clip_video_id.clone();
    }
    if existing.title.trim().is_empty() || existing.title.eq_ignore_ascii_case("unknown title") {
        existing.title = incoming.title;
    }
    if existing.artist.trim().is_empty() || existing.artist.eq_ignore_ascii_case("unknown artist") {
        existing.artist = incoming.artist;
    }
    if existing.album.trim().is_empty() {
        existing.album = incoming.album;
    }
    if !existing.duration_secs.is_finite() || existing.duration_secs <= 0.0 {
        existing.duration_secs = incoming.duration_secs;
    }
    if existing.thumbnail_url.is_empty() {
        existing.thumbnail_url = incoming.thumbnail_url;
    }
    if existing.catalog_metadata.is_none() {
        existing.catalog_metadata = incoming.catalog_metadata;
    }
}
/// Deduplicate a catalog/search/library batch in first-seen order. Metadata
/// fallback is accepted only when exactly one candidate fits.
pub fn deduplicate_tracks(tracks: impl IntoIterator<Item = Track>) -> Vec<Track> {
    let mut result = Vec::<Track>::new();
    let mut by_id = std::collections::HashMap::<String, usize>::new();
    let mut by_path = std::collections::HashMap::<String, usize>::new();
    let mut by_metadata = std::collections::HashMap::<(String, String), Vec<usize>>::new();
    for track in tracks {
        let id = track_video_id(&track).map(str::to_owned);
        let path = normalize_path(&track.path);
        let key = (
            normalized_track_text(&track.title),
            normalized_track_text(&track.artist),
        );
        let mut matched = id.as_ref().and_then(|id| by_id.get(id).copied());
        if matched.is_none() {
            matched = by_path.get(&path).copied();
        }
        if matched.is_none() && !key.0.is_empty() && !key.1.is_empty() {
            let candidates: Vec<usize> = by_metadata
                .get(&key)
                .into_iter()
                .flatten()
                .copied()
                .filter(|index| same_track_identity(&result[*index], &track))
                .collect();
            if candidates.len() == 1 {
                matched = candidates.first().copied();
            }
        }
        if let Some(index) = matched {
            merge_track_metadata(&mut result[index], track);
            by_path.insert(normalize_path(&result[index].path), index);
            if let Some(id) = track_video_id(&result[index]).map(str::to_owned) {
                by_id.entry(id).or_insert(index);
            }
        } else {
            let index = result.len();
            by_path.entry(path).or_insert(index);
            if let Some(id) = id {
                by_id.entry(id).or_insert(index);
            }
            if !key.0.is_empty() && !key.1.is_empty() {
                by_metadata.entry(key).or_default().push(index);
            }
            result.push(track);
        }
    }
    result
}
pub fn normalize_path(path: &str) -> String {
    let slash = path.trim().replace('\\', "/");
    let unc = slash.starts_with("//");
    let mut result = String::new();
    for part in slash.split('/').filter(|p| !p.is_empty()) {
        if !result.is_empty() {
            result.push('/');
        }
        result.push_str(part);
    }
    if unc {
        result.insert_str(0, "//");
    } else if slash.starts_with('/') {
        result.insert(0, '/');
    }
    if result.len() == 2 && result.ends_with(':') {
        result.push('/');
    }
    if result.is_empty() {
        result.push('/');
    }
    result
}
pub fn normalize_sources(sources: Vec<Source>) -> Vec<Source> {
    let mut seen = BTreeSet::new();
    sources
        .into_iter()
        .filter(|s| ["folder", "file"].contains(&s.kind.as_str()) && !s.path.trim().is_empty())
        .map(|mut s| {
            s.path = normalize_path(&s.path);
            s
        })
        .filter(|s| {
            let path = if cfg!(windows)
                || s.path.as_bytes().get(1) == Some(&b':')
                || s.path.starts_with("//")
            {
                s.path.to_lowercase()
            } else {
                s.path.clone()
            };
            seen.insert(format!("{}:{path}", s.kind))
        })
        .collect()
}
