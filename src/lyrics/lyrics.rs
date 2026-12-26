//! Rust lyric primitives used by the Slint renderer.
//!
//! The parser deliberately keeps timing and background-vocal data separate
//! from presentation so provider adapters can feed the same view model.

use regex::Regex;
use std::sync::LazyLock;
static QRC_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*\[\d+,\d+\]").unwrap());
static QRC_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\((\d+),(\d+)(?:,\d+)?\)").unwrap());
static QRC_CONTENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)LyricContent\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap());
static LRC_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\d{1,4}:\d{2}(?::\d{2})?(?:[.,:]\d{1,3})?\]").unwrap());
static LRC_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<\d{1,4}:\d{2}(?::\d{2})?(?:[.,:]\d{1,3})?>").unwrap());
static SRT_CUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^\s*\d{1,2}:\d{2}(?::\d{2})?[,.]\d{1,6}\s*-->\s*\d{1,2}:\d{2}(?::\d{2})?[,.]\d{1,6}",
    )
    .unwrap()
});
static SUBTITLE_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?[A-Za-z][^>]*>").unwrap());
static TTML_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<(?:[A-Za-z_][\w.-]*:)?tt(?:\s|/?>)").unwrap());
static TTML_TIMING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:begin|end|dur)\s*=").unwrap());
#[path = "lyrics/formats.rs"]
mod formats;
#[path = "lyrics/payload.rs"]
mod payload;
#[cfg(test)]
#[path = "lyrics/tests.rs"]
mod tests;
#[path = "lyrics/types.rs"]
mod types;

#[allow(unused_imports)]
use formats::*;
pub use formats::*;
#[allow(unused_imports)]
use payload::*;
pub use payload::*;
#[allow(unused_imports)]
use types::*;
pub use types::*;
