//! Shared Vey Theme Engine (Rust side) — parses, validates against
//! `vey-theme-engine/DESIGN-RULES.md`, and injects layout, color, radius,
//! and visual-effect rules into the Vey player (desktop, mobile, WASM).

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

    if !matches!(t.layout.sidebar_position.as_str(), "left" | "right" | "hidden") {
        t.layout.sidebar_position = "left".into();
    }
    if !matches!(t.layout.player_bar_position.as_str(), "bottom" | "top" | "floating") {
        t.layout.player_bar_position = "bottom".into();
    }
    if !matches!(t.layout.density.as_str(), "compact" | "comfortable" | "spacious") {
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
        t.colors.text = if t.mode == "light" { "#12131a" } else { "#f4f4f6" }.into();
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

/// Converts a validated `VeyTheme` into CSS custom properties for injection into
/// web/WebView surfaces (e.g. WASM shell or embedded lyric views).
pub fn to_css_variables(theme: &VeyTheme) -> String {
    let density_scale = match theme.layout.density.as_str() {
        "compact" => 0.85,
        "spacious" => 1.15,
        _ => 1.0,
    };
    format!(
        ":root {{\n\
         --bg: {bg};\n\
         --surface: {surface};\n\
         --surface-2: {surface_elevated};\n\
         --text: {text};\n\
         --muted: {muted};\n\
         --accent: {accent};\n\
         --accent-hover: {accent_hover};\n\
         --accent-text: {accent_text};\n\
         --border: {border};\n\
         --danger: {danger};\n\
         --ok: {success};\n\
         --radius: {r_card}px;\n\
         --radius-control: {r_ctrl}px;\n\
         --sidebar-width: {sb_w}px;\n\
         --content-max-width: {max_w}px;\n\
         --density-scale: {density};\n\
         --effect-blur: {blur}px;\n\
         --effect-glow: {glow};\n\
         --effect-glass-opacity: {glass};\n\
         --effect-motion: {motion};\n\
         --effect-grain: {grain};\n\
         }}",
        bg = theme.colors.bg,
        surface = theme.colors.surface,
        surface_elevated = theme.colors.surface_elevated,
        text = theme.colors.text,
        muted = theme.colors.muted,
        accent = theme.colors.accent,
        accent_hover = theme.colors.accent_hover,
        accent_text = theme.colors.accent_text,
        border = theme.colors.border,
        danger = theme.colors.danger,
        success = theme.colors.success,
        r_card = theme.radius.card,
        r_ctrl = theme.radius.control,
        sb_w = theme.layout.sidebar_width,
        max_w = theme.layout.content_max_width,
        density = density_scale,
        blur = theme.effects.blur_px,
        glow = theme.effects.glow_strength,
        glass = theme.effects.glass_opacity,
        motion = theme.effects.motion_scale,
        grain = theme.effects.grain_opacity,
    )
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
        let mut theme = default_theme();
        theme.radius.card = 999;
        theme.effects.glass_opacity = 0.1;
        theme.colors.text = theme.colors.surface.clone();
        let (normalized, warnings) = validate_and_normalize(theme);
        assert_eq!(normalized.radius.card, 28);
        assert_eq!(normalized.effects.glass_opacity, 0.55);
        assert!(!warnings.is_empty());
        assert!(to_css_variables(&normalized).contains("--effect-blur:"));
    }
}
