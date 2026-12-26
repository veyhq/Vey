use crate::{lyrics::*, services::Track, storage};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[path = "lyrics_service/auth.rs"]
mod cache;
#[path = "lyrics_service/providers.rs"]
mod providers;
#[cfg(test)]
#[path = "lyrics_service/tests.rs"]
mod tests;

#[allow(unused_imports)]
use cache::*;
pub use cache::{load_cache, parse, save_cache};
#[allow(unused_imports)]
use providers::*;
pub use providers::{extract_track_urls, fetch, fetch_from_urls, fetch_with_progress};
