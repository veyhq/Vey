//! Desktop FFmpeg frame adapter, with artwork fallback when decoding is unavailable.
use super::*;
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

/// How long a failed source stays suppressed before a retry is allowed.
/// Position updates keep re-triggering the spawn branch while seeking,
/// so without this a dead URL would respawn ffmpeg every tick.
const FAILURE_BACKOFF: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Surface {
    process: Option<Child>,
    frames: Option<mpsc::Receiver<Vec<u8>>>,
    stderr: Option<mpsc::Receiver<String>>,
    url: String,
    position: f64,
    at: Option<std::time::Instant>,
    playing: bool,
    rate: f64,
    failed_url: String,
    failed_at: Option<std::time::Instant>,
    got_frame: bool,
    /// Local-file growth tracking for streamed SABR clips: ffmpeg may exit
    /// with no frame simply because the seek target has not downloaded
    /// yet. While the file (without its `.done` marker) is still growing,
    /// respawn on a short timer instead of marking the source failed.
    spawn_size: u64,
    last_size: u64,
    last_growth: Option<std::time::Instant>,
    retry_at: Option<std::time::Instant>,
}

fn local_size(url: &str) -> u64 {
    std::fs::metadata(url).map(|m| m.len()).unwrap_or(0)
}

fn download_complete(url: &str) -> bool {
    // Plain HTTP sources and static local files have no `.done` sibling;
    // only the streamed-clip cache writes one. `local_size == 0` for URLs
    // keeps those on the ordinary failure path below.
    local_size(url) > 0 && std::path::Path::new(&format!("{url}.done")).exists()
}
impl Surface {
    fn stop(&mut self) {
        if let Some(mut child) = self.process.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.frames = None;
        self.stderr = None;
        self.got_frame = false;
        self.retry_at = None;
    }

