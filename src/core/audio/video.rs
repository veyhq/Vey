//! A visual video surface follows the song clock; it never owns audio or lyrics.
use crate::{services::Track, MainWindow};
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;
use std::time::Duration;
#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoSource {
    pub url: String,
    pub mime: String,
}

#[cfg(not(target_arch = "wasm32"))]
fn direct_video_id(track: &Track) -> Option<String> {
    track
        .clip_video_id
        .clone()
        .or_else(|| track.video_id.clone())
        .or_else(|| track.path.strip_prefix("yt://").map(str::to_owned))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn resolve(track: &Track, quality: &str) -> Result<Option<VideoSource>, String> {
    let cap = crate::native::video_quality_cap(quality);
    let video = if let Some(id) = track.clip_video_id.clone() {
        // A paired clip is authoritative; never replace a failed clip with a different match.
        crate::native::ytm_video_url_q(id, cap).await?
    } else {
        let direct = direct_video_id(track);
        let mut video = if let Some(id) = direct {
            crate::native::ytm_video_url_q(id, cap).await?
        } else {
            None
        };
        if video.is_none() {
            if let Some(clip) =
                crate::native::ytm_find_clip(track.title.clone(), track.artist.clone()).await?
            {
                video = crate::native::ytm_video_url_q(clip.video_id, cap).await?;
            }
        }
        video
    };
    Ok(video.map(|v| VideoSource {
        url: v.url,
        mime: v.mime_type,
    }))
}
fn track(w: &MainWindow) -> Track {
    Track {
        path: w.get_current_track_key().into(),
        title: w.get_current_title().into(),
        artist: w.get_current_artist().into(),
        video_id: (!w.get_current_video_id().is_empty()).then(|| w.get_current_video_id().into()),
        clip_video_id: (!w.get_current_clip_video_id().is_empty())
            .then(|| w.get_current_clip_video_id().into()),
        ..Default::default()
    }
}
fn key(w: &MainWindow) -> String {
    w.get_current_track_key().into()
}
fn video_request_key(w: &MainWindow) -> String {
    if w.get_current_clip_video_id().is_empty() && w.get_current_video_id().is_empty() {
        if w.get_current_local() {
            format!(
                "{}|{}|{}",
                key(w),
                w.get_current_title(),
                w.get_current_artist()
            )
        } else {
            String::new()
        }
    } else {
        key(w)
    }
}
fn state(w: &MainWindow, source: &str) -> serde_json::Value {
    if source.is_empty() {
        return serde_json::json!({"url":"","visible":false,"position":0,"playing":false,"rate":1,"trackKey":w.get_current_track_key().to_string()});
    }
    let size = w.window().size().to_logical(w.window().scale_factor());
    serde_json::json!({"url":source,"position":w.get_position(),"playing":w.get_player_state()=="playing",
        "rate":w.get_rate(),"visible":w.get_art_mode() == "clip" && (!cfg!(target_os = "android") || w.get_video_ready()) && !key(w).is_empty() && w.get_player_on_stage() && !w.get_page_moving() && w.get_player_reveal()>0.999 && w.get_dialog().is_empty() && !w.get_tools_visible() && !w.window().is_minimized(),
        "trackKey":w.get_current_track_key().to_string(),
        "bounds":{"x":w.get_video_x(),"y":w.get_video_y(),"width":w.get_video_width(),"height":w.get_video_height()},
        "windowWidth":size.width,"windowHeight":size.height})
}

/// Remember a resolved clip source in the bounded session cache so
/// toggling cover<->clip (and revisiting a track) never re-resolves.
#[cfg(not(target_arch = "wasm32"))]
fn cache_resolved(
    cache: &mut std::collections::HashMap<String, String>,
    order: &mut std::collections::VecDeque<String>,
    key: &str,
    url: &str,
) {
    if key.is_empty() || url.is_empty() {
        return;
    }
    if !cache.contains_key(key) {
        if cache.len() >= 32 {
            if let Some(oldest) = order.pop_front() {
                cache.remove(&oldest);
            }
        }
        order.push_back(key.to_string());
    }
    cache.insert(key.to_string(), url.to_string());
}

#[cfg(not(target_arch = "wasm32"))]
pub fn install(w: &MainWindow, runtime: std::sync::Arc<tokio::runtime::Runtime>) -> slint::Timer {
    let weak = w.as_weak();
    let timer = slint::Timer::default();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut requested = String::new();
    let mut last_state = String::new();
    let mut source = String::new();
    let mut surface_active = false;
    let mut pending: Option<tokio::task::JoinHandle<()>> = None;
    let mut last_fail: Option<std::time::Instant> = None;
    // Background clip warm-up while the player stage is visible in cover
    // mode: resolving (and, for ciphered videos, downloading) ahead of
    // the toggle makes switching to clip mode instant. Single-flight.
    let mut prefetch_for = String::new();
    let mut prefetch_source = String::new();
    let mut prefetch_inflight = String::new();
    let mut prefetch_pending: Option<tokio::task::JoinHandle<()>> = None;
    // Resolved sources remembered across cover<->clip toggles and track
    // revisits within the session, so re-showing a clip never re-resolves.
    let mut resolve_cache: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    let mut resolve_order: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut applied_quality = String::new();
    let mut surface = platform::Surface::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(32),
        move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let clip_mode = cfg!(target_os = "android") || w.get_art_mode() == "clip";
            let next = if clip_mode {
                video_request_key(&w)
            } else {
                String::new()
            };
            let quality = w.get_video_quality().to_string();
            if applied_quality.is_empty() {
                applied_quality = quality.clone();
            } else if quality != applied_quality {
                // Manual picker change: re-resolve the current clip at the
                // new cap right away (composite cache keys miss naturally).
                applied_quality = quality.clone();
                if let Some(task) = prefetch_pending.take() {
                    task.abort();
                }
                prefetch_inflight.clear();
                prefetch_for.clear();
                prefetch_source.clear();
                if let Some(task) = pending.take() {
                    task.abort();
                }
                if !requested.is_empty() && (!source.is_empty() || last_fail.is_none()) {
                    source.clear();
                    last_fail = None;
                    let tx = tx.clone();
                    let track = track(&w);
                    let redo_key = requested.clone();
                    let q = quality.clone();
                    pending = Some(runtime.spawn(async move {
                        let result = resolve(&track, &q).await;
                        let _ = tx.send((redo_key, result));
                    }));
                }
            }
            if next != requested {
                if let Some(task) = pending.take() {
                    task.abort();
                }
                requested = next.clone();
                last_fail = None;
                source.clear();
                #[cfg(target_os = "android")]
                {
                    w.set_video_available(false);
                    w.set_video_ready(false);
                }
                if surface_active {
                    w.set_video_frame(Default::default());
                }
                if !next.is_empty() {
                    let cache_key = format!("{next}|{quality}");
                    if let Some(cached) = resolve_cache.get(&cache_key) {
                        source = cached.clone();
                        #[cfg(target_os = "android")]
                        {
                            w.set_video_available(true);
                            w.set_video_ready(true);
                        }
                    } else if prefetch_for == next && !prefetch_source.is_empty() {
                        // Warmed while the stage was visible; show it now.
                        source = std::mem::take(&mut prefetch_source);
                    } else if prefetch_inflight == next {
                        // Warm-up for this exact track is already running;
                        // its result is adopted in the receive loop below.
                    } else {
                        let tx = tx.clone();
                        let track = track(&w);
                        let q = quality.clone();
                        pending = Some(runtime.spawn(async move {
                            let result = resolve(&track, &q).await;
                            let _ = tx.send((next, result));
                        }));
                    }
                }
            }
            for (key, result) in rx.try_iter() {
                if let Some(pk) = key.strip_prefix("prefetch:") {
                    if pk == prefetch_inflight.as_str() {
                        let pk_owned = pk.to_string();
                        prefetch_pending = None;
                        prefetch_inflight.clear();
                        prefetch_for = pk_owned.clone();
                        prefetch_source = match result {
                            Ok(Some(video)) => video.url,
                            _ => String::new(),
                        };
                        cache_resolved(
                            &mut resolve_cache,
                            &mut resolve_order,
                            &format!("{pk_owned}|{quality}"),
                            &prefetch_source.clone(),
                        );
                        if pk_owned == requested && source.is_empty() {
                            if prefetch_source.is_empty() {
                                // Warm-up found nothing; the timed retry
                                // below takes over from here.
                                last_fail = Some(std::time::Instant::now());
                            } else {
                                source = std::mem::take(&mut prefetch_source);
                                last_fail = None;
                            }
                        }
                    }
                    continue;
                }
                if key == requested {
                    pending = None;
                    match result {
                        Ok(Some(video)) => {
                            source = video.url;
                            cache_resolved(
                                &mut resolve_cache,
                                &mut resolve_order,
                                &format!("{}|{}", requested.clone(), quality),
                                &source.clone(),
                            );
                            last_fail = None;
                            #[cfg(target_os = "android")]
                            w.set_video_available(true);
                            #[cfg(target_os = "android")]
                            w.set_video_ready(true);
                        }
                        Ok(None) | Err(_) => {
                            // Resolution is best-effort and can fail
                            // transiently; retry on a timer below instead
                            // of staying cover-only until the track changes.
                            last_fail = Some(std::time::Instant::now());
                            #[cfg(target_os = "android")]
                            {
                                w.set_video_available(false);
                                w.set_video_ready(false);
                            }
                        }
                    }
                }
            }
            if !requested.is_empty()
                && source.is_empty()
                && pending.is_none()
                && last_fail.is_some_and(|at| at.elapsed() >= Duration::from_secs(5))
            {
                last_fail = None;
                let tx = tx.clone();
                let track = track(&w);
                let retry_key = requested.clone();
                let q = quality.clone();
                pending = Some(runtime.spawn(async move {
                    let result = resolve(&track, &q).await;
                    let _ = tx.send((retry_key, result));
                }));
            }
            if !clip_mode {
                // Resolve the clip in the background as soon as a track is
                // loaded/playing (or the player stage is on screen):
                // toggling to clip mode then shows video immediately
                // instead of waiting out a resolve + download.
                let want = if w.get_player_on_stage()
                    || (!w.get_current_track_key().is_empty() && w.get_player_state() != "stopped")
                {
                    video_request_key(&w)
                } else {
                    String::new()
                };
                if !want.is_empty()
                    && want != prefetch_for
                    && want != prefetch_inflight
                    && !resolve_cache.contains_key(&format!("{want}|{quality}"))
                {
                    if let Some(task) = prefetch_pending.take() {
                        task.abort();
                    }
                    prefetch_inflight = want.clone();
                    prefetch_source.clear();
                    let tx = tx.clone();
                    let track = track(&w);
                    let q = quality.clone();
                    prefetch_pending = Some(runtime.spawn(async move {
                        let result = resolve(&track, &q).await;
                        let _ = tx.send((format!("prefetch:{want}"), result));
                    }));
                }
            }
            if source.is_empty() || w.get_art_mode() != "clip" {
                if surface_active {
                    surface.update(&w, serde_json::json!({"url":"","visible":false}));
                    surface_active = false;
                    last_state.clear();
                }
                return;
            }
            surface_active = true;
            let next = state(&w, &source);
            let encoded = next.to_string();
            if encoded != last_state || next["visible"].as_bool().unwrap_or(false) {
                surface.update(&w, next);
                last_state = encoded;
            }
        },
    );
    timer
}

