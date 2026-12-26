use super::*;
pub(super) fn track_label(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_owned()
}

pub(super) fn decode_track(path: &str) -> Result<(AudioSource, f64), String> {
    use rodio::Source;

    let file =
        File::open(path).map_err(|error| format!("Cannot open {}: {error}", track_label(path)))?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    // Streaming buffered decoder with 64KB read chunks instead of loading whole file into memory
    let buffered = BufReader::with_capacity(64 * 1024, file);

    // Some malformed media makes third-party demuxers panic while probing. Keep
    // the audio service alive and return an actionable error to the player UI.
    let native_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut builder = rodio::Decoder::builder()
            .with_data(buffered)
            .with_seekable(true)
            .with_gapless(true);
        if len > 0 {
            builder = builder.with_byte_len(len);
        }
        if !ext.is_empty() {
            builder = builder.with_hint(&ext);
        }
        builder.build()
    }));
    match native_result {
        Ok(Ok(decoder)) => {
            let duration_secs = decoder
                .total_duration()
                .map(|duration| duration.as_secs_f64())
                .unwrap_or(0.0);
            return Ok((Box::new(decoder), duration_secs));
        }
        Ok(Err(error)) => {
            let opus_error = error.to_string();
            return decode_opus_track(path).map_err(|fallback_error| {
                format!(
                    "Cannot decode {}: {opus_error}; Opus fallback: {fallback_error}",
                    track_label(path)
                )
            });
        }
        Err(_) => {
            return decode_opus_track(path).map_err(|fallback_error| {
                format!(
                    "Cannot decode {}: invalid audio; Opus fallback: {fallback_error}",
                    track_label(path)
                )
            });
        }
    }
}

/// Packet-by-packet Opus stream: decodes on demand as rodio pulls samples,
/// so playback starts instantly instead of after a full-file pre-decode.
/// The old fallback decoded the entire file into a `SamplesBuffer` up front,
/// which blocked `player_load` for seconds on long tracks and spiked memory.
pub(super) struct OpusStreamSource {
    pub(super) reader: opus_pure::OggOpusReader<BufReader<File>>,
    pub(super) decoder: opus_pure::OpusDecoder,
    pub(super) trim: opus_pure::Trim,
    pub(super) block: Vec<f32>,
    pub(super) pending: std::collections::VecDeque<f32>,
    pub(super) channels: usize,
    pub(super) duration: Duration,
    pub(super) path: PathBuf,
    pub(super) finished: bool,
}

impl OpusStreamSource {
    pub(super) fn open(path: &Path, duration_secs: f64) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| error.to_string())?;
        let reader = opus_pure::OggOpusReader::new(BufReader::with_capacity(64 * 1024, file))
            .map_err(|error| error.to_string())?;
        let head = reader.head().clone();
        let channels = usize::from(head.channel_count);
        if channels == 0 {
            return Err("the Opus stream declares zero channels".into());
        }
        let decoder = head.decoder(48_000).map_err(|error| error.to_string())?;
        let trim =
            opus_pure::Trim::new(&head, 48_000, channels).map_err(|error| error.to_string())?;
        let block = vec![0.0f32; opus_pure::MAX_PACKET_SAMPLES * channels];
        let duration = Duration::from_secs_f64(duration_secs.max(0.0)) + Duration::from_nanos(1);
        let mut source = OpusStreamSource {
            reader,
            decoder,
            trim,
            block,
            pending: std::collections::VecDeque::new(),
            channels,
            duration,
            path: path.to_path_buf(),
            finished: false,
        };
        // Validate eagerly: a stream with zero decodable audio must fail load
        // (preserving the old fallback's contract) rather than play silence.
        if !source.decode_next_packet() && source.pending.is_empty() {
            return Err("the Opus stream contains no playable audio".into());
        }
        Ok(source)
    }

    /// Decode one packet into `pending`. Returns false on end of stream.
    /// Corrupt packets are skipped so one bad frame cannot kill playback.
    pub(super) fn decode_next_packet(&mut self) -> bool {
        if self.finished {
            return false;
        }
        let packet = match self.reader.read_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) | Err(_) => {
                self.finished = true;
                return false;
            }
        };
        let decoded =
            match self
                .decoder
                .decode(&packet.data, opus_pure::MAX_PACKET_SAMPLES, &mut self.block)
            {
                Ok(decoded) => decoded,
                Err(_) => return true, // skip corrupt packet, stream continues
            };
        let end = decoded.saturating_mul(self.channels);
        if end <= self.block.len() {
            let kept = self.trim.keep(&packet, &self.block[..end]);
            self.pending.extend(kept.iter().copied());
        }
        true
    }
}

