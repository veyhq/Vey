//! Shared bridge for the upstream Braccato iframe and Windows WebView.
//! Rust owns playback, authentication, provider requests and canonical documents.
use crate::*;
use serde::Deserialize;
use slint::{ComponentHandle, Model, ModelRc};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(crate) enum Message {
    Ready,
    Navigation { view: String, section: String },
    Ambient { pixels: String },
    Seek { seconds: f64 },
    Error { message: String },
    Edit { text: String },
    Diagnostics { data: serde_json::Value },
}

#[derive(Default)]
#[allow(dead_code)]
pub(crate) struct Bridge {
    /// True when the host paints the ambient surface itself. The browser lets
    /// the widget render it and send the frames back; native targets already
    /// own the surface, so a second producer overwrites it with different
    /// pixels and the whole app background blinks.
    ambient_owned_by_host: bool,
    ambient_art: Option<slint::Image>,
    ambient_at: Option<web_time::Instant>,
    ambient_time: f64,
    ambient_pending_at: Option<web_time::Instant>,
    ambient_transition_until: Option<web_time::Instant>,
    ambient_reduced: Option<bool>,
    ambient_sequence: u64,
    ambient_source: String,
    ambient_options: String,
    model: ModelRc<LyricRow>,
    source: slint::SharedString,
    document: String,
    last_document: String,
    last_state: String,
    last_editor: slint::SharedString,
    last_mode: bool,
}

fn same_artwork(a: &slint::Image, b: &slint::Image) -> bool {
    // Slint's empty Image variant is not equal to another empty Image.
    // Treat missing covers as one stable source instead of uploading at 30 fps.
    let empty = |image: &slint::Image| image.size().width == 0 || image.size().height == 0;
    (empty(a) && empty(b)) || a == b
}

// Invert the shared cubic-bezier(.2,0,0,1). The camera's actual
// on-screen displacement is authoritative, including interrupted movement.
fn camera_time_fraction(displacement: f32) -> f32 {
    let fraction = displacement.clamp(0., 1.);
    if fraction == 0. || fraction == 1. {
        return fraction;
    }
    let (mut low, mut high) = (0., 1.);
    for _ in 0..18 {
        let t = (low + high) * 0.5;
        let y = 3. * (1. - t) * t * t + t * t * t;
        if y < fraction {
            low = t;
        } else {
            high = t;
        }
    }
    let t = (low + high) * 0.5;
    3. * (1. - t) * (1. - t) * t * 0.2 + t * t * t
}

fn camera_elapsed(w: &MainWindow) -> f32 {
    let dx = w.get_camera_end_x() - w.get_camera_start_x();
    let dy = w.get_camera_end_y() - w.get_camera_start_y();
    let fraction = if dx.abs() >= dy.abs() && dx.abs() > 0.0001 {
        (1. - w.get_player_motion_x() / w.get_stage_width().max(1.) - w.get_camera_start_x()) / dx
    } else if dy.abs() > 0.0001 {
        (-1. - w.get_player_motion_y() / w.get_stage_height().max(1.) - w.get_camera_start_y()) / dy
    } else {
        1.
    };
    camera_time_fraction(fraction) * w.get_camera_duration() as f32
}

