# Vey UI Rework Spec — Android, Windows, Web

Status: audit complete (20 surfaces), implementation complete through Stage 3.
Source: working tree at version 0.1.49, including the unfinished responsive
rework already present there. Nothing here re-proposes work that already exists;
each item says what is still wrong or missing.

Two items are deliberately **not** implemented and are recorded as gaps rather
than silently dropped: SAF document pickers on Android (P2-9) and the Android
foreground service (P2-8). Both need manifest or entry-point changes that
cargo-apk 0.10 cannot express and that cannot be verified without a device. See
`docs/ANDROID-BUILD.md` for the exact blockers and the workaround for each.

## 1. Method

Twenty read-only audit agents, one surface each, over the same working tree.
This document deduplicates their reports, assigns priority, and turns each
finding into a concrete change with a file:line anchor. Findings are code facts,
not device reproductions: no Android device or emulator is attached to this
machine, so runtime behaviour is unverified and marked as such.

## 2. Already in the tree — build on it, do not redo

| Present | Anchor |
| --- | --- |
| Safe-area overrides + `Window.safe-area-insets` consumption | `ui/main.slint:71-78`, `601-606` |
| Android `Key.Back` handler | `ui/main.slint:109-118` |
| Dialog keyboard avoidance (`dialog-bottom`, `keyboard-top`) | `ui/main.slint:607-608`, `3120` |
| `compact-height`, `dock-roomy` / `dock-wide`, tablet two-column Settings | `ui/main.slint:576-590` |
| Synthetic-inset fixture + regenerated screenshots | `examples/android_layout.rs`, `docs/screenshots/android-insets-*` |
| Android download publishing | `src/android.rs::publish_audio`, `VeyBridge.java::publishAudio` |
| `src/lyrics_webview.rs` (untracked, in flight) | — |

## 3. Contracts

### Android — phone 320/360/390/430 portrait, 844×390 landscape, 900×900 tablet

1. **Back.** Hardware and gesture back navigate the in-app stack. Only at the
   root may it leave the app. No page may exit the app directly.
2. **IME.** When the soft keyboard is visible, the page viewport, the dock and
   any dialog stay above it. Nothing interactive may be covered.
3. **Touch.** Every interactive element is at least 44×44 dp. Sliders expose a
   ≥44 px hit band, not a 3 px strip.
4. **Safe area.** Content, dock and dialogs never sit under the status bar,
   gesture bar or a display cutout.
5. **Landscape.** Lyrics stay readable. No surface may collapse to a strip.
6. **Font scale.** The system font scale is honoured app-wide.

### Windows — 1440×900 at 100/125/150 % DPI, narrow 800–1180 px

1. **No clipping.** Header and player controls collapse or move into an
   overflow menu below ~1180 px; 125/150 % DPI is a first-class layout.
2. **Keyboard.** Full Tab traversal, Enter/Space activation, visible focus.
3. **Touch.** A touch device gets ≥44 px targets even at width ≥800 px.

### Web / WASM

1. **IME.** `visualViewport` deltas are published as virtual-keyboard insets so
   the same contract as Android holds.
2. **Safe area.** Keep reading CSS `env(safe-area-inset-*)`.

## 4. Findings register

Severity: **P0** ship blocker · **P1** high · **P2** polish.

### P0 — ship blockers

| ID | Anchor | Problem | Fix |
| --- | --- | --- | --- |
| P0-1 | `ui/main.slint:109-118` | `back-focus` is never focused, so `Key.Back` is unhandled and Android finishes the activity from every page. | Focus it in `init`; restore focus when a dialog closes. |
| P0-2 | `ui/main.slint:543-561` | `back-pressed()` is not a back stack: settings, search, explore, library, liked and home are no-ops, and the key is still accepted so the gesture is dead. | Keep a real route stack in the controller; pop on back; only root may exit. |
| P0-3 | `Cargo.toml:71-88`, `src/lib.rs:106` | No `configChanges` and no `enableOnBackInvokedCallback`. Rotation/theme/font change re-enters `android_main`, re-inits Slint and panics; on API 34+ the back callback is never dispatched. | Declare `configChanges`; patch the manifest for `enableOnBackInvokedCallback`; make `android_main` idempotent. |
| P0-4 | `ui/main.slint:586`, `3009`, `607-608` | `keyboard-top` / `keyboard-visible` are consumed only by dialogs. The page viewport and dock never react to the IME; with `adjustPan` they sit under the keyboard. | Subtract the keyboard from `page-viewport-height`; lift the dock reserve. |
| P0-5 | `src/web.rs:87-94`, `web/bridge.js:495-500` | WASM publishes only safe-area insets. `visualViewport` is never read, so the browser IME covers the page. | Publish `visualViewport` height/top deltas into the existing `virtual-keyboard-*-override` properties. |
| P0-6 | `ui/main.slint:3022-3048` | The mobile seek target is a 3 px strip. The 6 px band reserved by `mobile-progress-height` falls through to the lyrics tap layer. | Reserve a 44 px hit band; draw the 3 px visual track centred inside it. |
| P0-7 | `ui/main.slint:598-600` | `mobile` and `compact-height` derive from `root.height`, so the IME and split-screen flip the layout between phone and desktop. | Derive from the safe-area-adjusted viewport, and never from the raw window height when the keyboard is visible. |
| P0-8 | `ui/main.slint:108`, `609-610` | `TouchStyle.mobile` is overwritten from width, so a 900×900 Android tablet and touch Windows get 40 px Actions and a 42 px Transport. | Drive it from `root.mobile \|\| root.android-platform`. |
| P0-9 | `ui/main.slint:2779-2823`, `2577-2644` | Landscape 844×390 has no branch anywhere in `ui/`. The sheet chrome (tab bar 42 + card 190 + spacing) leaves the lyrics viewport ≈14 px. | Add an explicit landscape layout for the mobile player: card and lyrics side by side, drag handle and chrome hidden. |

