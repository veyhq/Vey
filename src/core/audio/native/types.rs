use super::*;
pub(super) const AUDIO_EXTS: &[&str] = &[
    "aac", "aif", "aiff", "caf", "flac", "m4a", "m4b", "mka", "mkv", "mov", "mp1", "mp2", "mp3",
    "mp4", "oga", "ogg", "opus", "wav",
];

// ── Shared types ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackMeta {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<i32>,
    pub track_no: Option<u32>,
    pub duration_secs: f64,
    pub file_size: u64,
    pub format: String,
    /// YouTube Music identity stored in the file tags or ` [id]` filename suffix.
    #[serde(default)]
    pub video_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibrarySourceKind {
    System,
    Folder,
    File,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySource {
    pub id: String,
    pub kind: LibrarySourceKind,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceScanState {
    Ready,
    Empty,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceScanStatus {
    pub source_id: String,
    pub state: SourceScanState,
    pub track_count: usize,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryScanResult {
    pub tracks: Vec<TrackMeta>,
    pub source_statuses: Vec<SourceScanStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStatus {
    pub state: PlaybackState,
    pub current_path: Option<String>,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f32,
    pub rate: f32,
    pub ended: bool,
    #[serde(skip_serializing)]
    pub seek_serial: u64,
}

// ── Audio thread commands ─────────────────────────────────────────────────────

pub(super) enum AudioCmd {
    Load {
        path: String,
        autoplay: bool,
        reply: std::sync::mpsc::Sender<Result<(), String>>,
    },
    Play,
    Pause,
    Stop,
    Seek(f64),
    Volume(f32),
    Rate(f32),
}

// ── Shared status (audio thread writes, command handlers read) ────────────────

#[derive(Debug, Default, Clone)]
pub(super) struct SharedStatus {
    pub(super) state: PlaybackState,
    pub(super) current_path: Option<String>,
    pub(super) position_secs: f64,
    pub(super) duration_secs: f64,
    pub(super) volume: f32,
    pub(super) rate: f32,
    pub(super) ended: bool,
    pub(super) sampled_at: Option<std::time::Instant>,
    pub(super) seek_serial: u64,
}

impl SharedStatus {
    pub(super) fn position_at(&self, now: std::time::Instant) -> f64 {
        let elapsed = self.sampled_at.map_or(0., |at| {
            now.saturating_duration_since(at).as_secs_f64().min(0.25)
        });
        let position = self.position_secs
            + if self.state == PlaybackState::Playing {
                elapsed * self.rate as f64
            } else {
                0.
            };
        if self.duration_secs > 0. {
            position.min(self.duration_secs)
        } else {
            position
        }
    }
}

impl Default for PlaybackState {
    fn default() -> Self {
        PlaybackState::Stopped
    }
}

// ── Tauri-visible state (Send + Sync) ─────────────────────────────────────────

/// Instantaneous playback loudness for the ambient background. Written by
/// the audio thread as samples flow, read (with expiry) by `player_level`.
#[derive(Debug, Default)]
pub(super) struct LevelMeter {
    pub(super) value: f32,
    pub(super) updated: Option<std::time::Instant>,
}

pub struct AudioHandle {
    pub(super) tx: std::sync::mpsc::Sender<AudioCmd>,
    pub(super) status: Arc<Mutex<SharedStatus>>,
    pub(super) level: Arc<Mutex<LevelMeter>>,
}

pub type CoreState = Mutex<AudioHandle>;

// ── Audio thread ──────────────────────────────────────────────────────────────

pub(super) type AudioSource = Box<dyn rodio::Source + Send>;

/// Samples averaged per window before folding into the meter.
pub(super) const METER_WINDOW_SAMPLES: u32 = 2048;

/// Wraps any decoded source and taps its samples into a shared loudness
/// meter (RMS per window, fast attack / slow release). Pass-through for
/// everything the sink needs, so decoding behaviour is unchanged.
pub(super) struct MeteredSource {
    pub(super) inner: AudioSource,
    pub(super) meter: Arc<Mutex<LevelMeter>>,
    pub(super) sum_sq: f32,
    pub(super) count: u32,
}

impl MeteredSource {
    pub(super) fn new(inner: AudioSource, meter: Arc<Mutex<LevelMeter>>) -> Self {
        MeteredSource {
            inner,
            meter,
            sum_sq: 0.0,
            count: 0,
        }
    }

    pub(super) fn flush(&mut self) {
        if self.count == 0 {
            return;
        }
        let rms = (self.sum_sq / self.count as f32).sqrt();
        self.sum_sq = 0.0;
        self.count = 0;
        if let Ok(mut meter) = self.meter.lock() {
            let target = (rms * 3.0).clamp(0.0, 1.0);
            meter.value = (meter.value * 0.65 + target * 0.35).clamp(0.0, 1.0);
            meter.updated = Some(std::time::Instant::now());
        }
    }
}

impl Iterator for MeteredSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.inner.next()?;
        let sample = if sample.is_finite() { sample } else { 0.0 };
        self.sum_sq += sample * sample;
        self.count += 1;
        if self.count >= METER_WINDOW_SAMPLES {
            self.flush();
        }
        Some(sample)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl rodio::Source for MeteredSource {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.sum_sq = 0.0;
        self.count = 0;
        self.inner.try_seek(pos)
    }
}
