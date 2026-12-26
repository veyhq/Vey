#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LyricPart {
    #[serde(default)]
    pub explicit: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start_time_explicit: bool,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub text: String,
    pub is_background: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LyricLine {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub romanization: String,
    #[serde(default)]
    pub timed_romanization: Vec<LyricPart>,
    #[serde(default)]
    pub translations: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub translation: String,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub text: String,
    pub parts: Vec<LyricPart>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ParsedLyrics {
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub songwriters: Vec<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub offset_ms: i64,
    pub lines: Vec<LyricLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum LyricsSyncType {
    RichSync,
    Word,
    Synced,
    #[default]
    Plain,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LyricsAlternative {
    pub provider: String,
    pub sync_type: LyricsSyncType,
    pub format: String,
    pub lyrics: ParsedLyrics,
    /// Original provider reference/URL when the provider supplied one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    /// Submitter display name when the provider supplied one (Unison).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitter: Option<String>,
    /// Submitter profile URL when derivable (Unison `/curator/<keyId>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitter_url: Option<String>,
    /// Word accuracy vs the chosen reference text, as a percentage (0..=100).
    /// `None` means the candidate was never verified (no suitable reference);
    /// timing metadata is never used to compute this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_accuracy: Option<f64>,
    /// Sequence similarity vs the chosen reference text, as a percentage (0..=100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence_similarity: Option<f64>,
    /// Provider whose lyrics served as the reference text for this candidate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_provider: Option<String>,
    /// Excellent (>=95) / High (90-94) / Acceptable (80-89) / Rejected (<80)
    /// / Unverified (no reference available).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation_grade: Option<String>,
    /// Track identification claimed by the candidate/provider, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_album: Option<String>,
}

pub fn line_has_word_level_timing(line: &LyricLine) -> bool {
    let parts = line
        .parts
        .iter()
        .filter(|part| !part.is_background && !part.text.trim().is_empty())
        .collect::<Vec<_>>();
    if parts.len() < 2
        || !parts.iter().all(|part| part.start_time_explicit)
        || !parts.iter().any(|part| part.start_ms != parts[0].start_ms)
    {
        return false;
    }

    let has_cjk = line.text.chars().any(|ch| {
        matches!(
            ch as u32,
            0x2E80..=0x2FFF
                | 0x3000..=0x30FF
                | 0x3100..=0x312F
                | 0x3130..=0x318F
                | 0x31A0..=0x31BF
                | 0x31F0..=0x31FF
                | 0x3400..=0x4DBF
                | 0x4E00..=0x9FFF
                | 0xAC00..=0xD7AF
                | 0xF900..=0xFAFF
                | 0xFF00..=0xFFEF
                | 0x20000..=0x323AF
        )
    });
    if has_cjk {
        // QRC may time Chinese characters or syllables without spaces.
        // Validate the concatenated cue text, ignoring only whitespace.
        let compact = |text: &str| {
            text.chars()
                .filter(|ch| !ch.is_whitespace())
                .collect::<String>()
        };
        let reconstructed = parts
            .iter()
            .map(|part| part.text.as_str())
            .collect::<String>();
        compact(&reconstructed) == compact(&line.text)
    } else {
        let line_word_count = line.text.split_whitespace().count();
        line_word_count > 1
            && parts
                .iter()
                .all(|part| part.text.split_whitespace().count() == 1)
            && parts.len() == line_word_count
            && parts
                .iter()
                .map(|part| part.text.trim())
                .collect::<Vec<_>>()
                .join(" ")
                == line.text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

pub fn has_word_level_timing(lyrics: &ParsedLyrics) -> bool {
    lyrics.lines.iter().any(line_has_word_level_timing)
}

/// Explicit cues inside a word, as used by Braccato/Unison TTML and QRC.
/// Keep the source's whitespace: adjacent spans can be syllables, whereas a
/// whitespace-only node between spans can be an intentional word boundary.
pub fn line_has_syllable_level_timing(line: &LyricLine) -> bool {
    let lead = line
        .parts
        .iter()
        .filter(|part| !part.is_background)
        .collect::<Vec<_>>();
    let cues = lead
        .iter()
        .copied()
        .filter(|part| !part.text.trim().is_empty())
        .collect::<Vec<_>>();
    if cues.len() < 2
        || cues.len() <= line.text.split_whitespace().count()
        || cues
            .iter()
            .any(|part| !part.start_time_explicit || part.text.split_whitespace().count() != 1)
        || cues
            .windows(2)
            .any(|pair| pair[1].start_ms < pair[0].start_ms)
        || !cues.iter().any(|part| part.start_ms != cues[0].start_ms)
    {
        return false;
    }
    let normalize = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let reconstructed = lead
        .iter()
        .map(|part| part.text.as_str())
        .collect::<String>();
    normalize(&reconstructed) == normalize(&line.text)
}

pub fn line_has_part_level_timing(line: &LyricLine) -> bool {
    line_has_word_level_timing(line) || line_has_syllable_level_timing(line)
}

pub(super) fn background_timing_line(line: &LyricLine) -> LyricLine {
    let parts = line
        .parts
        .iter()
        .filter(|part| part.is_background)
        .cloned()
        .map(|mut part| {
            part.is_background = false;
            part
        })
        .collect::<Vec<_>>();
    LyricLine {
        text: parts.iter().map(|part| part.text.as_str()).collect(),
        parts,
        ..Default::default()
    }
}

pub fn line_has_background_part_timing(line: &LyricLine) -> bool {
    line_has_part_level_timing(&background_timing_line(line))
        // A supplied backing interval is a real cue even when it contains a
        // whole phrase or starts with the lead. Keep it as one cue; no per-word
        // timestamps are inferred from that interval.
        || line.parts.iter().any(|part| {
            part.is_background
                && part.start_time_explicit
                && part.duration_ms > 0
                && !part.text.trim().is_empty()
        })
}

pub fn has_syllable_level_timing(lyrics: &ParsedLyrics) -> bool {
    lyrics.lines.iter().any(|line| {
        line_has_syllable_level_timing(line)
            || line_has_syllable_level_timing(&background_timing_line(line))
    })
}

pub fn has_part_level_timing(lyrics: &ParsedLyrics) -> bool {
    lyrics
        .lines
        .iter()
        .any(|line| line_has_part_level_timing(line) || line_has_background_part_timing(line))
}

pub fn has_any_timing(lyrics: &ParsedLyrics) -> bool {
    lyrics.lines.iter().any(|line| {
        line.start_ms > 0
            || line.duration_ms > 0
            || line
                .parts
                .iter()
                .any(|part| part.start_ms > 0 || part.duration_ms > 0)
    })
}
