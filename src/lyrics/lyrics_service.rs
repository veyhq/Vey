use crate::{lyrics::*, native, services::Track, storage};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};
pub(self) const BASE: &str = "https://lyrics.api.dacubeking.com";
#[path = "lyrics_service/auth.rs"]
mod auth;
#[path = "lyrics_service/providers.rs"]
mod providers;
#[cfg(test)]
#[path = "lyrics_service/tests.rs"]
mod tests;

pub(crate) use auth::normalize_token;
#[allow(unused_imports)]
use auth::*;
pub use auth::{
    load_cache, migrated_cache, parse, parse_lyrics_response, prewarm_authentication, save_cache,
    v2_lyrics_form, JwtCache,
};
pub(crate) use providers::fetch_with_interactive_auth;
#[allow(unused_imports)]
use providers::*;
pub use providers::{fetch, fetch_with_progress};
