# Port status and acceptance

This is a working rewrite in progress, not a claim of complete feature or pixel parity.
The TypeScript/Tauri source project was read as the reference and was not deleted.

| Area | Status |
|---|---|
| Native shell | Home, Explore, Library, Liked, Search, local Playlist, Settings, Now Playing, queue; eight interface languages, cover-derived tonal palette, bundled Roboto/Noto Sans JP and Lucide icons |
| Responsive layouts | Desktop, collapsed sidebar, tablet, compact mobile navigation; native fixture screenshot capture provided |
| Audio | Original threaded Rodio decoder including Opus; play/pause/seek/rate/volume, queue next/previous, repeat, shuffle, automatic advance, load errors |
| Library | Original recursive folder/file scan, metadata, artwork cache, deduplication and unavailable-source reporting |
| YTM | Original public search, clip pairing, suggestions service, browse, recommendations, stream resolution, ranged download/cache and file downloads |
| Local data | Likes, playlist create/delete/add/remove, history, sources, settings, JSON backup/restore and one-time allowlisted migration |
| Lyrics | LRC, enhanced timing, QRC, TTML, SRT/WebVTT, nested background vocals, translations, malformed-provider fallback, SSE alternatives, Unison, captions and LRCLib |
| Lyrics renderer | Copied Rust Braccato Slint component on native targets; preserved original JavaScript source and effects in the browser iframe; see NATIVE-BRACCATO.md |
| Themes | Native Rust Braccato sweep/glow/wave/stage behavior with Vey display settings; browser CSS/RICS and highlighted editor remain browser-only |
| JWT | Locally cached JWT and user-initiated verification; rejected credentials are invalidated. Silent renewal is unavailable. |
| Account boundary | Voice and Google session/account modules excluded. No embedded Google login, header import, cookie capture or account playlist/liked APIs |
| Web | Rust/WASM Slint canvas, browser audio, local file picker, durable local state, public network functions through same-origin Rust backend |

## Remaining parity work

- Public audio: both reported tracks failed with HTTP 403 during ranged download before 2026-10-21. The visionOS resolution path now downloads them completely and decodes their full durations; see [playback recovery](../guides/PLAYBACK-RECOVERY.md). Broader catalog coverage, the browser stream path and audible device playback remain unverified.
- Inline video surface adapters now exist for web, Windows, Android and Linux (optional FFmpeg). Browser fixture playback is checked separately from live streams and device acceptance; native playback acceptance is pending. See PLAYER-REFINEMENT.md.
- Android 0.1.5 requests runtime audio permission and scans MediaStore instead of a desktop Music folder. Native layout consumes status/navigation/cutout insets. SAF file/save dialogs, browser intents and device runtime acceptance remain; manual app-accessible paths are available. APK packaging checks do not establish device playback/permission behavior. See ANDROID-FIXES.md.
- The embedded challenge host is implemented for Windows, web and Android. Android device acquisition is pending runtime acceptance; Linux still needs a challenge host.
- Community CSS themes are executed by the upstream browser widget. Native targets use the Rust component's supported settings; arbitrary CSS/DOM extensions are browser-only. An exhaustive external-theme audit remains separate.
- Public album/artist/playlist detail navigation, continuation UX, all original context-menu/gesture shortcuts, download progress/cancellation and exhaustive settings parity remain.
- Browser metadata/artwork extraction from selected file bytes and complete web artwork parity remain. Browser file handles need reselection after page reload.
- The migration adapter preserves original supported preference records, but not every old setting has a matching native control. It does not read the old WebView profile automatically.
- Lyrics support timed translations and nested TTML backing vocals; not every provider-specific translation/romanization dialect is covered.
- Home shelves use local history or the library; original account-personalized home content is intentionally unavailable. Public Explore and radio are supported.

## Verification evidence

Recorded during implementation on Windows; see adjacent build/test logs in the workspace.

- Rust unit/fixture tests passed; final counts are recorded in `VERIFICATION.md`.
- Native audio-device smoke passed with a silent generated WAV: load, play, pause, seek, rate, volume, stop, and failed-load recovery.
- Live public YTM search returned songs/videos and paired real clips.
- Windows native screenshots generated at 1440×900, 900×900 and 390×844; reference data is fixed and separate from user state.
- Native UI was inspected through Windows UI Automation; the Library callback was exercised. Accessibility actions were subsequently added to custom controls.
- Rust/WASM compiled and bindings generated. The browser rendered the UI, accepted search input, returned 15 public tracks, and updated the player on selection. Browser checks found and fixed relative API URLs, an unsupported WASM clock, initial sizing, and a false startup error. Media download then failed upstream with HTTP 403 (historical; `screenshots/28-wasm-stream-error.png`). The 2026-10-21 native recovery in [PLAYBACK-RECOVERY.md](../guides/PLAYBACK-RECOVERY.md) does not re-verify this browser path.
- Android aarch64 library check and link succeeded with NDK 28.2.13676358; `adb devices` returned no devices. No Android runtime pass is claimed.
- Linux runtime/build was blocked: the installed Ubuntu WSL distribution failed to attach its missing `ext4.vhdx`. Linux CI is supplied but has not run here.
- Automatic Windows acquisition was verified against the official challenge and exchange service with a fresh auth cache (about three seconds, no manual paste). Contract/error handling is also covered by local HTTP fixtures.
- All 163 vendored Braccato source files match upstream commit `1e6b6954b1c18136274681a9bf4985efb2332b01` byte for byte. Browser checks verify original letter spans, Web Animations, stage duets, instrumental SVG, seeking, RICS, reduced motion, highlighted editing and mobile resizing. Native WebView2 diagnostics confirm rendering, stage and editor geometry; see the Braccato integration notes.

The screenshot comparison is a visual reference, not an automated assertion of pixel identity.

Reference caveat: the original file named `10-nowplaying-lyrics.png` actually shows Home. Its comparison row is not evidence of a matched before/after Now Playing state.