impl Iterator for OpusStreamSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(sample) = self.pending.pop_front() {
                return Some(sample);
            }
            if !self.decode_next_packet() {
                return self.pending.pop_front();
            }
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.pending.len(), None)
    }
}

impl rodio::Source for OpusStreamSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels as u16
    }

    fn sample_rate(&self) -> u32 {
        48_000
    }

    fn total_duration(&self) -> Option<Duration> {
        Some(self.duration)
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        use rodio::source::SeekError;
        let fail = |message: String| {
            SeekError::Other(Box::new(std::io::Error::new(
                std::io::ErrorKind::Other,
                message,
            )))
        };
        let target_frame = (pos.as_secs_f64() * 48_000.0).max(0.0) as u64;
        // Opus decoder state is sequential history: rebuild from the file head
        // and decode-and-discard forward to the target frame. `pending` keeps
        // every decoded sample, so after the loop it is trimmed down to the
        // overshoot tail past the target.
        let duration_secs = self.duration.as_secs_f64();
        let mut fresh = OpusStreamSource::open(&self.path.clone(), duration_secs).map_err(fail)?;
        let mut guard = 0usize;
        while fresh.trim.samples_emitted() < target_frame {
            if !fresh.decode_next_packet() {
                break; // end of stream: saturate
            }
            guard += 1;
            if guard > 1_000_000 {
                return Err(fail("seek did not converge".to_string()));
            }
        }
        let emitted = fresh.trim.samples_emitted();
        if emitted > target_frame {
            let keep_values = (emitted - target_frame) as usize * fresh.channels;
            let drop_values = fresh.pending.len().saturating_sub(keep_values);
            fresh.pending.drain(..drop_values);
        } else {
            // Seek at/past the end: nothing left to play.
            fresh.pending.clear();
            fresh.finished = true;
        }
        *self = fresh;
        Ok(())
    }
}

/// Duration without decoding: the last page's granule minus the pre-skip is
/// the playable length (RFC 7845 §4.4). Page-header IO only — milliseconds
/// even for long files, versus seconds for a full decode.
pub(super) fn opus_duration_secs(path: &Path) -> f64 {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(_) => return 0.0,
    };
    let mut reader = match opus_pure::OggOpusReader::new(BufReader::with_capacity(64 * 1024, file))
    {
        Ok(reader) => reader,
        Err(_) => return 0.0,
    };
    let pre_skip = u64::from(reader.head().pre_skip);
    let mut last_granule: Option<u64> = None;
    loop {
        match reader.read_packet() {
            Ok(Some(packet)) => {
                if packet.page_granule >= 0 {
                    last_granule = Some(packet.page_granule as u64);
                }
            }
            _ => break,
        }
    }
    match last_granule {
        Some(granule) => granule.saturating_sub(pre_skip) as f64 / 48_000.0,
        None => 0.0,
    }
}

pub(super) fn decode_opus_track(path: &str) -> Result<(AudioSource, f64), String> {
    let fs_path = Path::new(path);
    let duration_secs = opus_duration_secs(fs_path);
    let source = OpusStreamSource::open(fs_path, duration_secs)?;
    let duration_secs = if duration_secs > 0.0 {
        duration_secs
    } else {
        source.duration.as_secs_f64()
    };
    Ok((Box::new(source), duration_secs))
}