### P1 — high

| ID | Anchor | Problem | Fix |
| --- | --- | --- | --- |
| P1-1 | `ui/main.slint:713-824` | Desktop header is a fixed ~1408 px row. At 125/150 % DPI and long DE/JA strings it overflows off-screen; nothing clips, shrinks or overflows. | Compact header below ~1180 px, `clip: true`, shrinking/eliding actions, overflow menu. |
| P1-2 | `ui/main.slint:2041-2155`, `2086-2093` | Library ignores `root.tablet`; bulk row of six Actions overflows at 900–1180 px. | Tablet two-column collections; wrap or menu the bulk row below 1180 px. |
| P1-3 | `ui/main.slint:2044`, `2058`, `2081`; `ui/controls.slint:44,51` | Fixed 40/30 px containers hold 44 px Actions; icons misalign and hit areas overlap the next row. | Size containers to ≥44 px or set `comfortable: false`. |
| P1-4 | `ui/main.slint:3167-3177` | `dialog-focus` is a sibling of the sheet, not an ancestor. Once a field takes focus, Back/Escape never reaches it. | Wrap the sheet content in the focus scope; accept `Key.Escape` too. |
| P1-5 | `ui/main.slint:596`, `594`, `3179` | `dialog-available-height` can resolve below the footer in landscape + IME, giving a negative `ScrollView` and a footer painted over an unclipped sheet. | Floor the lower bound at `dialog-footer-height`; clamp sheet height; `clip: true`. |
| P1-6 | `ui/main.slint:2145-2152`; `src/app.rs:931-997`, `1936-1939` | Explore and Search have no loading/error state. Stale rows persist during refresh; the empty CTA says "Пошук музики" but calls refresh. | Add `catalog-loading` / `catalog-failed` / `search-loading` / `search-failed`; clear rows on browse start; correct the CTA. |
| P1-7 | `ui/controls.slint` (all) | Every interactive control is a bare `TouchArea`: no `focusable`, no `key-pressed`, no focus ring. Windows and browser have no keyboard operation; TalkBack focus is unreliable. | Add `FocusScope`/`focusable` + Enter/Space, and a `has-focus` ring token. |
| P1-8 | `ui/tokens.slint:33-55` | `space-*` and all `metric-*` tokens have zero usages; 20+ hardcoded `rgba`/`px` values bypass the token layer. | Wire tokens into sidebar/header/dock; replace literals; add a focus-ring token. |
| P1-9 | `ui/controls.slint:177`, `ui/home-feed.slint:101,104`, `ui/stage-navigator.slint:31` | Contrast failures: placeholder icon 2.05:1, home play icon 1.64:1, stage dot 1.00:1. | Raise foreground tokens or darken the container; add a contrast test. |
| P1-10 | `ui/main.slint:126` | `default-font-size: 14px` is a constant binding that overrides the Android platform default `14 × fontScale`; every size is absolute px. | Drop the constant; move to `rem` so the platform scale applies. |
| P1-11 | `ui/main.slint:2328` | Desktop player header clips at 150 % DPI; content is fixed at 688 px with no auto-collapse. | Auto-collapse the sidebar below ~1180 px; let the header actions move into the tools menu. |
| P1-12 | `ui/main.slint:2758`; `src/native_lyrics.rs:733` | Mobile lyric size remaps only when `lyric-size == 48`; a persisted 56/72 is used verbatim on a 320–430 px screen. | Clamp by viewport in one shared helper. |
| P1-13 | `ui/main.slint:2185`, `3302-3312`; `ui/controls.slint:278-281` | Mobile queue/playlist rows cannot remove an item; the overflow dialog offers "Прибрати з бібліотеку", which hides the track library-wide. | Add route-aware "Прибрати з черги" / "Прибрати зі списку"; hide library-remove on those routes. |

