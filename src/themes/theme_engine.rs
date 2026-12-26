//! Shared Vey Theme Engine (Rust side) — parses, validates against
//! `vey-theme-engine/DESIGN-RULES.md`, and injects layout, color, radius,
//! and visual-effect rules into the Vey desktop player.

use serde::{Deserialize, Serialize};

const PRESETS_JSON: &str = include_str!("../../../vey-theme-engine/presets.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeColors {
    pub bg: String,
    pub surface: String,
    pub surface_elevated: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub accent_hover: String,
    pub accent_text: String,
    pub border: String,
    pub danger: String,
    pub success: String,
    #[serde(default)]
    pub surface_overlay: Option<String>,
    #[serde(default)]
    pub primary_container: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeLayout {
    /// "left" | "right" | "hidden"
    pub sidebar_position: String,
    /// Clamped to 200..=360 px
    pub sidebar_width: u16,
    /// "bottom" | "top" | "floating"
    pub player_bar_position: String,
    /// Clamped to 520..=1440 px
    pub content_max_width: u16,
    /// "compact" | "comfortable" | "spacious"
    pub density: String,
    /// "cover" | "ambient" | "minimal"
    pub art_style: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeRadius {
    /// Clamped to 0..=28 px
    pub card: u16,
    /// Clamped to 0..=20 px
    pub control: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeEffects {
    /// Clamped to 0..=40 px
    pub blur_px: f32,
    /// Clamped to 0.0..=1.0
    pub glow_strength: f32,
    /// Clamped to 0.55..=1.0
    pub glass_opacity: f32,
    /// Clamped to 0.0..=1.5
    pub motion_scale: f32,
    /// Clamped to 0.0..=0.08
    pub grain_opacity: f32,
    pub ambient_backdrop: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VeyTheme {
    pub id: String,
    pub name: String,
    /// "dark" | "light"
    pub mode: String,
    pub colors: ThemeColors,
    pub layout: ThemeLayout,
    pub radius: ThemeRadius,
    pub effects: ThemeEffects,
    /// Optional extended roles; missing roles are derived from the base palette.
    #[serde(default)]
    pub surface_overlay: Option<String>,
    #[serde(default)]
    pub primary_container: Option<String>,
}

// ---------------------------------------------------------------------------
// Native `*.sun` theme file: Vey's own sectioned DSL (no CSS, no JSON).
//
// Example (see vey-theme-engine/my.sun):
//
//   # fimat: vey-theme 1
//   [meta]
//   name = Моя тема
//   mode = dark
//   [app]
//   bg = #000000
//   [player]
//   corner = 16px
//   [lyrics]
//   font-size = 48px
//   [timing]
//   scroll-duration = 750ms
//
// `parse_sun` is a whitelist reader: unknown sections/keys and invalid
// values become warnings (never a hard failure), numbers are clamped with
// the same bounds `themes::convert` already enforces, and colors are parsed
// with the same parser the CSS path uses. `compile_sun_css` renders the
// player/lyrics/timing sections into the managed CSS block — and the
// comment config block for timing — that `themes::convert` already reads.
// ---------------------------------------------------------------------------

/// `[meta]` of a `.sun` file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SunMeta {
    pub name: Option<String>,
    pub author: Option<String>,
    /// "dark" | "light"
    pub mode: Option<String>,
}

/// `[app]` of a `.sun` file: whole-application colors, layout and effects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SunApp {
    pub bg: Option<String>,
    pub surface: Option<String>,
    pub surface_elevated: Option<String>,
    pub surface_overlay: Option<String>,
    pub primary_container: Option<String>,
    pub text: Option<String>,
    pub muted: Option<String>,
    pub accent: Option<String>,
    pub accent_hover: Option<String>,
    pub accent_text: Option<String>,
    pub border: Option<String>,
    pub danger: Option<String>,
    pub success: Option<String>,
    /// Clamped to 200..=360 px (metric in `Tokens`).
    pub sidebar_width: Option<f32>,
    /// "left" | "right" | "hidden"; dataset-only for now.
    pub sidebar_position: Option<String>,
    /// "bottom" | "top" | "floating"; dataset-only for now.
    pub player_bar: Option<String>,
    /// Clamped to 520..=1440 px; `theme-content-max-width` in Slint.
    pub content_max_width: Option<f32>,
    /// "compact" | "comfortable" | "spacious"; density scale in Slint.
    pub density: Option<String>,
    /// Clamped to 0..=28 px (card radius token).
    pub radius_card: Option<f32>,
    /// Clamped to 0..=20 px (control radius token).
    pub radius_control: Option<f32>,
    /// Clamped to 0..=40 px.
    pub blur_px: Option<f32>,
    /// Clamped to 0.0..=1.0.
    pub glow_strength: Option<f32>,
    /// Clamped to 0.55..=1.0.
    pub glass_opacity: Option<f32>,
    /// Clamped to 0.0..=1.5.
    pub motion_scale: Option<f32>,
    /// Clamped to 0.0..=0.08.
    pub grain_opacity: Option<f32>,
    pub ambient: Option<bool>,
}

/// `[player]` of a `.sun` file: whole-player roles (`--vey-*` in CSS).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SunPlayer {
    pub accent: Option<String>,
    pub background: Option<String>,
    pub surface: Option<String>,
    /// Clamped to 0..=40 px.
    pub corner: Option<f32>,
    /// Clamped to 0..=40 px.
    pub artwork_corner: Option<f32>,
    /// Clamped to 0..=999 px.
    pub control_corner: Option<f32>,
    /// Clamped to 0.32..=0.5.
    pub artwork_share: Option<f32>,
    /// Clamped to 0.0..=1.5.
    pub ambient_strength: Option<f32>,
    /// Clamped to 0..=2000 ms.
    pub motion_ms: Option<f32>,
    pub family: Option<String>,
}

/// `[lyrics]` of a `.sun` file: lyric text and effects (`--blyrics-*`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SunLyrics {
    pub active_color: Option<String>,
    pub inactive_color: Option<String>,
    pub font_family: Option<String>,
    /// Clamped to 12..=72 px.
    pub font_size: Option<f32>,
    /// Clamped to 100..=900.
    pub font_weight: Option<f32>,
    pub glow_color: Option<String>,
    /// Clamped to 0..=32 px.
    pub glow_radius: Option<f32>,
    pub animate_glow: Option<bool>,
    pub animate_swipe: Option<bool>,
    pub animate_letter_wave: Option<bool>,
    pub animate_word_wobble: Option<bool>,
    /// Clamped to 0..=2.
    pub wobble_strength: Option<f32>,
    /// Clamped to 0..=12 px.
    pub inactive_blur: Option<f32>,
    /// Clamped to 1..=2.
    pub line_height: Option<f32>,
    /// Clamped to 0.8..=1.2.
    pub active_scale: Option<f32>,
    /// Clamped to 0.8..=1.2.
    pub scale: Option<f32>,
}

