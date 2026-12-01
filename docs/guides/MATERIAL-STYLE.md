# Vey tonal interface

The interface uses an open dark canvas, restrained near-neutral surfaces and
one accent. Static blue is the default; the optional Dynamic mode can derive its
accent from artwork. Search fields, the mobile dock and modal surfaces
keep a background for clear interaction boundaries. Page canvases, home shortcuts,
settings sections and album cards have no decorative backing cards. Settings
icons and mobile navigation use color and text emphasis without nested pills.
Artwork placeholders share one neutral tone; covers use consistent rounded
corners. Hover feedback, selected controls and the primary transport remain clear.
The Vey plate logo uses a transparent background and rounded edges. See LOGO.md.

Use Samsung One UI as an ergonomic reference, not a visual copy: keep passive
content in the upper viewing area, put frequent actions within thumb reach on
phones, preserve a stable side navigation and playback dock on desktop, and
keep gestures optional alongside visible controls. Static mode is the shared
default canvas across phone and desktop.

On Android phones, Now Playing opens on the cover, with the track and artist
directly below it. Cover, Lyrics and Queue share one timeline and transport.
Play/Pause is the main action; shuffle and repeat stay within reach. The header
shows the artwork thumbnail and track details in Lyrics and Queue. Volume opens
over the content without moving the artwork or lyrics. Queue renders directly
on a darkened player backdrop without an opaque card box, highlights the active
track row with an accent fill and waveform icon, and scrolls the active item
into view when opened. In short landscape
layouts with enough width, artwork and transport sit on the left while lyrics
or the queue use the right side.

On desktop, the track and artist sit under the artwork in all player modes.
Player actions have their own row above the tabs, including in compact windows.
Standard and Expanded keep the playback dock; Focus places playback under the
artwork. The desktop browser uses the same header and artwork components.

Artwork and video have rounded corners and no decorative frame. Native video
geometry matches the media slot. Motion controls respect reduced motion, and
lyric renderers fit the available width while preserving the saved font size.

`src/material.rs` samples a bounded number of pixels on artwork changes,
picks a dominant hue for accents and produces near-neutral dark surface and text roles. Neutral artwork produces a
neutral dynamic palette; transparent artwork uses the lime seed. While artwork is loading, the previous palette
stays in place. Palette extraction does not run on playback ticks or frames.
This is a cover-derived palette, independent of operating-system wallpaper.

Version 0.1.9 adds persistent Dynamic, Static and Background-only modes under
Settings → Вигляд. Palettes fade over one second rather than jumping; six fixed
hues support static accents. Reduced motion applies changes immediately. See
[appearance behavior](APPEARANCE.md) for mode boundaries and animation details.

Native lyrics use the Rust Braccato Slint component, directly composited over
the shared artwork texture. There is no child lyric WebView or duplicated
backdrop crop. Browser lyrics retain the upstream iframe. See NATIVE-BRACCATO.md.
Native lyrics follow Braccato's Satoshi/Noto typography and use a sharp active
line with cached, progressively blurred neighboring lines. Glyph masks are
rasterized off the UI thread; source timestamps and word/syllable boundaries
remain unchanged. The shared artwork-derived background stays visible.
GPU-native lyrics on desktop use a single shaped gradient fill and a restrained 6px glow
at 31% opacity. Fill uses one linear spatial sweep for whole runs, letters and
the glow feather. Completed words use a solid brush; glow settles within its
real cue. Word motion and soft scrolling provide flowing motion; reduced motion
disables both while retaining timed fill. Software rendering uses fixed-column
solid ink for a spatial sweep; empty/completed words use one text body on both
backends. Android uses the same solid fill path to avoid stale glyph layers
when Slint reuses a lyric delegate. Custom themes may request stronger effects.
Glow layers share one worker-colored atlas with unchanged mask alpha; this
avoids repeated GPU tint textures while retaining theme opacity and fill clipping.
Normal word wobble gently stretches whole words, sharing an origin across timed
syllables and settling within the cue. Short cues have reduced motion amplitude.
Letter waves remain optional and independent of wobble; settled waves return to
one shaped run. Only nearby visible
rows construct word surfaces. A short complementary crossfade between aligned
sharp ink and cached blur softens focus changes; each settled row keeps only one
paint body. Highlight fades use a smooth curve with flat endpoints. See
NATIVE-BRACCATO.md for measured fixture evidence.
Tonal sliders retain the standard widget's pointer, keyboard and accessibility
behavior beneath their custom appearance. Standard form controls use dark mode.

Validation evidence is in `material-check.json`, the `material::` unit tests,
and screenshots 41–44. The browser test changes warm/cool artwork, delays the
second cover, navigates between pages, checks real audio volume through pointer
and keyboard input, and captures desktop/mobile views.

Native renderer startup retry feedback stays on the lyric surface instead of
leaving implementation diagnostics in a persistent home-page banner.

Version 0.1.3 keeps primary/selected emphasis while secondary icon actions use
transparent backgrounds. Redundant sidebar/home captions and the routine lyric
provider footer are removed. Missing-art placeholders and errors remain visible.

Phone search refinement (2026-10-22): the mobile header uses one full-width
search field with a touch submit icon, a persistent 44 px clear-action slot and
16 px input text. Desktop branding stays in the desktop header. Mobile song
rows are 60 px tall with 44 px artwork/actions and artist-only secondary text.
Search pages use tighter headings/insets. The web controller also selects the
compact layout below 500 px viewport height; the compact header aligns with the
existing 52 px content offset. Android safe-area handling remains shared.

On Android, Home, Library and Playlists share one compact toolbar with search
and a single overflow menu. Library categories, sorting, filters and list
playback actions are in the overflow. Playlists has a create action and a
list of saved playlists. The Samsung Music-inspired mini player appears after
track selection, spans the safe width and floats above the page. It has round
artwork and one row of transport controls. The keyboard and system insets bound
the page; scrollable lists leave room after their final item. Mobile accent and
elevated menu surfaces track the active tonal palette (`Tokens.brand-300` and
`Tokens.neutral-150`), search uses a pill input with a clear button, and
mobile settings use content-sized section cards.

Background motion adds a slow rotation to the warped artwork texture, with an
overscanned crop that fills portrait and landscape corners. The same bounded
256x144 texture is reused; no artwork decoding or blur is performed per frame.
Pause freezes motion; reduced motion applies a stable unrotated frame. Warp
intensity zero also disables rotation. Android/Linux use bilinear sampling of
the prepared native texture; the browser retains the real Kawarp renderer.

Mobile shared actions default to 44 px touch targets, including the dock's
transport and next control. Filter rows accommodate the same button height.
Pressed feedback is transient, keeping the open canvas and restrained palette.

Background presets provide Calm (lower opacity, warp and saturation) and Expressive
(stronger motion) starting points. All values remain editable and persist through
the existing appearance preferences. Native texture updates use a 33 ms interval.
