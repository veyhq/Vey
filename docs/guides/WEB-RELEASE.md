# Web Release Guide

This guide covers building the WASM player in `vey/` and publishing its
shell through `vey-web` at `/app/*`. It also applies, with the
alternative steps in the last section, to the standalone web package
produced by `scripts/build/package-web.ps1`.

## 1. Build the WASM bundle

From the `vey/` checkout:

```powershell
powershell -File scripts/build/build-web.ps1
```

Add `-Debug` for a debug build. The script installs the
`wasm32-unknown-unknown` target if needed, builds the library with
Cargo (`--locked`), runs `wasm-bindgen --target web`, and writes the
generated JS/WASM bindings to `vey/web/pkg/` (ignored via
`/web/pkg/` in `vey/.gitignore`).

Local smoke test of the native web server:

```powershell
cargo run -- --web-server
# open http://127.0.0.1:4173
```

The static shell files that ship alongside `pkg/` (`index.html`,
`bridge.js`, `account.js`, `artwork-fetch.js`, `video-surface.js`,
logo/mark SVGs and PNG) live in `vey/web/`. `vey/web/pkg/` itself is
build output only.

## 2. Sync to `vey-web/public/app`

`vey-web` serves the player shell from `vey-web/public/app/` (the
`/app/*` routes in `vey-web/src/index.ts`). Copy, from `vey/web/` into
`vey-web/public/app/`:

- every shell file in `vey/web/` (HTML/JS/SVG/PNG listed above), and
- the whole generated `vey/web/pkg/` directory into
  `vey-web/public/app/pkg/`, **except** that the single-file
  `vey_bg.wasm` must be replaced by the chunked form described below
  when the bundle is too large for a single Cloudflare Workers static
  asset.

A dedicated sync script (`scripts/build/sync-web.ps1`) may be added
for this step; until it exists, perform the copy manually (for
example with `Copy-Item -Recurse`) and keep any extra files already
present in `vey-web/public/app/` (such as `braccato/` and
`player-motion.js`, which are not in `vey/web/`) intact — do not
delete `vey-web/public/app/` wholesale.

### Chunked WASM manifest

Cloudflare Workers has per-file size limits, so a large
`vey_bg.wasm` is served in parts. `vey-web/src/index.ts`
(`serveChunkedWasm`, reached for `GET /app/pkg/vey_bg.wasm`) expects
`vey-web/public/app/pkg/vey_bg.wasm.manifest.json` with this shape:

```json
{
  "totalBytes": 12345678,
  "parts": [
    { "name": "vey_bg.wasm.part0", "bytes": 4194304 },
    { "name": "vey_bg.wasm.part1", "bytes": 4194304 }
  ]
}
```

Rules the server relies on:

- `parts[i].name` is fetched from `/app/pkg/<name>` and streamed in
  order; the concatenation of all parts must equal the original
  `vey_bg.wasm` bytes.
- `totalBytes` is the length of the reassembled WASM and is sent as
  `Content-Length` (the manifest's `parts[].bytes` are per-part
  sizes; their sum should equal `totalBytes`).
- If the manifest is absent or not OK, the server falls back to
  fetching `/app/pkg/vey_bg.wasm` directly as a single asset.

So, when chunking: split the built `vey_bg.wasm` into sequential
part files under `vey-web/public/app/pkg/`, write the manifest with
the true `totalBytes` and each part's byte count, and remove (or do
not deploy) the unchunked `vey_bg.wasm` from `public/app/pkg/` so the
manifest path is the one used. `vey.js` and `vey_bg.wasm.d.ts` (if
generated) stay in `public/app/pkg/` unchanged.

## 3. Verify the sync

Before deploying, confirm the shell files in the two trees are
identical (hashes) — drift here is the usual cause of a broken
`/app` page:

```powershell
# PowerShell, from the workspace root (lemon-ay/)
$files = Get-ChildItem vey/web -File
foreach ($f in $files) {
    $dst = "vey-web/public/app/$($f.Name)"
    if (-not (Test-Path $dst)) { "MISSING  $dst"; continue }
    $a = (Get-FileHash $f.FullName -Algorithm SHA256).Hash
    $b = (Get-FileHash $dst -Algorithm SHA256).Hash
    if ($a -ne $b) { "DIFF     $($f.Name)" } else { "OK       $($f.Name)" }
}
```

Also verify the chunked bundle, if used: the concatenated parts in
`vey-web/public/app/pkg/` must hash to the same SHA-256 as the built
`vey/web/pkg/vey_bg.wasm`, and `totalBytes` must equal its length.

## 4. Deploy via `vey-web`

From the `vey-web/` checkout:

```powershell
npm --prefix vey-web run typecheck
cmd /c "cd vey-web && npx wrangler deploy --dry-run"   # preview only
npm --prefix vey-web run deploy                        # wrangler deploy
```

After deploying, open the deployed `/app/` URL and check the player
loads (notably that `/app/pkg/vey_bg.wasm` streams the reassembled
WASM with `Content-Type: application/wasm`).

## 5. Standalone web package (alternative)

`scripts/build/package-web.ps1` (run from `vey/`, `-SkipBuild` to
reuse an existing `web/pkg/`) builds the WASM bundle, stages
`vey/web/` plus this guide as `README.md` **when present** (the copy
is conditional, so a missing guide does not fail packaging), a
`SOURCE-COMMIT.txt`, and `start-web.ps1` / `start-web.sh` launchers
for the native binary's `--web-server`, then writes
`dist/Vey-<version>-web.zip` with a `.sha256` sidecar. This package
is self-contained and does not go through `vey-web`/Cloudflare.