/// `[timing]` of a `.sun` file: lyric scroll timing (`ThemeSettings`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SunTiming {
    /// Clamped to 0..=1.
    pub target_ratio: Option<f32>,
    /// "early-scroll-s" seconds (lookahead).
    pub early_scroll_s: Option<f32>,
    /// "ending-threshold-s" seconds.
    pub ending_threshold_s: Option<f32>,
    /// Milliseconds.
    pub long_word_ms: Option<f32>,
    pub disable_richsync: Option<bool>,
    pub reduced_motion: Option<bool>,
    pub passive_scroll: Option<bool>,
    /// Seconds per line (must be > 0 when emitted).
    pub passive_seconds: Option<f32>,
    /// Milliseconds (must be > 0 when emitted).
    pub scroll_duration_ms: Option<f32>,
    /// Milliseconds, clamped to -60000..=60000 by the runtime.
    pub richsync_offset_ms: Option<f32>,
    /// Milliseconds.
    pub line_offset_ms: Option<f32>,
    /// Milliseconds.
    pub scroll_offset_ms: Option<f32>,
}

/// A parsed `*.sun` theme file. Missing sections/keys stay `None` and fall
/// back to the defaults of whatever consumes them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SunTheme {
    pub meta: SunMeta,
    pub app: SunApp,
    pub player: SunPlayer,
    pub lyrics: SunLyrics,
    pub timing: SunTiming,
}

