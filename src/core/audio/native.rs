//! Vey native audio core.
//!
//! rodio's OutputStream is !Send on Windows (WASAPI), so we spawn a dedicated
//! audio thread that owns OutputStream + Sink, and all commands are sent via
//! a channel. Tauri state holds only the channel sender + a Mutex for status
//! queries, both of which are Send + Sync.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use lofty::prelude::*;
use lofty::probe::Probe;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use walkdir::WalkDir;

#[path = "native/audio_engine.rs"]
mod sub_audio_engine;
#[path = "native/fast_tube.rs"]
mod sub_fast_tube;
#[path = "native/scan.rs"]
mod sub_scan;
#[path = "native/types.rs"]
mod sub_types;
#[path = "native/ytm_browse.rs"]
mod sub_ytm_browse;
#[path = "native/ytm_catalog.rs"]
mod sub_ytm_catalog;
#[path = "native/ytm_download.rs"]
mod sub_ytm_download;
#[path = "native/ytm_match.rs"]
mod sub_ytm_match;
#[path = "native/ytm_remux.rs"]
mod sub_ytm_remux;
#[path = "native/ytm_resolve.rs"]
mod sub_ytm_resolve;
#[path = "native/ytm_search.rs"]
mod sub_ytm_search;
#[path = "native/ytm_streams.rs"]
mod sub_ytm_streams;
#[path = "native/ytm_thumbnails.rs"]
mod sub_ytm_thumbnails;

#[allow(unused_imports)]
use sub_audio_engine::*;
pub use sub_audio_engine::*;
#[allow(unused_imports)]
use sub_fast_tube::*;
pub use sub_fast_tube::*;
#[allow(unused_imports)]
use sub_scan::*;
pub use sub_scan::*;
#[allow(unused_imports)]
use sub_types::*;
pub use sub_types::*;
#[allow(unused_imports)]
use sub_ytm_browse::*;
pub use sub_ytm_browse::*;
#[allow(unused_imports)]
use sub_ytm_catalog::*;
pub use sub_ytm_catalog::*;
#[allow(unused_imports)]
use sub_ytm_download::*;
pub use sub_ytm_download::*;
#[allow(unused_imports)]
use sub_ytm_match::*;
pub use sub_ytm_match::*;
#[allow(unused_imports)]
use sub_ytm_remux::*;
#[allow(unused_imports)]
use sub_ytm_resolve::*;
#[allow(unused_imports)]
use sub_ytm_search::*;
pub use sub_ytm_search::*;
#[allow(unused_imports)]
use sub_ytm_streams::*;
#[allow(unused_imports)]
pub use sub_ytm_streams::*;
#[allow(unused_imports)]
use sub_ytm_thumbnails::*;

#[cfg(test)]
#[path = "native/tests.rs"]
mod tests;
