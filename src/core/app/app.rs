//! Slint callbacks are thin controllers over Rust services.
use crate::audio::AudioEngine;
use crate::{local_sync, lyrics::*, lyrics_service as ls, native as core, services::*, storage, *};
use futures_util::future::join_all;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use tokio::runtime::Runtime;
#[cfg(test)]
#[path = "app/tests.rs"]
mod artwork_queue_tests;
#[path = "app/callbacks_library.rs"]
mod callbacks_library;
#[path = "app/callbacks_media.rs"]
mod callbacks_media;
#[path = "app/event_loop.rs"]
mod event_loop;
#[path = "app/runtime.rs"]
mod runtime;
#[path = "app/types.rs"]
mod types;
#[path = "app/view.rs"]
mod view;
#[path = "app/workers_catalog.rs"]
mod workers_catalog;
#[path = "app/workers_playback.rs"]
mod workers_playback;

#[allow(unused_imports)]
use callbacks_library::*;
#[allow(unused_imports)]
use callbacks_media::*;
#[allow(unused_imports)]
use event_loop::*;
pub use runtime::run;
#[allow(unused_imports)]
use types::*;
#[allow(unused_imports)]
use view::*;
#[allow(unused_imports)]
use workers_catalog::*;
#[allow(unused_imports)]
use workers_playback::*;
