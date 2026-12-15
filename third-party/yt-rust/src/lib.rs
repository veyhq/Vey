//! Provider-oriented YouTube discovery primitives.
//!
//! The official YouTube Data API provider exposes video search, metadata, and
//! popular-video charts. It does not expose the full YouTube Music catalog,
//! Music-specific suggestions, or personalized Music recommendations. Playback
//! is handed off to YouTube's player; the `sabr` module additionally
//! implements a native SABR audio extraction engine (session fetch,
//! JS challenge solving, range walking, UMP reassembly).

pub mod error;
pub mod models;
pub mod provider;
pub mod providers;
pub mod recommendations;
#[cfg(feature = "youtube-music")]
pub mod sabr;

pub use error::{Error, Result};
pub use models::*;
pub use provider::*;