/// Embed an already-resolved visual source using the song clock and art-slot bounds.
/// Dropping the timer releases the native surface and decoder.
#[cfg(not(target_arch = "wasm32"))]
pub fn install_source(w: &MainWindow, source: VideoSource) -> slint::Timer {
    let weak = w.as_weak();
    let timer = slint::Timer::default();
    let mut surface = platform::Surface::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(32),
        move || {
            if let Some(w) = weak.upgrade() {
                surface.update(&w, state(&w, &source.url));
            }
        },
    );
    timer
}

#[cfg(target_arch = "wasm32")]
pub fn install(w: &MainWindow) -> slint::Timer {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen(module = "/web/video-surface.js")]
    extern "C" {
        #[wasm_bindgen(js_name=updateVideoSurface)]
        fn update(json: &str) -> bool;
    }
    let weak = w.as_weak();
    let timer = slint::Timer::default();
    let source = Rc::new(RefCell::new(String::new()));
    let generation = Rc::new(std::cell::Cell::new(0u64));
    let mut requested = String::new();
    let mut last_state = String::new();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(32),
        move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let next = video_request_key(&w);
            if next != requested {
                requested = next.clone();
                source.borrow_mut().clear();
                generation.set(generation.get() + 1);
                if !next.is_empty() {
                    let shared = source.clone();
                    let version = generation.clone();
                    let epoch = version.get();
                    let track = track(&w);
                    wasm_bindgen_futures::spawn_local(async move {
                        let origin = web_sys::window()
                            .and_then(|w| w.location().origin().ok())
                            .unwrap_or_default();
                        if let Ok(response) = reqwest::Client::new()
                            .post(format!("{origin}/api/video"))
                            .json(&track)
                            .send()
                            .await
                        {
                            if response.status().is_success() {
                                if let Ok(Some(video)) =
                                    response.json::<Option<VideoSource>>().await
                                {
                                    if version.get() == epoch {
                                        *shared.borrow_mut() = video.url;
                                    }
                                }
                            }
                        }
                    });
                }
            }
            let next = state(&w, &source.borrow()).to_string();
            if next != last_state {
                update(&next);
                last_state = next;
            }
        },
    );
    timer
}