impl Bridge {
    /// Bridge for hosts that render the ambient surface themselves. The
    /// widget is neither asked for ambient frames nor allowed to overwrite
    /// the host's surface.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn host_owned_ambient() -> Self {
        Self {
            ambient_owned_by_host: true,
            ..Default::default()
        }
    }

    pub(crate) fn state(&mut self, w: &MainWindow) -> serde_json::Value {
        let model = w.get_lyric_lines();
        let source = w.get_lyrics_document();
        if self.model != model || self.source != source {
            self.model = model.clone();
            self.source = source.clone();
            self.document = if !source.is_empty() {
                source.to_string()
            } else {
                // Fixture/fallback callers also get the original renderer.
                let lyrics = (0..model.row_count())
                    .filter_map(|i| model.row_data(i))
                    .map(|row| {
                        let parts = (0..row.words.row_count())
                            .filter_map(|i| row.words.row_data(i))
                            .map(|p| braccato::types::LyricPart {
                                words: p.text.to_string(),
                                start_time_ms: p.start_ms as i64,
                                duration_ms: (p.end_ms as i64 - p.start_ms as i64).max(0),
                                is_background: p.background,
                                explicit: p.explicit,
                            })
                            .collect::<Vec<_>>();
                        let romanization = (0..row.roman_words.row_count())
                            .filter_map(|i| row.roman_words.row_data(i))
                            .map(|p| braccato::types::LyricPart {
                                words: p.text.to_string(),
                                start_time_ms: p.start_ms as i64,
                                duration_ms: (p.end_ms as i64 - p.start_ms as i64).max(0),
                                ..Default::default()
                            })
                            .collect::<Vec<_>>();
                        braccato::types::Lyric {
                            words: row.text.to_string(),
                            start_time_ms: row.start_ms as i64,
                            duration_ms: (row.end_ms as i64 - row.start_ms as i64).max(0),
                            parts: (!parts.is_empty()).then_some(parts),
                            is_instrumental: row.instrumental,
                            agent: (!row.agent.is_empty()).then(|| row.agent.to_string()),
                            translations: (!row.translation.is_empty()).then(|| {
                                std::collections::HashMap::from([(
                                    "translation".into(),
                                    row.translation.to_string(),
                                )])
                            }),
                            romanization: (!row.romanization.is_empty())
                                .then(|| row.romanization.to_string()),
                            timed_romanization: (!romanization.is_empty()).then_some(romanization),
                            ..Default::default()
                        }
                    })
                    .collect::<Vec<_>>();
                serde_json::json!({"lyrics":lyrics,"options":{"songwriters":w.get_lyrics_credits().split(" · ").filter(|s|!s.is_empty()).collect::<Vec<_>>()}}).to_string()
            };
        }
        let size = w.window().size().to_logical(w.window().scale_factor());
        let editing = w.get_dialog() == "paste";
        let visible = !w.window().is_minimized() && (editing || w.get_lyrics_surface_visible());
        let mut state = serde_json::json!({
            "language":w.global::<crate::I18n>().get_language().to_string(),
            "visible": visible, "position": if visible && !editing { w.get_position() } else { 0. },
            "showCredits": false,
            "mode":if editing {"editor"} else {"lyrics"},
            "playing": visible && !editing && w.get_player_state() == "playing", "rate": w.get_rate(),
            "offset": w.get_lyrics_offset(), "stage": w.get_lyrics_stage(),
            "richsyncOffset": w.get_lyrics_richsync_offset_ms(),
            "lineOffset": w.get_lyrics_line_offset_ms(),
            "timed": w.get_lyrics_timed(), "passive": w.get_lyrics_passive_scroll(),
            "reduced": w.get_lyrics_reduced_motion(), "mobile": w.get_mobile(),
            "size": w.get_lyric_size_effective(),
            "secondaryGap": w.get_lyrics_secondary_gap().clamp(0., 1.5),
            "customTheme": w.get_lyric_theme_applied().to_string(),
            "fontFamily": w.get_lyric_style().family.to_string(),
            "scrollRatio":w.get_lyrics_scroll_ratio(), "lookahead":if w.get_lyric_scroll_motion() == "step" { 0 } else { w.get_lyrics_lookahead_ms() },
            "scrollOffset":w.get_lyrics_scroll_offset_ms(), "endingThreshold":w.get_lyrics_ending_threshold_ms(),
            "scrollDuration":w.get_lyrics_scroll_effective_ms(), "passiveSeconds":w.get_lyrics_passive_seconds(),
            "disableRichsync":w.get_lyrics_disable_richsync(),
            "bounds":if editing {
                serde_json::json!({"x":w.get_lyrics_editor_x(),"y":w.get_lyrics_editor_y(),"width":w.get_lyrics_editor_width(),"height":w.get_lyrics_editor_height()})
            } else { serde_json::json!({"x":w.get_lyrics_widget_x(),"y":w.get_lyrics_widget_y(),"width":w.get_lyrics_widget_width(),"height":w.get_lyrics_widget_height()}) },
            "windowWidth":size.width,"windowHeight":size.height,
            "presentationOpacity": if editing {1.} else {w.get_player_reveal()},
            "grouped":true,
            "stageBounds":if editing {
                serde_json::json!({"x":0,"y":0,"width":size.width,"height":size.height,"radius":0})
            } else {
                serde_json::json!({"x":w.get_stage_x(),"y":w.get_stage_y(),"width":w.get_stage_width(),"height":w.get_stage_height(),"radius":w.get_stage_radius()})
            },
            "presentationX": if editing {0.} else {w.get_player_motion_x()},
            "presentationY": if editing {0.} else {w.get_player_motion_y()},
            "overlay": serde_json::Value::Null
        });
        state["navigation"] = serde_json::json!({"view":w.get_active_view().to_string(),
            "section":if w.get_active_view() == "settings" { w.get_settings_section().to_string() } else { String::new() }});
        let now = web_time::Instant::now();
        if !editing && w.get_camera_travelling() && w.get_page_motion() == "slide" {
            state["camera"] = serde_json::json!({
                "epoch":w.get_camera_epoch(), "elapsed":camera_elapsed(w),
                "duration":w.get_camera_duration(),
                "fromX":w.get_camera_start_x(),"fromY":w.get_camera_start_y(),
                "toX":w.get_camera_end_x(),"toY":w.get_camera_end_y(),
                "width":w.get_stage_width(),"height":w.get_stage_height(),
                "blur":w.get_navigation_blur()
            });
        } else {
            state["camera"] = serde_json::Value::Null;
        }
        // A host that owns the ambient surface must not ask the widget for
        // frames: the widget's GPU render and the host's own renderer would
        // both drive the same surface and make the background blink.
        if !self.ambient_owned_by_host {
            let art = w.get_current_art();
            let changed = self
                .ambient_art
                .as_ref()
                .is_none_or(|previous| !same_artwork(previous, &art));
            let elapsed = self
                .ambient_at
                .map(|at| now.duration_since(at).as_secs_f64())
                .unwrap_or(0.);
            let reduced_ambient = w.get_lyrics_reduced_motion() || !w.get_ambient_motion_enabled();
            let animate =
                w.get_player_state() == "playing" && !reduced_ambient && w.get_kawarp_warp() > 0.;
            let options = serde_json::json!({"warpIntensity":w.get_kawarp_warp(),"blurPasses":w.get_kawarp_blur().round(),"saturation":w.get_kawarp_saturation(),"dithering":w.get_kawarp_dithering(),"dimBright":w.get_kawarp_dim()});
            let options_key = options.to_string();
            let options_changed = options_key != self.ambient_options;
            let motion_changed = self.ambient_reduced != Some(reduced_ambient);
            if reduced_ambient {
                self.ambient_transition_until = None;
            }
            let morphing = self
                .ambient_transition_until
                .is_some_and(|until| now < until);
            // Decorative GPU readback/IPC yields bandwidth to foreground slides.
            // Keep the warp clock continuous; restore normal cadence when settled.
            let ambient_interval = if w.get_page_moving() { 0.06 } else { 0.03 };
            if !w.window().is_minimized()
                && w.get_color_mode() != "static"
                && w.get_ambient_opacity() > 0.001
                && (changed
                    || motion_changed
                    || options_changed
                    || ((animate || morphing) && elapsed >= ambient_interval))
                && self
                    .ambient_pending_at
                    .is_none_or(|at| now.duration_since(at).as_millis() >= 500)
            {
                self.ambient_pending_at = Some(now);
                self.ambient_reduced = Some(reduced_ambient);
                self.ambient_options = options_key;
                self.ambient_time += if animate { elapsed.min(0.2) * 0.24 } else { 0. };
                self.ambient_at = Some(now);
                // Paused morphs share a frozen warp clock. A request sequence keeps
                // JSON deduplication from dropping their subsequent color frames.
                self.ambient_sequence = self.ambient_sequence.wrapping_add(1);
                let mut ambient = serde_json::json!({"time": self.ambient_time, "animate": animate, "reduced":reduced_ambient,"duration":w.global::<crate::Motion>().get_palette(),"frame":self.ambient_sequence,"options":options});
                if changed {
                    use base64::Engine;
                    let source = art
                        .to_rgba8()
                        .and_then(|buffer| {
                            image::RgbaImage::from_raw(
                                buffer.width(),
                                buffer.height(),
                                buffer.as_bytes().to_vec(),
                            )
                        })
                        .map(|image| {
                            let thumb = image::imageops::resize(
                                &image,
                                64,
                                64,
                                image::imageops::FilterType::Triangle,
                            );
                            base64::engine::general_purpose::STANDARD.encode(thumb.as_raw())
                        })
                        .unwrap_or_default();
                    if source != self.ambient_source
                        && self.ambient_art.is_some()
                        && !reduced_ambient
                    {
                        // Finish genuine palette changes even after pausing. New
                        // handles for identical artwork must not restart the tail.
                        self.ambient_transition_until =
                            Some(now + std::time::Duration::from_millis(2600));
                    }
                    self.ambient_source = source.clone();
                    ambient["source"] = source.into();
                    self.ambient_art = Some(art);
                }
                state["ambient"] = ambient;
            }
        }
        if self.document != self.last_document {
            state["document"] = self.document.clone().into();
            self.last_document = self.document.clone();
        }
        if editing && (self.last_editor != w.get_lyrics_paste() || !self.last_mode) {
            self.last_editor = w.get_lyrics_paste();
            state["editorText"] = self.last_editor.to_string().into();
        }
        self.last_mode = editing;
        state
    }
}