fn sun_number(raw: &str) -> Option<f32> {
    let s = raw.trim();
    let s = s
        .strip_suffix("px")
        .or_else(|| s.strip_suffix("ms"))
        .unwrap_or(s)
        .trim();
    s.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn sun_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn sun_warn(warnings: &mut Vec<String>, line: usize, message: &str) {
    warnings.push(format!("line {line}: {message}"));
}

fn sun_num(
    warnings: &mut Vec<String>,
    line: usize,
    key: &str,
    raw: &str,
    min: f32,
    max: f32,
) -> Option<f32> {
    match sun_number(raw) {
        Some(v) => Some(v.clamp(min, max)),
        None => {
            sun_warn(warnings, line, &format!("{key}: invalid number '{raw}'"));
            None
        }
    }
}

fn sun_color(warnings: &mut Vec<String>, line: usize, key: &str, raw: &str) -> Option<String> {
    let value = raw.trim();
    if crate::themes::color(value).is_some() {
        Some(value.to_string())
    } else {
        sun_warn(warnings, line, &format!("{key}: invalid color '{raw}'"));
        None
    }
}

fn sun_bool_key(warnings: &mut Vec<String>, line: usize, key: &str, raw: &str) -> Option<bool> {
    match sun_bool(raw) {
        Some(v) => Some(v),
        None => {
            sun_warn(warnings, line, &format!("{key}: invalid boolean '{raw}'"));
            None
        }
    }
}

fn sun_enum(
    warnings: &mut Vec<String>,
    line: usize,
    key: &str,
    raw: &str,
    allowed: &[&str],
) -> Option<String> {
    let value = raw.trim().to_ascii_lowercase();
    if allowed.contains(&value.as_str()) {
        Some(value)
    } else {
        sun_warn(
            warnings,
            line,
            &format!(
                "{key}: unsupported value '{raw}' (expected one of {})",
                allowed.join("/")
            ),
        );
        None
    }
}

/// Parses a `*.sun` theme file. Unknown sections/keys and invalid values are
/// reported as warnings (with 1-based line numbers); the theme never fails
/// hard — missing/invalid entries simply stay unset.
pub fn parse_sun(text: &str) -> (SunTheme, Vec<String>) {
    let mut theme = SunTheme::default();
    let mut warnings = Vec::new();
    let mut section = "";
    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            match rest.strip_suffix(']') {
                Some(name) => {
                    let name = name.trim().to_ascii_lowercase();
                    section = match name.as_str() {
                        "meta" | "app" | "player" | "lyrics" | "timing" => {
                            Box::leak(name.into_boxed_str()) as &str
                        }
                        _ => {
                            sun_warn(&mut warnings, line_no, &format!("unknown section [{name}]"));
                            ""
                        }
                    };
                }
                None => sun_warn(&mut warnings, line_no, "malformed section header"),
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            sun_warn(&mut warnings, line_no, "expected 'key = value'");
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        // Inline comments start with '#' or ';' only when preceded by
        // whitespace, so hex colors (`#rrggbb`) survive intact.
        let bytes = value.as_bytes();
        let mut cut = value.len();
        for i in 0..bytes.len() {
            if (bytes[i] == b'#' || bytes[i] == b';') && i > 0 && bytes[i - 1].is_ascii_whitespace()
            {
                cut = i;
                break;
            }
        }
        let value = value[..cut].trim();
        if section.is_empty() {
            sun_warn(
                &mut warnings,
                line_no,
                &format!("'{key}' outside any section"),
            );
            continue;
        }
        macro_rules! num {
            ($field:expr, $min:expr, $max:expr) => {
                $field = sun_num(&mut warnings, line_no, &key, value, $min, $max)
            };
        }
        macro_rules! col {
            ($field:expr) => {
                $field = sun_color(&mut warnings, line_no, &key, value)
            };
        }
        macro_rules! boolean {
            ($field:expr) => {
                $field = sun_bool_key(&mut warnings, line_no, &key, value)
            };
        }
        match (section, key.as_str()) {
            ("meta", "name") => theme.meta.name = Some(value.to_string()),
            ("meta", "author") => theme.meta.author = Some(value.to_string()),
            ("meta", "mode") => {
                theme.meta.mode = sun_enum(&mut warnings, line_no, &key, value, &["dark", "light"])
            }
            ("app", "bg") => col!(theme.app.bg),
            ("app", "surface") => col!(theme.app.surface),
            ("app", "surface-elevated") => col!(theme.app.surface_elevated),
            ("app", "surface-overlay") => col!(theme.app.surface_overlay),
            ("app", "primary-container") => col!(theme.app.primary_container),
            ("app", "text") => col!(theme.app.text),
            ("app", "muted") => col!(theme.app.muted),
            ("app", "accent") => col!(theme.app.accent),
            ("app", "accent-hover") => col!(theme.app.accent_hover),
            ("app", "accent-text") => col!(theme.app.accent_text),
            ("app", "border") => col!(theme.app.border),
            ("app", "danger") => col!(theme.app.danger),
            ("app", "success") => col!(theme.app.success),
            ("app", "sidebar-width") => num!(theme.app.sidebar_width, 200.0, 360.0),
            ("app", "sidebar-position") => {
                theme.app.sidebar_position = sun_enum(
                    &mut warnings,
                    line_no,
                    &key,
                    value,
                    &["left", "right", "hidden"],
                )
            }
            ("app", "player-bar") => {
                theme.app.player_bar = sun_enum(
                    &mut warnings,
                    line_no,
                    &key,
                    value,
                    &["bottom", "top", "floating"],
                )
            }
            ("app", "content-max-width") => num!(theme.app.content_max_width, 520.0, 1440.0),
            ("app", "density") => {
                theme.app.density = sun_enum(
                    &mut warnings,
                    line_no,
                    &key,
                    value,
                    &["compact", "comfortable", "spacious"],
                )
            }
            ("app", "radius-card") => num!(theme.app.radius_card, 0.0, 28.0),
            ("app", "radius-control") => num!(theme.app.radius_control, 0.0, 20.0),
            ("app", "blur") => num!(theme.app.blur_px, 0.0, 40.0),
            ("app", "glow") => num!(theme.app.glow_strength, 0.0, 1.0),
            ("app", "glass-opacity") => num!(theme.app.glass_opacity, 0.55, 1.0),
            ("app", "motion") => num!(theme.app.motion_scale, 0.0, 1.5),
            ("app", "grain") => num!(theme.app.grain_opacity, 0.0, 0.08),
            ("app", "ambient") => boolean!(theme.app.ambient),
            ("player", "accent") => col!(theme.player.accent),
            ("player", "background") => col!(theme.player.background),
            ("player", "surface") => col!(theme.player.surface),
            ("player", "corner") => num!(theme.player.corner, 0.0, 40.0),
            ("player", "artwork-corner") => num!(theme.player.artwork_corner, 0.0, 40.0),
            ("player", "control-corner") => num!(theme.player.control_corner, 0.0, 999.0),
            ("player", "artwork-share") => num!(theme.player.artwork_share, 0.32, 0.5),
            ("player", "ambient-strength") => num!(theme.player.ambient_strength, 0.0, 1.5),
            ("player", "motion-ms") => num!(theme.player.motion_ms, 0.0, 2000.0),
            ("player", "family") => theme.player.family = Some(value.to_string()),
            ("lyrics", "active-color") => col!(theme.lyrics.active_color),
            ("lyrics", "inactive-color") => col!(theme.lyrics.inactive_color),
            ("lyrics", "font-family") => theme.lyrics.font_family = Some(value.to_string()),
            ("lyrics", "font-size") => num!(theme.lyrics.font_size, 12.0, 72.0),
            ("lyrics", "font-weight") => num!(theme.lyrics.font_weight, 100.0, 900.0),
            ("lyrics", "glow-color") => col!(theme.lyrics.glow_color),
            ("lyrics", "glow-radius") => num!(theme.lyrics.glow_radius, 0.0, 32.0),
            ("lyrics", "animate-glow") => boolean!(theme.lyrics.animate_glow),
            ("lyrics", "animate-swipe") => boolean!(theme.lyrics.animate_swipe),
            ("lyrics", "animate-letter-wave") => boolean!(theme.lyrics.animate_letter_wave),
            ("lyrics", "animate-word-wobble") => boolean!(theme.lyrics.animate_word_wobble),
            ("lyrics", "wobble-strength") => num!(theme.lyrics.wobble_strength, 0.0, 2.0),
            ("lyrics", "inactive-blur") => num!(theme.lyrics.inactive_blur, 0.0, 12.0),
            ("lyrics", "line-height") => num!(theme.lyrics.line_height, 1.0, 2.0),
            ("lyrics", "active-scale") => num!(theme.lyrics.active_scale, 0.8, 1.2),
            ("lyrics", "scale") => num!(theme.lyrics.scale, 0.8, 1.2),
            ("timing", "target-ratio") => num!(theme.timing.target_ratio, 0.0, 1.0),
            ("timing", "early-scroll-s") => num!(theme.timing.early_scroll_s, 0.0, 60.0),
            ("timing", "ending-threshold-s") => num!(theme.timing.ending_threshold_s, 0.0, 60.0),
            ("timing", "long-word-ms") => num!(theme.timing.long_word_ms, 0.0, 60000.0),
            ("timing", "disable-richsync") => boolean!(theme.timing.disable_richsync),
            ("timing", "reduced-motion") => boolean!(theme.timing.reduced_motion),
            ("timing", "passive-scroll") => boolean!(theme.timing.passive_scroll),
            ("timing", "passive-seconds") => num!(theme.timing.passive_seconds, 0.0, 60.0),
            ("timing", "scroll-duration") => num!(theme.timing.scroll_duration_ms, 0.0, 60000.0),
            ("timing", "richsync-offset") => {
                num!(theme.timing.richsync_offset_ms, -60000.0, 60000.0)
            }
            ("timing", "line-offset") => num!(theme.timing.line_offset_ms, -60000.0, 60000.0),
            ("timing", "scroll-offset") => num!(theme.timing.scroll_offset_ms, -60000.0, 60000.0),
            _ => sun_warn(
                &mut warnings,
                line_no,
                &format!("unknown key '{key}' in [{section}]"),
            ),
        }
    }
    // Contrast correction mirrors `validate_and_normalize` for the JSON path.
    if let (Some(text), Some(surface)) = (&theme.app.text, &theme.app.surface) {
        if contrast_ratio(text, surface) < 4.5 {
            theme.app.text = Some(
                if theme.meta.mode.as_deref() == Some("light") {
                    "#12131a"
                } else {
                    "#f4f4f6"
                }
                .into(),
            );
            warnings.push("app.text: auto-corrected to meet 4.5:1 WCAG AA contrast.".into());
        }
    }
    if let (Some(accent_text), Some(accent)) = (&theme.app.accent_text, &theme.app.accent) {
        if contrast_ratio(accent_text, accent) < 4.5 {
            theme.app.accent_text = Some(
                if parse_hex(accent).map(relative_luminance).unwrap_or(0.0) > 0.4 {
                    "#0a0a0e"
                } else {
                    "#ffffff"
                }
                .into(),
            );
            warnings.push("app.accent-text: auto-adjusted for 4.5:1 contrast.".into());
        }
    }
    (theme, warnings)
}

fn format_ms(value: f32) -> String {
    format!("{}ms", value.round() as i64)
}

/// Compiles the player/lyrics/timing sections of a `.sun` theme into the
/// managed CSS block `themes::convert` already understands. Timing compiles
/// into the comment-config block `ThemeSettings::from_css` parses, so an
/// absent `[timing]` section leaves the engine defaults untouched. Returns
/// an empty string when no player/lyrics/timing key is set at all.
pub fn compile_sun_css(theme: &SunTheme) -> String {
    let mut vars: Vec<String> = Vec::new();
    let mut comment_config: Vec<String> = Vec::new();
    let p = &theme.player;
    if let Some(v) = &p.accent {
        vars.push(format!("--vey-accent:{v}"));
    }
    if let Some(v) = &p.background {
        vars.push(format!("--vey-background:{v}"));
    }
    if let Some(v) = &p.surface {
        vars.push(format!("--vey-surface:{v}"));
    }
    if let Some(v) = p.corner {
        vars.push(format!("--vey-corner-radius:{v:.0}px"));
    }
    if let Some(v) = p.artwork_corner {
        vars.push(format!("--vey-artwork-radius:{v:.0}px"));
    }
    if let Some(v) = p.control_corner {
        vars.push(format!("--vey-control-radius:{v:.0}px"));
    }
    if let Some(v) = p.artwork_share {
        vars.push(format!("--vey-artwork-share:{v:.2}"));
    }
    if let Some(v) = p.ambient_strength {
        vars.push(format!("--vey-ambient-strength:{v:.2}"));
    }
    if let Some(v) = p.motion_ms {
        vars.push(format!("--vey-theme-duration:{}", format_ms(v)));
    }
    if let Some(v) = &p.family {
        vars.push(format!("--vey-font-family:'{}'", v.replace('\'', "")));
    }
    let l = &theme.lyrics;
    if let Some(v) = &l.active_color {
        vars.push(format!("--blyrics-lyric-active-color:{v}"));
    }
    if let Some(v) = &l.inactive_color {
        vars.push(format!("--blyrics-lyric-inactive-color:{v}"));
    }
    if let Some(v) = &l.font_family {
        vars.push(format!(r#"--blyrics-font-family:"{}""#, v.replace('"', "")));
    }
    if let Some(v) = l.font_size {
        vars.push(format!("--blyrics-font-size:{v:.0}px"));
    }
    if let Some(v) = l.font_weight {
        vars.push(format!(
            "--blyrics-font-weight:{}",
            (v / 100.).round().clamp(1., 9.) * 100.
        ));
    }
    if let Some(v) = &l.glow_color {
        vars.push(format!("--blyrics-glow-color:{v}"));
    }
    if let Some(v) = l.glow_radius {
        vars.push(format!("--blyrics-highlight-glow-radius-from:{v:.1}px"));
    }
    if let Some(v) = l.animate_glow {
        vars.push(format!("--blyrics-animate-highlight-glow:{}", i32::from(v)));
    }
    if let Some(v) = l.animate_swipe {
        vars.push(format!(
            "--blyrics-animate-highlight-swipe:{}",
            i32::from(v)
        ));
    }
    if let Some(v) = l.animate_letter_wave {
        vars.push(format!("--blyrics-animate-letter-wave:{}", i32::from(v)));
    }
    if let Some(v) = l.animate_word_wobble {
        vars.push(format!("--blyrics-animate-word-wobble:{}", i32::from(v)));
    }
    if let Some(v) = l.wobble_strength {
        vars.push(format!("--vey-word-wobble-strength:{v:.2}"));
    }
    if let Some(v) = l.inactive_blur {
        vars.push(format!("--blyrics-inactive-blur:{v:.1}px"));
    }
    if let Some(v) = l.line_height {
        vars.push(format!("--blyrics-line-height:{v:.2}"));
    }
    if let Some(v) = l.active_scale {
        vars.push(format!("--blyrics-active-scale:{v:.2}"));
    }
    if let Some(v) = l.scale {
        vars.push(format!("--blyrics-scale:{v:.2}"));
    }
    let t = &theme.timing;
    if let Some(v) = t.target_ratio {
        comment_config.push(format!("blyrics-target-scroll-pos-ratio={v:.3};"));
    }
    if let Some(v) = t.early_scroll_s.filter(|v| *v >= 0.) {
        comment_config.push(format!("blyrics-early-scroll-consider-s={v:.3};"));
    }
    if let Some(v) = t.ending_threshold_s.filter(|v| *v >= 0.) {
        comment_config.push(format!("blyrics-lyric-ending-threshold-s={v:.3};"));
    }
    if let Some(v) = t.long_word_ms.filter(|v| *v >= 0.) {
        comment_config.push(format!("blyrics-long-word-threshold={};", v.round() as i64));
    }
    if let Some(v) = t.disable_richsync {
        comment_config.push(format!("blyrics-disable-richsync={v};"));
    }
    if let Some(v) = t.reduced_motion {
        comment_config.push(format!("blyrics-reduced-motion={v};"));
    }
    if let Some(v) = t.passive_scroll {
        comment_config.push(format!("blyrics-passive-scroll-enabled={v};"));
    }
    if let Some(v) = t.passive_seconds.filter(|v| *v > 0.) {
        comment_config.push(format!("blyrics-passive-scroll-seconds-per-line={v:.3};"));
    }
    if let Some(v) = t.scroll_duration_ms.filter(|v| *v > 0.) {
        comment_config.push(format!(
            "blyrics-line-scroll-duration={};",
            v.round() as i64
        ));
    }
    if let Some(v) = t.richsync_offset_ms {
        comment_config.push(format!(
            "blyrics-richsync-timing-offset={};",
            v.round() as i64
        ));
    }
    if let Some(v) = t.line_offset_ms {
        comment_config.push(format!("blyrics-timing-offset={};", v.round() as i64));
    }
    if let Some(v) = t.scroll_offset_ms {
        comment_config.push(format!(
            "blyrics-scroll-timing-offset={};",
            v.round() as i64
        ));
    }
    let mut out = String::new();
    if !comment_config.is_empty() {
        out.push_str(&format!("/* {} */\n", comment_config.join(" ")));
    }
    if !vars.is_empty() {
        out.push_str(&format!(
            "/* vey-appearance-controls:start */\n:root {{\n{}\n}}\n/* vey-appearance-controls:end */",
            vars.iter().map(|v| format!("  {v};")).collect::<Vec<_>>().join("\n")
        ));
    }
    out
}

fn sun_fmt_num(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

/// Serializes a `SunTheme` back to `*.sun` text for export. Round-trips
/// through `parse_sun` without warnings for themes built by that parser.
pub fn sun_to_text(theme: &SunTheme) -> String {
    let mut out = String::from("# fimat: vey-theme 1\n");
    let section = |out: &mut String, name: &str, body: &dyn Fn(&mut String)| {
        let mut tmp = String::new();
        body(&mut tmp);
        if !tmp.is_empty() {
            out.push_str(&format!("[{name}]\n{tmp}"));
        }
    };
    section(&mut out, "meta", &|b: &mut String| {
        if let Some(v) = &theme.meta.name {
            b.push_str(&format!("name = {v}\n"));
        }
        if let Some(v) = &theme.meta.author {
            b.push_str(&format!("author = {v}\n"));
        }
        if let Some(v) = &theme.meta.mode {
            b.push_str(&format!("mode = {v}\n"));
        }
    });
    section(&mut out, "app", &|b: &mut String| {
        let a = &theme.app;
        for (key, value) in [
            ("bg", &a.bg),
            ("surface", &a.surface),
            ("surface-elevated", &a.surface_elevated),
            ("surface-overlay", &a.surface_overlay),
            ("primary-container", &a.primary_container),
            ("text", &a.text),
            ("muted", &a.muted),
            ("accent", &a.accent),
            ("accent-hover", &a.accent_hover),
            ("accent-text", &a.accent_text),
            ("border", &a.border),
            ("danger", &a.danger),
            ("success", &a.success),
            ("sidebar-position", &a.sidebar_position),
            ("player-bar", &a.player_bar),
            ("density", &a.density),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {v}\n"));
            }
        }
        for (key, value, unit) in [
            ("sidebar-width", a.sidebar_width, "px"),
            ("content-max-width", a.content_max_width, "px"),
            ("radius-card", a.radius_card, "px"),
            ("radius-control", a.radius_control, "px"),
            ("blur", a.blur_px, "px"),
            ("glow", a.glow_strength, ""),
            ("glass-opacity", a.glass_opacity, ""),
            ("motion", a.motion_scale, ""),
            ("grain", a.grain_opacity, ""),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {}{unit}\n", sun_fmt_num(v)));
            }
        }
        if let Some(v) = a.ambient {
            b.push_str(&format!("ambient = {v}\n"));
        }
    });
    section(&mut out, "player", &|b: &mut String| {
        let p = &theme.player;
        for (key, value) in [
            ("accent", &p.accent),
            ("background", &p.background),
            ("surface", &p.surface),
            ("family", &p.family),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {v}\n"));
            }
        }
        for (key, value, unit) in [
            ("corner", p.corner, "px"),
            ("artwork-corner", p.artwork_corner, "px"),
            ("control-corner", p.control_corner, "px"),
            ("artwork-share", p.artwork_share, ""),
            ("ambient-strength", p.ambient_strength, ""),
            ("motion-ms", p.motion_ms, "ms"),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {}{unit}\n", sun_fmt_num(v)));
            }
        }
    });
    section(&mut out, "lyrics", &|b: &mut String| {
        let l = &theme.lyrics;
        for (key, value) in [
            ("active-color", &l.active_color),
            ("inactive-color", &l.inactive_color),
            ("font-family", &l.font_family),
            ("glow-color", &l.glow_color),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {v}\n"));
            }
        }
        for (key, value, unit) in [
            ("font-size", l.font_size, "px"),
            ("font-weight", l.font_weight, ""),
            ("glow-radius", l.glow_radius, "px"),
            ("wobble-strength", l.wobble_strength, ""),
            ("inactive-blur", l.inactive_blur, "px"),
            ("line-height", l.line_height, ""),
            ("active-scale", l.active_scale, ""),
            ("scale", l.scale, ""),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {}{unit}\n", sun_fmt_num(v)));
            }
        }
        for (key, value) in [
            ("animate-glow", l.animate_glow),
            ("animate-swipe", l.animate_swipe),
            ("animate-letter-wave", l.animate_letter_wave),
            ("animate-word-wobble", l.animate_word_wobble),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {v}\n"));
            }
        }
    });
    section(&mut out, "timing", &|b: &mut String| {
        let t = &theme.timing;
        for (key, value, unit) in [
            ("target-ratio", t.target_ratio, ""),
            ("early-scroll-s", t.early_scroll_s, "s"),
            ("ending-threshold-s", t.ending_threshold_s, "s"),
            ("long-word-ms", t.long_word_ms, "ms"),
            ("passive-seconds", t.passive_seconds, "s"),
            ("scroll-duration", t.scroll_duration_ms, "ms"),
            ("richsync-offset", t.richsync_offset_ms, "ms"),
            ("line-offset", t.line_offset_ms, "ms"),
            ("scroll-offset", t.scroll_offset_ms, "ms"),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {}{unit}\n", sun_fmt_num(v)));
            }
        }
        for (key, value) in [
            ("disable-richsync", t.disable_richsync),
            ("reduced-motion", t.reduced_motion),
            ("passive-scroll", t.passive_scroll),
        ] {
            if let Some(v) = value {
                b.push_str(&format!("{key} = {v}\n"));
            }
        }
    });
    out
}

