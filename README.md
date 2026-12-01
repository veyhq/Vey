# Vey — Rust + Slint

<img src="assets/vey-logo-transparent.png" alt="Vey" width="200">

Vey is a native music player with synchronized lyrics. Formerly PlayerVF;
existing library data and settings remain compatible.

The interface pairs a compact bento home with soft, organic shapes and
Material You inspired tonal colors that adapt to the current cover.
Player artwork sits directly on the surface, without a backing card.
On phones, the player opens as an overlay over the current page. Settings has
focused subpages and large touch controls.
See [the tonal interface notes](docs/MATERIAL-STYLE.md) and
[phone layout checks](docs/PHONE-VERIFICATION.md).

Built in Rust.
The application shell is Slint. Native lyrics use the copied Rust Braccato
Slint component; browser lyrics use the original iframe. See
[native integration and checks](docs/NATIVE-BRACCATO.md). There is no
Tauri dependency. The original player project remains untouched.

**Full parity is not finished.** See [the acceptance and parity report](docs/PARITY.md)
for working features, platform evidence, and remaining work.

```powershell
cargo run --bin vey
cargo test
cargo test --test native_services native_audio -- --ignored
cargo run -- --screenshots
```

The app scans the system Music directory plus configured folders and files.
State lives in `%APPDATA%\PlayerVF-Rust\state.json` on Windows,
`$XDG_DATA_HOME/playervf-rust` (or `~/.local/share/playervf-rust`) on Linux, and the
app's internal data directory on Android. `PLAYERVF_DATA_DIR` overrides the location.
Unreadable state is copied to a timestamped backup before recovery.

## Latest release

Vey 0.1.50 reworks library navigation and adds a true black background, rounded surfaces, and an Android paused-playback notification fix.
Version 0.1.40 keeps lyric credits and the manual time offset in the tools menu.
Version 0.1.39 adds adjustable lyric spacing for romanization and translations.
Version 0.1.38 adds system media controls for desktop, Android and browser playback.
Version 0.1.37 improves lyric spacing and the Home recommendations empty state.
Version 0.1.36 improves audio caching, artwork loading and native animation work.
Version 0.1.35 updates the desktop player with larger artwork, synchronized lyrics,
and expanded and focus layouts. It blends Home recommendations from the current song, listening
history and liked tracks, ranks radio consensus and varies artists. It also
includes six Home layouts with previews and random-on-entry selection. Whole-
player themes, 20 offline presets, custom CSS/RICS roles and lyric rendering
improvements remain included. See [release notes](docs/RELEASE.md),
[lyric controls](docs/LYRICS-PREFERENCES.md), [theme presets](docs/LYRIC-THEMES.md)
and [account/import setup](docs/MUSIC-ACCOUNTS.md).

