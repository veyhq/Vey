//! Vey LRC native lyrics renderer adapter.
//! Source cues stay canonical; wrapping, glow masks and glyph plans are retained
//! across playback samples.
use crate::{
    native_lyric_focus::FocusPaint,
    native_lyric_follow::{FollowIndex, ScrollTargets},
    native_lyric_fonts as fonts,
    native_lyric_paint::WordPaint,
    vey_lrc_core::engine::{
        PassiveScroll, PlaybackClock, ScrollPlan, ScrollPolicy, ScrollState, Timeline,
    },
    LyricRow, MainWindow, VeyLrcGlyph, VeyLrcInstrumental, VeyLrcRow, VeyLrcWord,
};
use braccato_slint::{LayoutOptions, Lyric, LyricPart, LyricSyncType, StageRole};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[path = "native_lyrics/driver.rs"]
mod driver;
#[path = "native_lyric_layout.rs"]
mod layout_worker;
#[path = "native_lyrics/shaping.rs"]
mod shaping;
#[cfg(test)]
#[path = "native_lyrics/tests.rs"]
mod tests;

pub use driver::install;
#[allow(unused_imports)]
use shaping::*;
