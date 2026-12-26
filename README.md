# Vey

Vey is a native desktop + Android music player built on one shared Rust core.
Its C11 engine and services live in sibling repositories at the workspace root;
the Svelte client and Cloudflare Worker live in the sibling `vey-web/` checkout.

## Layout

| Path | Role |
| --- | --- |
| `Cargo.toml`, `src/`, `tests/` | Root Rust package `vey` (library + `vey` binary) - shared core, playback, lyrics, themes, auth, platform glue |
| `desktop/` | Desktop Slint UI (`ui/*.slint`) and its `crates/vey-ui` build crate |
| `android/` | Android client (`su.vey.app`): Kotlin, Jetpack Compose, Media3 ExoPlayer |
| `assets/` | Shared icons, fonts, logos, design tokens, lyric themes and YTM bookmarklet |
| `locales/` | 8-language UI catalog (`catalog.tsv`) |
| `bridge/` | Shared C ABI bridge (`vey_bridge`) over the C engine for desktop and Android |
| `../fast-opus/`, `../fast-tube/`, `../vey-fw/` | Shared C11 audio, YouTube and framework libraries |
| `../vey-lrc/` | C11 lyrics pipeline and Rust compatibility crate |
| `../vey-theme-engine/` | Shared theme presets and JavaScript validator |
| `../services/` | C11 services: gateway (4173), lyrics (4174), YTM (4175), library (4176) |
| `third_party/` | Shared C workspace dependencies: yyjson, zlib, libcurl and QuickJS-ng |
| `third-party/` | Vendored Rust crates: `braccato-rust`, `yt-rust` |
| `scripts/`, `docs/`, `.github/` | Build, packaging, verification helpers and release workflows |

The web client lives in the sibling `vey-web/` repository (`vey-web/app` is the
Svelte 5 source, `vey-web/public/app` is the deployed bundle).

## Build

- Rust desktop app (run from `vey/`): `cargo check --all-targets --locked`,
  `cargo test --locked`, `cargo build --locked --release --bin vey`. Output:
  `target/release/vey.exe` on Windows. `target/` and `Cargo.lock` stay at the root.
- C engine, bridge and services (run from the workspace root):
  `cmake -S . -B build -G "Visual Studio 17 2022" -A x64`,
  `cmake --build build --config Release`,
  `ctest --test-dir build -C Release --output-on-failure`.
- Android (run from `vey/android/`): `gradlew.bat assembleDebug` with JDK 17 and
  Android SDK 36 (`android/README.md`).

Build and packaging helpers live in `scripts/build/` (`build-release.ps1`,
`build-linux.sh`, `build-android.ps1`, `prepare-linux-user-deps.sh`). The full
verification script is `scripts/check-vey-lrc.ps1`.