pub(super) fn audio_thread(
    rx: std::sync::mpsc::Receiver<AudioCmd>,
    status_arc: Arc<Mutex<SharedStatus>>,
    level_arc: Arc<Mutex<LevelMeter>>,
) {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    use rodio::{OutputStreamBuilder, Sink};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    // Keep the command worker alive even when the OS has no audio device.
    // Never fall back to an arbitrary physical output: follow the OS default.
    let mut stream: Option<rodio::OutputStream> = None;
    let (mut sink, _) = Sink::new();
    let mut output_name = None;
    #[cfg(target_os = "windows")]
    let mut output_device: Option<rodio::Device> = None;
    let failed = Arc::new(AtomicBool::new(false));
    let mut next_output_check = Instant::now();
    let mut wants_playback = false;
    let mut output_error: Option<String> = None;
    let mut volume: f32 = 1.0;
    let mut rate: f32 = 1.0;
    let mut current_path: Option<String> = None;
    let mut duration_secs: f64 = 0.0;
    let mut position_offset = Duration::ZERO;
    let mut held_position: Option<Duration> = None;
    let mut seek_serial = 0u64;

    loop {
        if Instant::now() >= next_output_check {
            next_output_check = Instant::now() + Duration::from_secs(1);
            let device = rodio::cpal::default_host().default_output_device();
            let name = device.as_ref().and_then(|device| {
                device
                    .name()
                    .ok()
                    .map(|name| format!("{name}:{:?}", device.default_output_config().ok()))
            });
            let route_changed = name != output_name;
            #[cfg(target_os = "windows")]
            #[allow(unreachable_patterns)]
            let route_changed = route_changed
                || match (device.as_ref(), output_device.as_ref()) {
                    (Some(current), Some(previous)) => {
                        match (current.as_inner(), previous.as_inner()) {
                            (
                                rodio::cpal::platform::DeviceInner::Wasapi(current),
                                rodio::cpal::platform::DeviceInner::Wasapi(previous),
                            ) => current != previous,
                            _ => false,
                        }
                    }
                    (None, None) => false,
                    _ => true,
                };
            let output_failed = failed.swap(false, Ordering::AcqRel);
            if stream.is_none() || route_changed || output_failed {
                // Freeze position during unplug/recovery. Rebuild only on a
                // routing change, never on the UI or the real-time callback.
                sink.pause();
                let position = held_position.unwrap_or(position_offset + sink.get_pos());
                let has_track = current_path.is_some()
                    && (held_position.is_some() || !sink.empty() || output_failed);
                if has_track {
                    held_position = Some(position);
                }
                stream.take();
                failed.store(false, Ordering::Release);
                let failure_flag = Arc::clone(&failed);
                let recovered = (|| -> Result<_, String> {
                    let device = device.clone().ok_or("No system audio output available")?;
                    let mut output = OutputStreamBuilder::from_device(device)
                        .map_err(|error| error.to_string())?
                        .with_error_callback(move |error| {
                            eprintln!("[audio-output] {error}");
                            failure_flag.store(true, Ordering::Release);
                        })
                        .open_stream_or_fallback()
                        .map_err(|error| error.to_string())?;
                    output.log_on_drop(false);
                    let next_sink = Sink::connect_new(output.mixer());
                    next_sink.pause();
                    if has_track {
                        let (mut source, _) = decode_track(current_path.as_deref().unwrap())?;
                        source
                            .try_seek(position)
                            .map_err(|error| error.to_string())?;
                        next_sink.append(MeteredSource::new(source, Arc::clone(&level_arc)));
                    }
                    next_sink.set_volume(volume);
                    next_sink.set_speed(rate);
                    if wants_playback {
                        next_sink.play();
                    }
                    Ok((output, next_sink))
                })();
                match recovered {
                    Ok((output, next_sink)) => {
                        sink.stop();
                        sink = next_sink;
                        stream = Some(output);
                        output_name = name;
                        #[cfg(target_os = "windows")]
                        {
                            output_device = device;
                        }
                        position_offset = if has_track { position } else { Duration::ZERO };
                        held_position = None;
                        output_error = None;
                    }
                    Err(error) => {
                        if output_error.as_ref() != Some(&error) {
                            eprintln!("[audio-output] {error}; retrying system output");
                        }
                        output_error = Some(error);
                    }
                }
            }
        }
        // Wake periodically so the UI receives a new position while audio plays.
        let command = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(command) => Some(command),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };

        if let Some(cmd) = command {
            match cmd {
                AudioCmd::Load {
                    path,
                    autoplay,
                    reply,
                } => {
                    let result = match stream
                        .as_ref()
                        .ok_or_else(|| {
                            output_error
                                .clone()
                                .unwrap_or_else(|| "System audio output unavailable".into())
                        })
                        .and_then(|output| decode_track(&path).map(|decoded| (output, decoded)))
                    {
                        Ok((output, (source, track_duration_secs))) => {
                            // Replace the sink only after decoding succeeds, so a bad file
                            // cannot interrupt the song that was already playing.
                            sink.stop();
                            let next_sink = Sink::connect_new(output.mixer());
                            next_sink.append(MeteredSource::new(source, Arc::clone(&level_arc)));
                            next_sink.set_volume(volume);
                            next_sink.set_speed(rate);
                            if autoplay {
                                next_sink.play();
                            } else {
                                next_sink.pause();
                            }
                            sink = next_sink;
                            current_path = Some(path);
                            duration_secs = track_duration_secs;
                            position_offset = Duration::ZERO;
                            seek_serial = seek_serial.wrapping_add(1);
                            held_position = None;
                            wants_playback = autoplay;
                            Ok(())
                        }
                        Err(error) => Err(error),
                    };
                    let _ = reply.send(result);
                }
                AudioCmd::Play => {
                    wants_playback = true;
                    if stream.is_some() {
                        sink.play();
                    }
                }
                AudioCmd::Pause => {
                    wants_playback = false;
                    sink.pause();
                }
                AudioCmd::Stop => {
                    sink.stop();
                    current_path = None;
                    wants_playback = false;
                    duration_secs = 0.0;
                    position_offset = Duration::ZERO;
                    held_position = None;
                }
                AudioCmd::Seek(secs) => {
                    if stream.is_some() {
                        if sink
                            .try_seek(Duration::from_secs_f64(secs.max(0.0)))
                            .is_ok()
                        {
                            position_offset = Duration::ZERO;
                            seek_serial = seek_serial.wrapping_add(1);
                        }
                    } else if held_position.is_some() && secs.is_finite() {
                        held_position = Some(Duration::from_secs_f64(secs.max(0.0)));
                        seek_serial = seek_serial.wrapping_add(1);
                    }
                }
                AudioCmd::Volume(v) => {
                    volume = v.clamp(0.0, 1.0);
                    sink.set_volume(volume);
                }
                AudioCmd::Rate(r) => {
                    rate = r.clamp(0.5, 2.0);
                    sink.set_speed(rate);
                }
            }
        }

        // Update shared status
        // A failed output can empty Rodio's sink before the next routing poll.
        // Keep the current track alive until recovery captures its position.
        let empty = held_position.is_none() && sink.empty() && !failed.load(Ordering::Acquire);
        let state = if empty || (current_path.is_none()) {
            PlaybackState::Stopped
        } else if stream.is_none() || sink.is_paused() {
            PlaybackState::Paused
        } else {
            PlaybackState::Playing
        };
        let pos = held_position
            .unwrap_or(position_offset + sink.get_pos())
            .as_secs_f64();
        let sampled_at = Instant::now();
        let pos = if duration_secs > 0.0 {
            pos.min(duration_secs)
        } else {
            pos
        };
        let ended = !empty
            && state == PlaybackState::Playing
            && pos >= duration_secs
            && duration_secs > 0.0;
        let ended = ended || (current_path.is_some() && empty);

        if let Ok(mut s) = status_arc.lock() {
            s.state = state;
            s.current_path = current_path.clone();
            s.position_secs = pos;
            s.sampled_at = Some(sampled_at);
            s.seek_serial = seek_serial;
            s.duration_secs = duration_secs;
            s.volume = volume;
            s.rate = rate;
            s.ended = ended;
        }
    }
}