    /// If ffmpeg died before producing a single frame (403, decode
    /// error, missing muxer...), remember the source as failed for the
    /// backoff window and tell the user instead of spinning silently.
    /// A clean EOF after frames were delivered just clears the process;
    /// the next position drift respawns it.
    fn poll_exit(&mut self, w: &MainWindow) {
        let exited = match self.process.as_mut() {
            Some(child) => child.try_wait().is_ok_and(|s| s.is_some()),
            None => false,
        };
        if !exited {
            return;
        }
        let had_frame = self.got_frame;
        let tail = self
            .stderr
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
            .unwrap_or_default();
        self.stop();
        if had_frame {
            return;
        }
        // Streamed local clip whose download is still catching up with the
        // seek position: not a failure, just respawn shortly and let the
        // next attempt seek into the now-larger file.
        let cur_size = local_size(&self.url);
        let still_downloading = cur_size > 0
            && !download_complete(&self.url)
            && (cur_size > self.spawn_size
                || self
                    .last_growth
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(2)));
        if still_downloading {
            self.retry_at = Some(std::time::Instant::now() + Duration::from_millis(400));
            return;
        }
        self.failed_url.clone_from(&self.url);
        self.failed_at = Some(std::time::Instant::now());
        let reason = tail
            .lines()
            .filter(|l| !l.trim().is_empty())
            .last()
            .unwrap_or("ffmpeg завершився без кадру")
            .trim();
        let reason: String = reason.chars().take(140).collect();
        w.set_status(format!("Не вдалося відтворити кліп: {reason}").into());
        w.set_video_frame(Default::default());
        w.set_video_ready(false);
    }

    pub fn update(&mut self, w: &MainWindow, state: serde_json::Value) {
        let url = state["url"].as_str().unwrap_or("");
        let visible = state["visible"].as_bool().unwrap_or(false) && !url.is_empty();
        let playing = state["playing"].as_bool().unwrap_or(false);
        let position = state["position"].as_f64().unwrap_or(0.);
        let rate = state["rate"].as_f64().unwrap_or(1.).clamp(0.25, 4.);
        let predicted = self.position
            + if self.playing {
                self.at
                    .map(|at| at.elapsed().as_secs_f64() * self.rate)
                    .unwrap_or(0.)
            } else {
                0.
            };
        if !visible {
            self.stop();
            self.url.clear();
            w.set_video_frame(Default::default());
            w.set_video_ready(false);
            return;
        }
        self.poll_exit(w);
        let cur_size = local_size(url);
        if cur_size > self.last_size {
            self.last_size = cur_size;
            self.last_growth = Some(std::time::Instant::now());
        }
        if !self.failed_url.is_empty() && self.url != self.failed_url {
            self.failed_url.clear();
            self.failed_at = None;
        }
        let retry_due = self.process.is_none()
            && url == self.url
            && self
                .retry_at
                .is_some_and(|at| std::time::Instant::now() >= at);
        if url != self.url
            || playing != self.playing
            || (rate - self.rate).abs() > 0.001
            || (position - predicted).abs() > 0.3
            || retry_due
        {
            self.stop();
            w.set_video_ready(false);
            w.set_video_frame(Default::default());
            self.url = url.into();
            self.last_size = local_size(url);
            self.last_growth = None;
            self.position = position;
            self.at = Some(std::time::Instant::now());
            self.playing = playing;
            self.rate = rate;
            if self.failed_url == url {
                match self.failed_at {
                    Some(at) if at.elapsed() < FAILURE_BACKOFF => return,
                    _ => {
                        self.failed_url.clear();
                        self.failed_at = None;
                    }
                }
            }
            let mut cmd = Command::new("ffmpeg");
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            cmd.args(["-v","error","-nostdin","-readrate",&rate.to_string(),"-ss",&position.to_string(),"-i",url,"-an","-vf",&format!("setpts=PTS/{rate},scale=480:270:force_original_aspect_ratio=decrease,pad=480:270:(ow-iw)/2:(oh-ih)/2"),"-r","24"]);
            if !playing {
                cmd.args(["-frames:v", "1"]);
            }
            match cmd
                .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(mut child) => {
                    let Some(mut output) = child.stdout.take() else {
                        let _ = child.kill();
                        let _ = child.wait();
                        self.failed_url = url.into();
                        self.failed_at = Some(std::time::Instant::now());
                        w.set_video_frame(Default::default());
                        w.set_video_ready(false);
                        return;
                    };
                    let (tx, rx) = mpsc::sync_channel(2);
                    std::thread::spawn(move || loop {
                        let mut bytes = vec![0; 480 * 270 * 4];
                        if output.read_exact(&mut bytes).is_err() || tx.send(bytes).is_err() {
                            break;
                        }
                    });
                    let (err_tx, err_rx) = mpsc::channel();
                    if let Some(mut errpipe) = child.stderr.take() {
                        std::thread::spawn(move || {
                            let mut text = String::new();
                            let mut chunk = [0u8; 4096];
                            loop {
                                match errpipe.read(&mut chunk) {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => {
                                        text.push_str(&String::from_utf8_lossy(&chunk[..n]));
                                        if text.len() > 8192 {
                                            text.drain(..text.len() - 4096);
                                        }
                                    }
                                }
                            }
                            let _ = err_tx.send(text);
                        });
                    }
                    self.stderr = Some(err_rx);
                    self.frames = Some(rx);
                    self.spawn_size = local_size(url);
                    self.process = Some(child);
                }
                Err(_) => {
                    self.failed_url = url.into();
                    self.failed_at = Some(std::time::Instant::now());
                    w.set_video_frame(Default::default());
                    w.set_video_ready(false);
                    w.set_status("Для перегляду кліпів потрібен FFmpeg у PATH".into());
                }
            }
        }
        let mut delivered = false;
        if let Some(rx) = &self.frames {
            if let Some(bytes) = rx.try_iter().last() {
                w.set_video_frame(slint::Image::from_rgba8(
                    slint::SharedPixelBuffer::clone_from_slice(&bytes, 480, 270),
                ));
                w.set_video_ready(true);
                w.set_video_muted(true);
                w.set_video_position(position as f32);
                delivered = true;
            }
        }
        if delivered {
            self.got_frame = true;
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        self.stop();
    }
}
