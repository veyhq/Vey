//! Checks that the three copies of the design tokens stay in sync.
//!
//! `assets/design-tokens.json` is the source of truth, `ui/shared/tokens.slint`
//! is the native runtime copy and `assets/design-tokens.css` is the CSS mirror
//! checked alongside it. The three used to drift (`fontSize.lg` was 28 px in
//! the JSON and 16 px in the UI, `radius.md` was 20 px in the JSON and 12 px in
//! the CSS). These tests parse all three and compare the scales, and they also
//! enforce the contrast floor the rework spec sets for the dark theme.

use serde_json::Value;
use std::collections::HashMap;

fn json() -> Value {
    serde_json::from_str(include_str!("../../../assets/design-tokens.json"))
        .expect("assets/design-tokens.json must parse")
}

/// Parse `"16px"` / `"999px"` into a float of logical pixels.
fn px(value: &str) -> f64 {
    value
        .trim()
        .trim_end_matches("px")
        .parse()
        .expect("dimension must be a number of px")
}

/// `key -> px` for a scale directly under `primitive`, in the order given.
fn json_scale(scale: &str, keys: &[&str]) -> HashMap<String, f64> {
    let root = json();
    let entries = root["primitive"][scale]
        .as_object()
        .unwrap_or_else(|| panic!("primitive.{scale} must be an object"));
    keys.iter()
        .map(|key| {
            let entry = entries
                .get(*key)
                .unwrap_or_else(|| panic!("primitive.{scale}.{key} is missing"));
            (
                key.to_string(),
                px(entry["$value"]
                    .as_str()
                    .unwrap_or_else(|| panic!("primitive.{scale}.{key} must carry a $value"))),
            )
        })
        .collect()
}

/// `key -> px` for a scale in `ui/shared/tokens.slint`.
fn slint_scale(prefix: &str, keys: &[&str]) -> HashMap<String, f64> {
    let source = include_str!("../../../desktop/ui/shared/tokens.slint");
    keys.iter()
        .map(|key| {
            let needle = format!("{prefix}-{key}: ");
            let line = source
                .lines()
                .find(|line| line.contains(&needle))
                .unwrap_or_else(|| panic!("ui/shared/tokens.slint is missing {prefix}-{key}"));
            let value = line
                .split(&needle)
                .nth(1)
                .and_then(|rest| rest.split(|c: char| c == ';' || c.is_whitespace()).next())
                .unwrap_or_else(|| {
                    panic!("ui/shared/tokens.slint has no value for {prefix}-{key}")
                });
            (key.to_string(), px(value))
        })
        .collect()
}

/// `key -> px` for a scale in `assets/design-tokens.css`.
fn css_scale(prefix: &str, keys: &[&str]) -> HashMap<String, f64> {
    let source = include_str!("../../../assets/design-tokens.css");
    keys.iter()
        .map(|key| {
            let needle = if prefix.is_empty() {
                format!("--{key}:")
            } else {
                format!("--{prefix}-{key}:")
            };
            let line = source
                .lines()
                .find(|line| line.contains(&needle))
                .unwrap_or_else(|| panic!("assets/design-tokens.css is missing --{prefix}-{key}"));
            let value = line
                .split(&needle)
                .nth(1)
                .and_then(|rest| rest.split(';').next())
                .map(str::trim)
                .unwrap_or_else(|| {
                    panic!("assets/design-tokens.css has no value for --{prefix}-{key}")
                });
            (key.to_string(), px(value))
        })
        .collect()
}

fn assert_scales_agree(scale: &str, slint_prefix: &str, css_prefix: &str, keys: &[&str]) {
    let from_json = json_scale(scale, keys);
    let from_slint = slint_scale(slint_prefix, keys);
    let from_css = css_scale(css_prefix, keys);

    for key in keys {
        let json_value = from_json
            .get(*key)
            .unwrap_or_else(|| panic!("JSON primitive.{scale} is missing {key}"));
        let slint_value = from_slint
            .get(*key)
            .unwrap_or_else(|| panic!("ui/shared/tokens.slint is missing {slint_prefix}-{key}"));
        assert_eq!(
            slint_value, json_value,
            "ui/shared/tokens.slint {slint_prefix}-{key} drifted from assets/design-tokens.json"
        );
        let css_value = from_css
            .get(*key)
            .unwrap_or_else(|| panic!("assets/design-tokens.css is missing --{css_prefix}-{key}"));
        assert_eq!(
            css_value, slint_value,
            "assets/design-tokens.css --{css_prefix}-{key} drifted from ui/shared/tokens.slint"
        );
    }
}

fn assert_monotonic(scale: &str, keys: &[&str]) {
    let values = json_scale(scale, keys);
    for pair in keys.windows(2) {
        let (a, b) = (values[pair[0]], values[pair[1]]);
        assert!(
            a <= b,
            "{scale} must be monotonic: {} = {a} then {} = {b}",
            pair[0],
            pair[1]
        );
    }
}

/// Relative luminance, WCAG 2.1.
fn luminance(color: [u8; 3]) -> f64 {
    let channel = |value: u8| {
        let value = value as f64 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color[0]) + 0.7152 * channel(color[1]) + 0.0722 * channel(color[2])
}