### P2 — polish

| ID | Anchor | Problem | Fix |
| --- | --- | --- | --- |
| P2-1 | `ui/main.slint:967`, `991-1252`, `1971-2006` | Home renders only `HomeFeed`; hero, layouts 4/5, recommendations and quick shelf are unreachable dead branches. | Move them into `home-scroll` or delete them. |
| P2-2 | `ui/home-feed.slint:53-65` | HomePreview advertises six compositions; Rust only reorders shelves, so layouts 0/3/4/5 render the default list; skeleton is 600 px wide on a 272 px phone. | Implement each variant or trim the picker; make the skeleton fluid. |
| P2-3 | `ui/lyrics-settings.slint:39,44` | Key `Відстань до романізації та перекладу` is missing from `locales/catalog.tsv`, so it stays Ukrainian in seven locales. | Add the eight-column row. |
| P2-4 | `src/i18n.rs:130-137` | The i18n test scans only six UI files; plural forms are hardcoded (`" композицій"`). | Broaden the scan; use the catalog plural forms. |
| P2-5 | `ui/navigation-streaks.slint`, `Artwork.tone`, `metric-player-height` | Dead code. | Delete. |
| P2-6 | `ui/main.slint:164-165`, `531` | Camera duration is forced to 0 ms while `mobile-sheet` is true, so leaving lyrics for another page hard-cuts and leaves `page-phase == 2` until the timer fires. | Gate the override on the actual sheet-open state, not the closing animation. |
| P2-7 | `ui/main.slint:2654-2662` | Player-queue `SongRow` has no `more-clicked` binding, so queue actions are unreachable from the player. | Bind it to the same track-actions dialog. |
| P2-8 | `android/java/app/vey/VeyBridge.java:46-70` | Downloads land in the app-external dir plus a MediaScanner scan, but no MediaStore insert; no `POST_NOTIFICATIONS`, `setSessionActivity`, artwork or foreground service. | Insert into MediaStore; add the notification permission and session activity. Foreground service left as a documented gap. |
| P2-9 | `src/dialogs.rs`; `src/android.rs:300-370` | `FileDialog` stubs return `None`; `audio_paths()` misses removable volumes. | SAF selection left as a documented gap; removable volumes enumerated. |

## 5. Design system decisions

1. **Tokens are the only source of spacing, radii and control metrics.** The
   generator in `assets/design-tokens.json` must be reproducible and checked by
   a test; `tokens.slint` is regenerated, never hand-edited. Fix the JSON drift
   (`lg` 28 vs 16, `radius.md` 20 vs 12) first.
2. **Touch is a platform property, not a width.** `TouchStyle.mobile` comes from
   the OS plus `android-platform`, never from a breakpoint.
3. **Typography is rem-based.** Remove `default-font-size: 14px`; one root scale
   drives every size so Android font scale works.
4. **Focus is a first-class state.** Every interactive control is focusable,
   activates on Enter/Space and shows a visible ring.
5. **Landscape is a layout, not a compact phone.** Explicit `width > height`
   branches; no surface depends on `compact-height` alone.
6. **Contrast is enforced.** Body text ≥4.5:1, large text and UI affordances
   ≥3:1, checked by a test over the token palette.

### Contracts established by this implementation

These are the decisions a later change must not quietly undo.

