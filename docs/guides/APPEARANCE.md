# Appearance and smooth transitions — Vey 0.1.50

Open Settings → Вигляд (Appearance).

Under **Рух інтерфейсу**, three independent choices control lyric following
(smooth or line by line), screen transitions (slide, fade or none), and artwork
(default, still, subtle zoom or parallax). New settings retain the previous
slide, smooth follow and background behavior until changed. A fixed palette
still disables the artwork texture; zoom and parallax can move the cover itself.
**Менше руху** overrides all three without changing their saved values.

The player's lyric tools and appearance editor open beside the lyrics on wide
viewports and below them on narrow ones. The active lyric surface stays mounted
and playback keeps driving it while the panel is open. The overlay starts with
romanization, translation and appearance. Language and spacing are under
**Додатково**; source selection, refresh and track actions are under
**Інструменти треку**.

- **Статичні / Static (new profiles):** the selected blue palette stays fixed;
  the decorative artwork background is off, including when a player theme is active.
- **Динамічні / Dynamic:** the full tonal palette follows the current cover.
- The application canvas remains pure black in every palette mode, including when whole-player themes are enabled.
- Existing Static mode keeps its selected fixed palette for all songs; background
  rendering stops and any visible texture fades away.
- **Лише фон / Background only:** neutral surfaces and the artwork texture
  follow the cover; accent/container/text roles retain the selected palette.
- Six fixed hues are available for Static and Background only. The choice and
  mode persist in native state, browser storage and JSON backups. Older settings
  default to Static with the blue hue for new profiles; explicit saved choices
  remain unchanged, and unknown mode names fall back to Dynamic.
- **Розмиття під час переходів / Blur during transitions:** briefly blurs the
  browser canvas and lyric overlay while the camera moves between pages. It can
  be turned off without changing page motion.
- **Вимкнути всі анімації / Disable all animations:** removes page travel,
  panel transitions, palette fades and lyric motion. This uses the existing
  reduced-motion preference shared with lyrics.

## Implementation

Kawarp uses opacity 0.28, warp intensity 1.00, 15 blur passes, saturation
1.50 and dithering 0.020. Bright artwork is dimmed before filtering; no extra
color tint is applied. The native lyric backdrop uses the same opacity and
pixels; the phone player sheet also displays this texture. Artwork and theme
colors both fade over one second. Theme extraction
groups neighboring hues and favors dominant areas over small vivid details;
neutral covers produce neutral dynamic themes instead of lime-tinted surfaces.

`src/material.rs` samples artwork only when its image changes, retaining the
last hue during empty/loading artwork. Color targets interpolate for one second
using smootherstep, with zero velocity/acceleration at both ends. Interrupted
fades start from the displayed palette. A finite 32 ms timer updates colors and
stops at the endpoint; palette extraction never runs on this timer.

During a fade, off-screen page surfaces skip painting and speculative warming
pauses. Objects, page models and scroll positions stay mounted; the destination
preparation frame and intersecting camera pages remain visible. This limits
competing redraw work while backgrounds and controls change color.

Desktop page travel uses `cubic-bezier(0.45, 0, 0.55, 1)`, 240–520 ms according
to remaining distance (380 ms for an adjacent cell). Slint, browser camera
presentation and Rust's camera-time inverse share this curve. Settings sections
fade with the same easing over 170 ms per phase. Retargeting continues from the
current camera position. Mobile Player retains its separate page overlay.

The native lyric backdrop uses the current surface and the shared animated
texture opacity, so switching to Static also fades that background consistently.
Native targets now composite the copied Rust Braccato component and the shared
Rust texture directly in Slint. The browser retains the bundled iframe/camera adapter.

## Checks and limits

Commands: `cargo test --locked --lib --tests`, `npm run test:appearance`,
`npm run test:material`, `npm run test:transitions`, `npm run test:phone`.
Widget/browser commands run in `tools/braccato-widget` with its fixture server.
Reports and screenshots record their actual run scope; fixtures do not establish
physical Android behavior or guarantee a frame rate on every machine.

2026-10-20 validation: 157 Rust tests passed, seven environment-dependent tests
ignored; debug WASM and the widget bundle built. Appearance, material, phone and
eight-direction transition browser fixtures passed. Twelve native synthetic
Android-inset layouts passed, including the 320-pixel-wide Appearance page.
`appearance-check.json`, `navigation-performance.json` and screenshots contain
the targeted browser evidence. No physical Android runtime check was available.

Release packages: `dist/Vey-0.1.9-windows-x64.zip` (CRC and SHA-256 checked)
and `dist/Vey-0.1.9-android-arm64.apk` (signature, 16 KiB alignment, manifest and
SHA-256 checked). Hashes and sizes are in `appearance-release-check.json`.