#[cfg(target_os = "android")]
mod platform {
    use super::*;
    #[derive(Default)]
    pub struct Surface;
    impl Surface {
        pub fn update(&mut self, w: &MainWindow, mut state: serde_json::Value) {
            let scale = w.window().scale_factor() as f64;
            for k in ["x", "y", "width", "height"] {
                state["bounds"][k] = (state["bounds"][k].as_f64().unwrap_or(0.) * scale).into();
            }
            let _ = crate::android::bridge_call("video", &state.to_string());
        }
    }
}

#[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
#[path = "video_linux.rs"]
mod platform;

#[cfg(test)]
mod tests {
    use super::direct_video_id;
    use crate::services::Track;

    #[test]
    fn paired_clip_id_is_preferred_without_replacing_audio_identity() {
        let track = Track {
            path: "yt://audio-id".into(),
            video_id: Some("audio-id".into()),
            clip_video_id: Some("paired-video-id".into()),
            ..Default::default()
        };

        assert_eq!(direct_video_id(&track).as_deref(), Some("paired-video-id"));
        assert_eq!(track.video_id.as_deref(), Some("audio-id"));
    }

    #[test]
    fn video_id_then_youtube_path_are_fallbacks_for_missing_paired_clip() {
        let by_video_id = Track {
            video_id: Some("audio-video-id".into()),
            ..Default::default()
        };
        assert_eq!(
            direct_video_id(&by_video_id).as_deref(),
            Some("audio-video-id")
        );

        let by_path = Track {
            path: "yt://path-video-id".into(),
            ..Default::default()
        };
        assert_eq!(direct_video_id(&by_path).as_deref(), Some("path-video-id"));
    }
}

// The FFmpeg adapter is portable Rust; type-check its UI contract in Windows tests too.
#[cfg(all(test, target_os = "windows"))]
#[allow(dead_code)]
#[path = "video_linux.rs"]
mod linux_compile_contract;