/// The browser renders the ambient inside the widget and sends the frames
/// back. Native hosts already own that surface, so their widget frames are
/// dropped: two producers would make the whole background blink.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn ambient_frame_accepted(message: &Message) -> bool {
    !matches!(message, Message::Ambient { .. })
}

pub(crate) fn handle(w: &MainWindow, message: Message) {
    match message {
        Message::Navigation { view, section }
            if matches!(
                view.as_str(),
                "home"
                    | "explore"
                    | "library"
                    | "liked"
                    | "playlist"
                    | "queue"
                    | "search"
                    | "settings"
                    | "lyrics"
            ) && matches!(
                section.as_str(),
                "" | "audio"
                    | "library"
                    | "lyrics"
                    | "data"
                    | "appearance"
                    | "language"
                    | "account"
                    | "about"
            ) =>
        {
            if !w.get_dialog().is_empty() {
                w.set_dialog("".into());
            }
            if w.get_active_view().as_str() != view {
                w.invoke_navigate(view.clone().into());
            }
            if view == "settings" {
                w.invoke_open_settings(section.into());
            }
        }
        Message::Ambient { pixels } if pixels.len() == 256 * 144 * 4 / 3 * 4 => {
            use base64::Engine;
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(pixels) {
                if bytes.len() == 256 * 144 * 4 {
                    w.set_ambient_frame(slint::Image::from_rgba8(slint::SharedPixelBuffer::<
                        slint::Rgba8Pixel,
                    >::clone_from_slice(
                        &bytes, 256, 144
                    )));
                }
            }
        }
        Message::Seek { seconds } if seconds.is_finite() && seconds >= 0. => {
            w.invoke_seek_to((seconds * 1000.).clamp(0., i32::MAX as f64) as i32);
        }
        Message::Error { message } => w.set_status(
            format!(
                "Braccato: {}",
                message.chars().take(1000).collect::<String>()
            )
            .into(),
        ),
        Message::Edit { text } if w.get_dialog() == "paste" && text.len() <= 2_000_000 => {
            w.set_lyrics_paste(text.into())
        }
        Message::Diagnostics { data } => {
            let _ = data;
        }
        _ => {}
    }
}