// ── Tauri commands: playback ───────────────────────────────────────────────────

pub fn player_load(state: &CoreState, path: String, autoplay: bool) -> Result<(), String> {
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let tx = {
        let h = state.lock().map_err(|e| e.to_string())?;
        h.tx.clone()
    };

    tx.send(AudioCmd::Load {
        path,
        autoplay,
        reply: reply_tx,
    })
    .map_err(|_| "Audio service is unavailable".to_string())?;
    // Decoding a freshly downloaded YouTube Music m4a (tens of MB) plus the
    // symphonia probe can outlast 5s on a cold cache — don't report a failure
    // for a load that is still progressing.
    reply_rx
        .recv_timeout(Duration::from_secs(20))
        .map_err(|_| "Audio service did not confirm the track load".to_string())?
}

pub fn player_play(state: &CoreState) -> Result<(), String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    h.tx.send(AudioCmd::Play).map_err(|e| e.to_string())
}

pub fn player_pause(state: &CoreState) -> Result<(), String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    h.tx.send(AudioCmd::Pause).map_err(|e| e.to_string())
}

pub fn player_toggle(state: &CoreState) -> Result<String, String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    let s = h.status.lock().map_err(|e| e.to_string())?;
    let (cmd, next) = if s.state == PlaybackState::Playing {
        (AudioCmd::Pause, "paused")
    } else {
        (AudioCmd::Play, "playing")
    };
    drop(s);
    h.tx.send(cmd).map_err(|e| e.to_string())?;
    Ok(next.to_string())
}

