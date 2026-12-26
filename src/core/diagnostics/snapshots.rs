//! Deterministic native screenshots, separate from real user data and playback.
//!
//! `--screenshots` renders a fixed fixture library through the real UI at several
//! viewports so layout review never depends on the user's library, the network or
//! input automation. `VEY_SCREENSHOT_DIR` relocates the output and
//! `VEY_SCREENSHOT_ONLY` filters shot names so a review pass can refresh a
//! single page.
use crate::*;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
#[path = "snapshots/fixtures.rs"]
mod fixtures;
#[path = "snapshots/runner.rs"]
mod runner;

#[allow(unused_imports)]
use fixtures::*;
pub use runner::schedule;