Vey 0.1.50 targets Windows x64, Android ARM64/x86_64, Web, Linux and macOS. See
[GitHub Releases](https://github.com/superstilist/Vey/releases) for downloads,
including earlier Linux, macOS and Web builds. Linux targets Mint 22/Ubuntu 24.04+
(glibc 2.39). See
[Linux packaging](docs/LINUX-RELEASE.md) and
[Web startup](docs/WEB-RELEASE.md); the Web online features need the Vey backend.

## Responsiveness

Pages stay mounted for fast returns and use one shared, interruptible camera.
The lyrics host follows that camera on the compositor. Background results
are processed in bounded batches; a dedicated writer coalesces settings saves
and flushes the latest state on normal shutdown. Existing data paths and
internal bridge names remain compatible with PlayerVF.

See [page motion](docs/PAGE-MOTION.md), [validation](docs/VEY-VERIFICATION.md),
and [Windows packaging](docs/RELEASE.md).

## Web

```powershell
./scripts/build-web.ps1 -Debug
cargo run -- --web-server
```

Open `http://127.0.0.1:4173`. The interface and controllers compile to Rust/WASM.
The JavaScript bridge handles browser file selection, exports, the Turnstile
iframe and the original Braccato rendering widget. Browser audio is controlled
from Rust through `web-sys`.
The same-origin Rust server supplies public YTM search, browse, radio, cached
streaming with range requests, and lyric-provider access. A static deployment
can use local files; public YTM requires this backend because browsers cannot
send the upstream native request headers.

The Slint application shell renders to a canvas and has **no screen-reader
support on web**. The Braccato lyric surface and highlighted editor use DOM.
See the [Slint web documentation](https://docs.slint.dev/latest/docs/slint/guide/platforms/web/).
Browser files must be selected again after a reload; the file identities used
by likes and local playlists remain stable when the same files are reselected.

## Android

An ARM64 APK can be built with `./scripts/build-android.ps1`. See
[Android build and signing notes](docs/ANDROID-BUILD.md) for toolchain setup,
package verification and the current Android runtime limitations.

## Data migration

1. Open the original app's DevTools and run `scripts/export-local-data.js`.
2. In the Rust app, open **Налаштування → Дані та вхід → Перенести дані** and choose the exported JSON.
3. Rescan the library, then check the imported likes, history, sources and lyric offsets.

Migration is one-time and allowlisted. It excludes account data, Google cookies,
JWTs, and Turnstile tokens. Existing lyrics are reparsed with the Rust parsers.
State backups include local settings, likes, playlists, history, offsets, native
lyric caches and imported theme data. Tag backups are stored separately under
`tag-backups/` before applying a reviewed YT metadata match.

The Windows challenge WebView is embedded over the lyrics area. Its IPC passes
only the Turnstile token to Rust, which exchanges and caches the JWT in a
separate `lyrics-auth.json`; that file is never part of data migration or backups.
Public YouTube Music playlist links can be imported without sign-in. Connected
accounts lets you choose Vey, YouTube Music or Spotify independently. Desktop
connections pull playlists with read-only access. YouTube uses normal
Google v3 browser login without app credentials; Spotify uses OAuth. Setup, platform
limits, six Home layouts and search behavior: [MUSIC-ACCOUNTS.md](docs/MUSIC-ACCOUNTS.md).

## Source map

- `src/native.rs`: adapted original audio, scanning, public YTM and caption services.
- `src/services.rs`: typed portable store, queue, migration and source normalization.
- `src/app.rs`: native callbacks, background work, stale-result protection and player polling.
- `src/lyrics.rs`: parser models for every accepted lyric dialect.
- `src/renderer.rs`: native Braccato view driver; writes only active/changed rows per frame.
- `src/lyrics_widget.rs`: browser-only upstream iframe bridge (geometry and playback).
- `third-party/braccato/`: complete unmodified upstream source at the pinned revision.
- `tools/braccato-widget/`: reproducible bundle and browser integration checks.
- `src/lyrics_service.rs`: provider fallback, cache and JWT lifecycle.
- `src/local_sync.rs`: metadata writes with tag backups and restore.
- `src/themes.rs`: supported CSS properties and explicit unsupported-rule reporting.
- `src/web.rs`, `web/bridge.js`, `src/server.rs`: WASM controller and host bridges.
- `ui/`: responsive Slint screens and shared controls.
- `assets/design-tokens.json`: copied original visual contract; `ui/tokens.slint` is its native mapping.
- `docs/reference/`, `docs/screenshots/`: original and native fixture screenshots.

Roboto and Lucide assets retain their upstream licenses in `assets/`.

## Player and lyrics

Braccato is the only lyric theme, using the upstream package's colors, glow
and word effects. Legacy theme names and custom CSS are ignored on load and
restore. The theme selector and CSS import are removed. Desktop uses Braccato's
3rem type size, with a compact cap on mobile. Reduced motion remains available.
Native targets render directly in Slint without a lyric WebView. The browser
retains loading/retry behavior for its iframe. Pasted native lyrics use Slint's
text editor; the browser retains the highlighted upstream editor.

The widget smooths small audio-clock corrections while applying seeks, pause
and speed changes immediately. It holds bounded interpolation across late
samples and keeps the current lyrics if a malformed document arrives.
The widget reuses playback options, ignores duplicate paused samples, and
pauses its lyric animations while hidden or editing. During playback the
animation frame loop owns rendering; host clock updates only resynchronize it.
The browser host updates iframe geometry only when bounds or viewport change,
sends lyric documents only when changed, and suspends rendering messages while
the tab is hidden. Unsent artwork and document updates are retained for resume.
`docs/braccato-widget-check.json` records the regression checks and the repeated
sample test; these checks measure avoided work, not overall application FPS.

Native home/player artwork backgrounds use the bounded Rust texture adapter on
all native targets, including Windows. The browser keeps locally bundled
`@kawarp/core` 1.3.1 through its iframe bridge. Both produce a 256×144 decorative
texture; native Slint draws lyrics, controls and the contrast scrim together.
Motion freezes on pause and respects reduced motion. No CDN is required.
Browser background requests remain bounded to one in flight with retry after
a lost response. Windows no longer paints a duplicated lyric-child backdrop.
Run `npm run test:ambient` in `tools/braccato-widget` with the fixture server
running (`npm run serve`) to check GPU output, motion and artwork updates.

The player uses an open, borderless layout, tonal pill segments for the player
tabs, neutral controls and a cover-derived accent on progress and primary
transport. Lyrics follow the active line with an eased
scroll, use their measured row heights for wrapping, and fade words in as they
start. Plain text remains freely scrollable.

`lyrics::parse_payload` is the shared Rust equivalent of the original project's
Braccato/Better Lyrics parsing pipeline in `src/lyrics/pasteLyrics.ts` and
`src/lyrics/dacubeking/dacubekingV2.ts`. Desktop paste, browser paste, migration,
and provider responses use the same format detection and synchronization
classification. It accepts LRC/enhanced LRC, TTML, QQ QRC/XML, SRT, WebVTT, plain text,
and the nested JSON lyric envelopes returned by providers. QRC word times are
absolute song times; enhanced LRC end markers preserve gaps between lines.
Translations and backing vocals remain separate from lead words. Invalid XML
is rejected so another provider can supply usable lyrics.

Native targets mount the copied Rust Braccato Slint surface
(`ui/braccato-lyrics.slint`, rows driven by `src/renderer.rs`); the browser
mounts the original upstream `<braccato-lyrics>` element through the iframe
bridge in `src/lyrics_widget.rs`. Both keep word-by-word timing, translations,
romanization, backing vocals, instrumental effects and upstream themes. Source
provenance and platform details are in `src/braccato/README.md`.

Authentication matches the WebStorm app: `/verify-turnstile` takes JSON
`{token}` and accepts either `jwt` or `token` in its response. Lyrics use
`POST /v2/lyrics` with all seven form fields, including `videoId`,
`alwaysFetchMetadata=false`, and `token`, with the YouTube Music Origin and
Referer. A shared cookie-aware client handles both requests. Cached JWT expiry
is decoded from the token; a rejected token is invalidated and requires manual
verification. Settings → **Вставити JWT** accepts a JWT, a Bearer-prefixed
JWT, a JSON token response, or a Turnstile token in a masked input. Successful
verification refreshes the current lyrics; use **Перевірка Turnstile** when an
interactive challenge is required.

Silent automatic challenges are unavailable. On Windows, **Перевірка Turnstile**
opens the provider challenge over the lyrics panel; the system browser is a
fallback if the embedded WebView cannot start or the in-app page does not load.
Other native platforms still use the system-browser flow. Public lyric providers
continue in parallel when a saved JWT is unavailable. `vey --lyrics-auth-check`
checks for an unexpired saved JWT without printing it or verifying it with the server.


Native targets use the copied Rust Braccato renderer for letter sweeps/waves,
glow, word wobble, backing vocals, instrumental masks, wrapping and stage layout.
The browser retains the original JavaScript renderer and full RICS compiler.
The older JavaScript source and its 163 unmodified files are preserved. See
[the integration notes](src/braccato/README.md) and
[source provenance](third-party/BRACCATO-UPSTREAM.md).
Use the lyric tools drawer to switch between scrolling and **Сцена**, choose
reduced motion, or enable **Автопрокрутка** for plain lyrics. These preferences
are saved. The widget uses the browser animation frame clock while playing,
interpolates native playback samples and stops its frame loop when hidden or
paused. Playback updates do not rebuild lyrics or recompile themes. Native Vey
uses Rust's sampled playback clock and retained Slint models; no WebView2 lyric
startup or IPC is required. Arbitrary browser CSS/DOM extensions remain browser-only.

Provider requests now run concurrently and reuse HTTP connection pools. Old
automatic parser caches are refreshed for the new metadata model; previously
pasted custom lyrics remain available. `cargo run --example lyrics_bench`
regenerates the timing report in `docs/braccato-performance.json`.
