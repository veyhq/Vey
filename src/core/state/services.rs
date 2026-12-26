//! Portable application data. No window, audio device, Tauri, or account state.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[path = "services/library_view.rs"]
mod library_view;
#[path = "services/models.rs"]
mod models;
#[path = "services/store_ops.rs"]
mod store_ops;
#[cfg(test)]
#[path = "services/tests.rs"]
mod tests;

pub use library_view::Queue;
#[allow(unused_imports)]
use library_view::*;
pub(crate) use library_view::{
    normalize_music_text, shuffle_tracks, LibraryCategory, LibraryCollection, LibraryFilter,
    LibrarySort, LibraryViewState,
};
#[allow(unused_imports)]
use models::*;
pub use models::{
    deduplicate_tracks, key_is_remote, normalize_path, normalize_sources, now_ms,
    same_track_identity, track_video_id, video_id, CachedLyrics, CatalogMetadata, ColorMode,
    History, KawarpSettings, LyricsChoice, MiniModelWeights, Playlist, RecommendationModel,
    Settings, Source, Store, Track,
};
#[allow(unused_imports)]
use store_ops::*;
