# Vey Desktop

Desktop shell for **Rust 2021 + Slint 1.18** (Windows / Linux / macOS).

## Layout

```
desktop/
  ui/               .slint desktop views, platform chrome and shared design tokens
  crates/vey-ui/    Slint compiler glue: builds ui/main.slint into generated Rust
```

The Rust core in `vey/src/`, assets, locales and the shared FFI bridge live in
the `vey/` checkout. The C11 engine, lyrics pipeline, theme presets and services
live in sibling repositories at the workspace root. `Cargo.toml` at `vey/`
defines the `vey` package (binary + library) and workspace member
`desktop/crates/vey-ui`.

## Build and check

Run from `vey/`:

```sh
cargo check --all-targets --locked
cargo test --locked
cargo build --locked --release --bin vey
```

Release packaging scripts live in `vey/scripts/build/`:

- `build-release.ps1` - Windows x64 zip (`dist/Vey-<version>-windows-x64.zip`)
- `build-linux.sh` - Linux tarball + `.deb` (`dist/Vey-<version>-linux-<arch>.*`)

## Runtime

The client uses the shared C service stack (`../vey-fw`, `../fast-tube`,
`../vey-lrc`, `../services`, `../fast-opus`); the local gateway listens on
`http://127.0.0.1:4173` by default. The Rust `vey-lrc` crate is the desktop
compatibility layer for the keyless lyrics pipeline.

Design tokens: `assets/design-tokens.json` is the source; `assets/design-tokens.css` and `desktop/ui/shared/tokens.slint` are kept in sync (enforced by `design_tokens` unit tests).