| Contract | Where |
| --- | --- |
| Back stack lives in Slint, driven by `changed active-view` into a `view-history` array; Rust only receives `back-pressed()`. | `ui/main.slint`, `src/app.rs`, `src/web.rs` |
| `default-font-size` is `0px` on Android so Slint falls back to the platform default (`14 × fontScale`); every size is a `rem` literal. `rem` is rejected inside a global component, so `Tokens` stays in px. | `ui/main.slint`, `ui/tokens.slint` |
| Plurals go through `I18n.np(count, one, few, many)`, which returns `"<count> <form>"`. Ukrainian is computed in Slint because `tr` short-circuits the default locale; the other seven locales defer to `i18n::plural`, which also returns the count. Call sites never assemble the suffix. | `ui/i18n.slint`, `src/i18n.rs` |
| The player's up-next list is the queue, not `state.visible`. Rows set `track-action-route` / `track-action-from-queue`; `on_library_track_action` resolves from `a.queue.tracks` when the flag is set. | `ui/main.slint`, `src/app.rs`, `src/web.rs` |
| Every interactive control owns a `FocusScope` below its `TouchArea` with `focus-on-click: false`, accepts Enter/Space, and draws a ring from `Tokens.focus-ring`. | `ui/controls.slint`, `ui/tokens.slint` |
| The sidebar auto-collapses below 1180 px unless manually toggled; the player header collapses below 1120 px of content width. | `ui/main.slint` |
| The token scale is one source: `assets/design-tokens.json` → `tokens.slint` + `assets/design-tokens.css`, checked by `src/design_tokens.rs`. | `src/design_tokens.rs` |
| `i18n::install` is the only catalog entry point for native, web and tests. | `src/i18n.rs` |
| Android bridge: MediaStore insert with a pending row and a legacy fallback; notification permission at startup; session activity and cover art on the media notification; removable volumes on API 30+. | `android/java/app/vey/VeyBridge.java`, `src/android.rs`, `Cargo.toml` |

## 6. Implementation stages

### Stage 0 — platform correctness (P0)

| Change | Files |
| --- | --- |
| 0.1 Focus `back-focus` on init; restore on dialog close | `ui/main.slint:108-118`, `620` |
| 0.2 Real route stack: `callback back-pressed()` handled in the controller; pop, no-op at root | `ui/main.slint:543-561`, `src/app.rs:23-62`, `1892-1935` |
| 0.3 `configChanges` + idempotent `android_main` + `enableOnBackInvokedCallback` | `Cargo.toml:71-88`, `src/lib.rs:106` |
| 0.4 IME-aware page viewport and dock reserve | `ui/main.slint:586`, `580-581`, `3009` |
| 0.5 WASM `visualViewport` → `virtual-keyboard-*-override` | `src/web.rs:87-94`, `web/bridge.js` |
| 0.6 44 px seek hit band | `ui/main.slint:576-580`, `3022-3048`, `3098-3104` |
| 0.7 `TouchStyle.mobile` from platform | `ui/main.slint:108`, `609-610` |
| 0.8 Landscape player layout | `ui/main.slint:2577-2644`, `2779-2823` |

### Stage 1 — layout robustness (P1-1 … P1-6, P1-11, P1-13)

Header collapse, library tablet + bulk wrap, container heights, dialog focus
and height, Explore/Search states, desktop DPI collapse, lyric size clamp,
route-aware row actions.

### Stage 2 — design system (P1-7 … P1-10, P1-12)

Token generator + test, focus/keyboard on every control, contrast fixes,
rem typography.

### Stage 3 — cleanup (P2)

Dead branches, i18n key and test coverage, Android bridge gaps.

All three stages are implemented. Stage 0.3 is partial: `configChanges` and
idempotent `android_main` are done, `enableOnBackInvokedCallback` is not
expressible through cargo-apk metadata (see `docs/ANDROID-BUILD.md`).

## 7. Verification

| Check | Command | Covers |
| --- | --- | --- |
| Native layout fixture | `cargo run --locked --example android_layout` | Insets, dock, dialog, IME, landscape, touch bands |
| Unit and integration | `cargo test --locked --lib --tests` | Controller, tokens, i18n |
| Browser build | `cargo check --locked --lib --target wasm32-unknown-unknown` | WASM bridge changes |
| Native build | `cargo build --locked` | Windows |
| Android library | `cargo check --locked --target aarch64-linux-android --lib` | Android bridge and controller changes |
| Android package | `cargo apk build --lib --target aarch64-linux-android` | DEX, manifest merge, signing, alignment |

`examples/android_layout.rs` grew cases for: the 840 px tablet column cap,
the landscape player sheet, the page-with-IME viewport, the 44 px seek band,
the touch-target minimums, desktop compact widths and the collapsed player
header. Each case asserts geometry, not pixels. It now runs 30 cases.

Current results: 294 lib/integration tests pass (11 ignored), the Android
`--lib` check is clean, `cargo apk build --lib` produces a signed and
alignment-verified APK whose manifest carries `POST_NOTIFICATIONS` and the
full `configChanges` set, and the WASM check is clean.

**Not verifiable here:** real-device back/gesture dispatch, IME behaviour,
rotation, font scale, TalkBack, notification display and SAF. No device or
emulator is attached. These stay open and must be accepted on hardware before
release.

## 8. Out of scope

- Braccato/WebView2 renderer fallback behaviour (separate lyric workstream).
- Linux and macOS platform shells.
- Feature work from `.agent/tasks.md` (clip renderer, browser metadata, SAF
  import/export) unless a Stage 3 item unblocks it.