pub fn player_stop(state: &CoreState) -> Result<(), String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    h.tx.send(AudioCmd::Stop).map_err(|e| e.to_string())
}

pub fn player_seek(state: &CoreState, secs: f64) -> Result<(), String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    h.tx.send(AudioCmd::Seek(secs)).map_err(|e| e.to_string())
}

pub fn player_volume(state: &CoreState, volume: f32) -> Result<(), String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    h.tx.send(AudioCmd::Volume(volume))
        .map_err(|e| e.to_string())
}

pub fn player_rate(state: &CoreState, rate: f32) -> Result<(), String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    h.tx.send(AudioCmd::Rate(rate)).map_err(|e| e.to_string())
}

pub fn player_status(state: &CoreState) -> Result<PlayerStatus, String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    let s = h.status.lock().map_err(|e| e.to_string())?;
    Ok(PlayerStatus {
        state: s.state,
        current_path: s.current_path.clone(),
        position_secs: s.position_at(std::time::Instant::now()),
        duration_secs: s.duration_secs,
        volume: s.volume,
        rate: s.rate,
        ended: s.ended,
        seek_serial: s.seek_serial,
    })
}

pub fn player_ended(state: &CoreState) -> Result<bool, String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    let s = h.status.lock().map_err(|e| e.to_string())?;
    Ok(s.ended)
}

/// Current playback loudness 0..1 for the ambient background. Stale
/// readings expire fast so the glow calms ~0.3s after pause/stop.

pub fn player_level(state: &CoreState) -> Result<f32, String> {
    let h = state.lock().map_err(|e| e.to_string())?;
    let meter = h.level.lock().map_err(|e| e.to_string())?;
    let age = meter
        .updated
        .map(|t| t.elapsed().as_secs_f32())
        .unwrap_or(10.0);
    Ok((meter.value * (-age * 9.0).exp()).clamp(0.0, 1.0))
}

/// Start the native audio service without a window or command bridge.
pub fn start_audio() -> CoreState {
    let (tx, rx) = std::sync::mpsc::channel();
    let status = Arc::new(Mutex::new(SharedStatus::default()));
    let level = Arc::new(Mutex::new(LevelMeter::default()));
    let (s, l) = (status.clone(), level.clone());
    std::thread::spawn(move || audio_thread(rx, s, l));
    Mutex::new(AudioHandle { tx, status, level })
}