fn contrast(foreground: [u8; 3], background: [u8; 3]) -> f64 {
    let (a, b) = (luminance(foreground), luminance(background));
    let (lighter, darker) = if a > b { (a, b) } else { (b, a) };
    (lighter + 0.05) / (darker + 0.05)
}

fn hex(color: &str) -> [u8; 3] {
    let digits = color.trim_start_matches('#');
    assert_eq!(digits.len(), 6, "expected a #rrggbb color, got {color}");
    let channel = |index: usize| u8::from_str_radix(&digits[index..index + 2], 16).unwrap();
    [channel(0), channel(2), channel(4)]
}

fn token(name: &str) -> [u8; 3] {
    let (group, key) = name.split_once('/').expect("token names are group/key");
    json()["primitive"]["color"][group][key]["$value"]
        .as_str()
        .map(hex)
        .unwrap_or_else(|| panic!("missing color token {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT_KEYS: &[&str] = &["micro", "xs", "sm", "md", "card", "lg", "xl", "2xl", "3xl"];
    const SPACE_KEYS: &[&str] = &["1", "2", "3", "4", "5", "6", "8", "10"];
    const RADIUS_KEYS: &[&str] = &["xs", "sm", "md", "lg", "xl", "2xl", "3xl"];
    const METRIC_KEYS: &[&str] = &[
        "sidebar-width",
        "sidebar-rail",
        "topbar-height",
        "player-height",
        "control-2xs",
        "control-xs",
        "control-sm",
        "control-md",
        "control-lg",
        "control-xl",
    ];

    #[test]
    fn font_scale_is_in_sync() {
        assert_scales_agree("fontSize", "font", "fs", FONT_KEYS);
        assert_monotonic("fontSize", FONT_KEYS);
    }

    #[test]
    fn space_scale_is_in_sync() {
        assert_scales_agree("spacing", "space", "sp", SPACE_KEYS);
        assert_monotonic("spacing", SPACE_KEYS);
    }

    #[test]
    fn radius_scale_is_in_sync() {
        // The pill radius is a 999px sentinel, not a step in the ramp.
        assert_scales_agree("radius", "radius", "r", RADIUS_KEYS);
        assert_monotonic("radius", RADIUS_KEYS);
    }

    #[test]
    fn metric_scale_is_in_sync() {
        // The CSS mirror drops the `metric-` prefix for these.
        assert_scales_agree("metric", "metric", "", METRIC_KEYS);
        assert_monotonic("metric", &METRIC_KEYS[4..]);
    }

    #[test]
    fn focus_ring_is_defined_in_every_layer() {
        assert_eq!(
            json()["semantic"]["color"]["focus-ring"]["$value"].as_str(),
            Some("{primitive.color.brand.300}")
        );
        assert!(include_str!("../../../desktop/ui/shared/tokens.slint").contains("focus-ring:"));
        assert!(include_str!("../../../assets/design-tokens.css").contains("--focus-ring:"));
    }

    #[test]
    fn text_tokens_meet_the_body_contrast_floor() {
        // Body copy needs 4.5:1 on the surfaces it sits on.
        for name in ["neutral/0", "neutral/100", "neutral/150", "neutral/200"] {
            let background = token(name);
            let ratio = contrast(token("ink/100"), background);
            assert!(ratio >= 4.5, "ink/100 on {name} is only {ratio:.2}:1");
            let ratio = contrast(token("ink/200"), background);
            assert!(ratio >= 4.5, "ink/200 on {name} is only {ratio:.2}:1");
        }
    }

    #[test]
    fn muted_text_meets_the_body_contrast_floor() {
        // Muted copy is used at 12-13 px in several places, so it needs the
        // 4.5:1 body floor rather than the 3:1 large-text floor. neutral/300
        // is the lightest token surface ink-300 text sits on (raised cards,
        // selected rows), so it is part of the sweep.
        for name in [
            "neutral/0",
            "neutral/100",
            "neutral/150",
            "neutral/200",
            "neutral/300",
        ] {
            let background = token(name);
            let ratio = contrast(token("ink/300"), background);
            assert!(ratio >= 4.5, "ink/300 on {name} is only {ratio:.2}:1");
        }
    }

    #[test]
    fn accent_text_meets_the_large_text_floor() {
        // Accent labels are 13-16 px; the 3:1 UI-affordance floor applies.
        for name in ["neutral/0", "neutral/100", "neutral/150", "neutral/200"] {
            let background = token(name);
            let ratio = contrast(token("brand/300"), background);
            assert!(ratio >= 3.0, "brand/300 on {name} is only {ratio:.2}:1");
            let ratio = contrast(token("brand/500"), background);
            assert!(ratio >= 3.0, "brand/500 on {name} is only {ratio:.2}:1");
        }
    }

    #[test]
    fn accent_buttons_keep_a_legible_label() {
        // The brand pill uses brand-ink text on brand-500/300.
        let ratio = contrast(token("brand/ink"), token("brand/500"));
        assert!(ratio >= 4.5, "brand/ink on brand/500 is only {ratio:.2}:1");
        let ratio = contrast(token("brand/ink"), token("brand/300"));
        assert!(ratio >= 4.5, "brand/ink on brand/300 is only {ratio:.2}:1");
    }
}