#[cfg(target_os = "windows")]
pub fn install(w: &MainWindow) -> Option<slint::Timer> {
    Some(crate::lyrics_webview::install(w))
}

#[cfg(target_arch = "wasm32")]
pub fn install(w: &MainWindow) -> Option<slint::Timer> {
    use std::{cell::RefCell, rc::Rc, time::Duration};
    use wasm_bindgen::prelude::*;
    w.set_lyrics_web_required(true);
    #[wasm_bindgen(module = "/web/bridge.js")]
    extern "C" {
        #[wasm_bindgen(js_name=updateBraccato)]
        fn update_braccato(state: &str) -> bool;
        #[wasm_bindgen(js_name=drainBraccatoMessages)]
        fn drain_braccato_messages() -> String;
        #[wasm_bindgen(js_name=resetBraccato)]
        fn reset_braccato();
    }
    let weak = w.as_weak();
    let owner: Rc<RefCell<Option<slint::Timer>>> = Rc::new(RefCell::new(None));
    let keep = owner.clone();
    let mut bridge = Bridge::default();
    let mut generation = w.get_lyrics_renderer_generation();
    let mut started = web_time::Instant::now();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(32),
        move || {
            let Some(w) = weak.upgrade() else {
                keep.borrow_mut().take();
                return;
            };
            if generation != w.get_lyrics_renderer_generation() {
                generation = w.get_lyrics_renderer_generation();
                reset_braccato();
                bridge = Bridge::default();
                started = web_time::Instant::now();
                w.set_lyrics_web_ready(false);
                w.set_lyrics_renderer_error("".into());
            }
            if let Ok(messages) = serde_json::from_str::<Vec<Message>>(&drain_braccato_messages()) {
                for message in messages {
                    if matches!(&message, Message::Ambient { .. }) {
                        bridge.ambient_pending_at = None;
                    }
                    handle(&w, message);
                }
            }
            let json = bridge.state(&w).to_string();
            if json != bridge.last_state || !w.get_lyrics_web_ready() {
                w.set_lyrics_web_ready(update_braccato(&json));
                bridge.last_state = json;
            }
            if !w.get_lyrics_web_ready() && started.elapsed() > Duration::from_secs(10) {
                w.set_lyrics_renderer_error(
                    "Не вдалося завантажити Braccato. Спробуйте ще раз.".into(),
                );
            } else if w.get_lyrics_web_ready() && !w.get_lyrics_renderer_error().is_empty() {
                w.set_lyrics_renderer_error("".into());
            }
        },
    );
    *owner.borrow_mut() = Some(timer);
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_timing_matches_the_displayed_bezier_path() {
        assert!(camera_time_fraction(-0.5).abs() < 0.00001);
        assert!((camera_time_fraction(1.5) - 1.).abs() < 0.00001);
        assert!((camera_time_fraction(0.15625) - 0.1).abs() < 0.00001);
        assert!((camera_time_fraction(0.5) - 0.2).abs() < 0.00001);
        assert!((camera_time_fraction(0.84375) - 0.45).abs() < 0.00001);
    }
    #[test]
    fn missing_covers_are_a_stable_ambient_source() {
        let empty = slint::Image::default();
        assert!(same_artwork(&empty, &slint::Image::default()));
        let cover = slint::Image::from_rgba8(slint::SharedPixelBuffer::new(1, 1));
        assert!(!same_artwork(&empty, &cover));
        assert!(same_artwork(&cover, &cover.clone()));
    }
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_host_owned_ambient_surface_ignores_widget_frames() {
        // Native targets render the background themselves. The browser keeps
        // the widget's frames, so only the host-owned bridge drops them.
        assert!(!ambient_frame_accepted(&Message::Ambient {
            pixels: String::new()
        }));
        assert!(ambient_frame_accepted(&Message::Ready));
        assert!(ambient_frame_accepted(&Message::Seek { seconds: 1. }));
        assert!(Bridge::host_owned_ambient().ambient_owned_by_host);
        assert!(!Bridge::default().ambient_owned_by_host);
    }
    #[test]
    fn validates_widget_events_without_accepting_script_commands() {
        assert!(matches!(
            serde_json::from_str::<Message>(r#"{"type":"seek","seconds":4.5}"#).unwrap(),
            Message::Seek { seconds: 4.5 }
        ));
        assert!(serde_json::from_str::<Message>(r#"{"type":"execute","script":"x"}"#).is_err());
        assert!(serde_json::from_str::<Message>(r#"{"type":"seek","seconds":"bad"}"#).is_err());
        assert!(serde_json::from_str::<Message>(r#"{"type":"ambient","pixels":null}"#).is_err());
    }
}