/// Converts a built-in JSON preset (`vey-theme-engine/presets.json`) into a
/// `SunTheme` so presets can be exported as `*.sun` files and edited.
pub fn sun_from_preset(preset: &VeyTheme) -> SunTheme {
    let c = &preset.colors;
    SunTheme {
        meta: SunMeta {
            name: Some(preset.name.clone()),
            author: Some("Vey".into()),
            mode: Some(preset.mode.clone()),
        },
        app: SunApp {
            bg: Some(c.bg.clone()),
            surface: Some(c.surface.clone()),
            surface_elevated: Some(c.surface_elevated.clone()),
            surface_overlay: c
                .surface_overlay
                .clone()
                .or_else(|| preset.surface_overlay.clone()),
            primary_container: c
                .primary_container
                .clone()
                .or_else(|| preset.primary_container.clone()),
            text: Some(c.text.clone()),
            muted: Some(c.muted.clone()),
            accent: Some(c.accent.clone()),
            accent_hover: Some(c.accent_hover.clone()),
            accent_text: Some(c.accent_text.clone()),
            border: Some(c.border.clone()),
            danger: Some(c.danger.clone()),
            success: Some(c.success.clone()),
            sidebar_width: Some(preset.layout.sidebar_width as f32),
            sidebar_position: Some(preset.layout.sidebar_position.clone()),
            player_bar: Some(preset.layout.player_bar_position.clone()),
            content_max_width: Some(preset.layout.content_max_width as f32),
            density: Some(preset.layout.density.clone()),
            radius_card: Some(preset.radius.card as f32),
            radius_control: Some(preset.radius.control as f32),
            blur_px: Some(preset.effects.blur_px),
            glow_strength: Some(preset.effects.glow_strength),
            glass_opacity: Some(preset.effects.glass_opacity),
            motion_scale: Some(preset.effects.motion_scale),
            grain_opacity: Some(preset.effects.grain_opacity),
            ambient: Some(preset.effects.ambient_backdrop),
        },
        ..Default::default()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PresetCatalog {
    default_preset: String,
    presets: Vec<VeyTheme>,
}

/// Returns all built-in presets from the shared root `vey-theme-engine/presets.json`.
pub fn builtin_presets() -> Vec<VeyTheme> {
    serde_json::from_str::<PresetCatalog>(PRESETS_JSON)
        .map(|c| c.presets)
        .unwrap_or_default()
}

/// Returns the default Vey theme preset (`vey-obsidian`), validated against design rules.
pub fn default_theme() -> VeyTheme {
    let catalog: PresetCatalog =
        serde_json::from_str(PRESETS_JSON).expect("valid vey-theme-engine/presets.json");
    let chosen = catalog
        .presets
        .iter()
        .find(|p| p.id == catalog.default_preset)
        .or_else(|| catalog.presets.first())
        .cloned()
        .expect("at least one preset in vey-theme-engine/presets.json");
    validate_and_normalize(chosen).0
}

/// Parses a JSON theme (e.g. exported from `vey-web` Theme Studio) and enforces
/// all `DESIGN-RULES.md` bounds and contrast rules.
pub fn parse_and_validate(json: &str) -> Result<(VeyTheme, Vec<String>), String> {
    let raw: VeyTheme =
        serde_json::from_str(json).map_err(|e| format!("Invalid Vey theme JSON: {e}"))?;
    Ok(validate_and_normalize(raw))
}

/// Enforces `DESIGN-RULES.md` numeric bounds, enum values, and WCAG AA contrast.
pub fn validate_and_normalize(mut t: VeyTheme) -> (VeyTheme, Vec<String>) {
    let mut warnings = Vec::new();

    if t.mode != "light" && t.mode != "dark" {
        t.mode = "dark".into();
        warnings.push("Theme mode normalized to 'dark'.".into());
    }

    t.radius.card = t.radius.card.clamp(0, 28);
    t.radius.control = t.radius.control.clamp(0, 20);
    t.layout.sidebar_width = t.layout.sidebar_width.clamp(200, 360);
    t.layout.content_max_width = t.layout.content_max_width.clamp(520, 1440);

    if !matches!(
        t.layout.sidebar_position.as_str(),
        "left" | "right" | "hidden"
    ) {
        t.layout.sidebar_position = "left".into();
    }
    if !matches!(
        t.layout.player_bar_position.as_str(),
        "bottom" | "top" | "floating"
    ) {
        t.layout.player_bar_position = "bottom".into();
    }
    if !matches!(
        t.layout.density.as_str(),
        "compact" | "comfortable" | "spacious"
    ) {
        t.layout.density = "comfortable".into();
    }
    if !matches!(t.layout.art_style.as_str(), "cover" | "ambient" | "minimal") {
        t.layout.art_style = "ambient".into();
    }

    t.effects.blur_px = clamp_f32(t.effects.blur_px, 0.0, 40.0, 18.0);
    t.effects.glow_strength = clamp_f32(t.effects.glow_strength, 0.0, 1.0, 0.45);
    t.effects.glass_opacity = clamp_f32(t.effects.glass_opacity, 0.55, 1.0, 0.86);
    t.effects.motion_scale = clamp_f32(t.effects.motion_scale, 0.0, 1.5, 1.0);
    t.effects.grain_opacity = clamp_f32(t.effects.grain_opacity, 0.0, 0.08, 0.02);

    if contrast_ratio(&t.colors.text, &t.colors.surface) < 4.5 {
        t.colors.text = if t.mode == "light" {
            "#12131a"
        } else {
            "#f4f4f6"
        }
        .into();
        warnings.push("Text color auto-corrected to meet 4.5:1 WCAG AA contrast.".into());
    }
    if contrast_ratio(&t.colors.accent_text, &t.colors.accent) < 4.5 {
        t.colors.accent_text = if parse_hex(&t.colors.accent)
            .map(relative_luminance)
            .unwrap_or(0.0)
            > 0.4
        {
            "#0a0a0e"
        } else {
            "#ffffff"
        }
        .into();
        warnings.push("Accent button text auto-adjusted for 4.5:1 contrast.".into());
    }

    (t, warnings)
}

fn clamp_f32(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

fn parse_hex(hex: &str) -> Option<(u8, u8, u8)> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn relative_luminance((r, g, b): (u8, u8, u8)) -> f32 {
    let lin = |c: u8| {
        let s = c as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast_ratio(a: &str, b: &str) -> f32 {
    let (Some(ca), Some(cb)) = (parse_hex(a), parse_hex(b)) else {
        return 21.0;
    };
    let la = relative_luminance(ca);
    let lb = relative_luminance(cb);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_shared_presets_and_enforces_design_rules() {
        let presets = builtin_presets();
        assert!(presets.len() >= 4);
        assert!(presets[0].colors.surface_overlay.is_some());
        assert!(presets[0].colors.primary_container.is_some());
        let mut theme = default_theme();
        theme.radius.card = 999;
        theme.effects.glass_opacity = 0.1;
        theme.colors.text = theme.colors.surface.clone();
        let (normalized, warnings) = validate_and_normalize(theme);
        assert_eq!(normalized.radius.card, 28);
        assert_eq!(normalized.effects.glass_opacity, 0.55);
        assert!(!warnings.is_empty());
    }

    const SAMPLE_SUN: &str = r#"# fimat: vey-theme 1
[meta]
name = Sample
mode = dark
[app]
bg = #000000
surface = #0a0a0a
text = #f5f5f5
accent = #3b82f6
accent-text = #000000
sidebar-width = 999px
radius-card = 40px
[player]
accent = #93b4ff
corner = 16px
artwork-share = 0.45
[lyrics]
active-color = #dce7ff
font-size = 48px
animate-glow = true
[timing]
target-ratio = 0.5
scroll-duration = 800ms
"#;

    #[test]
    fn sun_parser_clamps_unknown_keys_and_contrast() {
        let (theme, warnings) = parse_sun(SAMPLE_SUN);
        assert_eq!(theme.meta.name.as_deref(), Some("Sample"));
        assert_eq!(theme.app.sidebar_width, Some(360.0));
        assert_eq!(theme.app.radius_card, Some(28.0));
        assert_eq!(theme.player.corner, Some(16.0));
        assert_eq!(theme.lyrics.font_size, Some(48.0));
        assert_eq!(theme.timing.scroll_duration_ms, Some(800.0));
        assert!(warnings.is_empty(), "{warnings:?}");
        let (broken, warnings) = parse_sun("[app]\nbg = notacolor\nunknown-key = 1\nnoequals\n");
        assert_eq!(broken.app.bg, None);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        let (text_theme, _) = parse_sun(
            "[app]\nsurface = #0a0a0a\ntext = #0a0a0a\naccent = #ffffff\naccent-text = #eeeeee\n",
        );
        assert_eq!(text_theme.app.text.as_deref(), Some("#f4f4f6"));
        assert_eq!(text_theme.app.accent_text.as_deref(), Some("#0a0a0e"));
    }

    #[test]
    fn sun_compilation_reaches_native_theme_and_timing() {
        let (theme, warnings) = parse_sun(SAMPLE_SUN);
        assert!(warnings.is_empty(), "{warnings:?}");
        let css = compile_sun_css(&theme);
        assert!(css.contains("/* vey-appearance-controls:start */"), "{css}");
        let native = crate::themes::convert(&css);
        assert!(native.errors.is_empty(), "{:?}", native.errors);
        assert!(native.unsupported.is_empty(), "{:?}", native.unsupported);
        assert_eq!(native.player.accent, Some(0xff93b4ff));
        assert_eq!(native.player.corner, Some(16.0));
        assert_eq!(native.active, 0xffdce7ff);
        assert_eq!(native.size, 48.0);
        assert!((native.appearance.glow));
        assert_eq!(native.settings.target_ratio, 0.5);
        assert_eq!(native.settings.scroll_duration_ms, 800);
        // Absent [timing] must not change engine defaults.
        let (no_timing, _) = parse_sun("[player]\naccent = #93b4ff\n");
        let native = crate::themes::convert(&compile_sun_css(&no_timing));
        assert_eq!(
            serde_json::to_value(&native.settings).unwrap(),
            serde_json::to_value(crate::themes::NativeTheme::default().settings).unwrap()
        );
    }

    #[test]
    fn sun_round_trip_and_preset_export() {
        let (theme, warnings) = parse_sun(SAMPLE_SUN);
        assert!(warnings.is_empty(), "{warnings:?}");
        let text = sun_to_text(&theme);
        let (again, warnings) = parse_sun(&text);
        assert!(warnings.is_empty(), "{warnings:?} from:\n{text}");
        assert_eq!(again, theme);
        let preset = default_theme();
        let exported = sun_from_preset(&preset);
        let (reparsed, warnings) = parse_sun(&sun_to_text(&exported));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            reparsed.app.accent.as_deref(),
            Some(preset.colors.accent.as_str())
        );
        assert_eq!(
            reparsed.app.sidebar_width,
            Some(preset.layout.sidebar_width as f32)
        );
    }
}
