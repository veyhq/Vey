param(
    [switch]$SkipBuild,
    [switch]$Debug,
    [int]$MaxPartMiB = 20
)
$ErrorActionPreference = 'Stop'
# Builds the WASM player (unless -SkipBuild) and syncs vey/web + web/pkg
# into ../vey-web/public/app, chunking vey_bg.wasm into manifest parts
# (<25MiB each) that vey-web/src/index.ts serveChunkedWasm stitches back.
$veyRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$webRoot = Join-Path (Split-Path $veyRoot -Parent) 'vey-web'
$srcWeb = Join-Path $veyRoot 'web'
$pkgSrc = Join-Path $srcWeb 'pkg'
$appDir = Join-Path $webRoot 'public/app'
$pkgDst = Join-Path $appDir 'pkg'

if (-not (Test-Path $appDir)) { throw "Target app dir not found: $appDir" }

if (-not $SkipBuild) {
    $buildScript = Join-Path $PSScriptRoot 'build-web.ps1'
    if ($Debug) { & $buildScript -Debug } else { & $buildScript }
    if ($LASTEXITCODE -ne 0) { throw 'WASM build failed' }
}
if (-not (Test-Path (Join-Path $pkgSrc 'vey_bg.wasm'))) {
    throw "WASM bundle missing at $pkgSrc - run build-web.ps1 first"
}

# 1) Shell files: copy everything except pkg/ itself.
Get-ChildItem $srcWeb -File | ForEach-Object {
    Copy-Item $_.FullName (Join-Path $appDir $_.Name) -Force
}
# Remove stale trees that no longer ship in the native-Slint shell.
foreach ($stale in @('braccato')) {
    $p = Join-Path $appDir $stale
    if (Test-Path $p) { Remove-Item $p -Recurse -Force }
}
$legacy = Join-Path $appDir 'player-motion.js'
if (Test-Path $legacy) { Remove-Item $legacy -Force }

# 2) pkg/: JS glue copied RECURSIVELY (wasm-bindgen emits snippets/<hash>/web/*.js
#    that vey.js statically imports — a flat copy 404s the whole module graph);
#    the wasm itself is replaced by manifest parts.
New-Item -ItemType Directory -Force -Path $pkgDst | Out-Null
# NOTE: never prune old snippet hash dirs. A browser may hold a cached vey.js
# from the previous deploy whose content-hashed snippet paths must keep
# resolving until every client has picked up the new glue (the old pruning
# caused black screens: cached glue importing deleted snippet modules).
Get-ChildItem $pkgSrc -Recurse -File | Where-Object {
    $_.Name -notmatch '^vey_bg\.wasm(\.manifest\.json)?$' -and $_.Name -notlike 'vey_bg.wasm.*.part'
} | ForEach-Object {
    $rel = $_.FullName.Substring($pkgSrc.Length).TrimStart('\', '/')
    $dest = Join-Path $pkgDst $rel
    $destDir = Split-Path $dest -Parent
    if (-not (Test-Path $destDir)) { New-Item -ItemType Directory -Force -Path $destDir | Out-Null }
    Copy-Item $_.FullName $dest -Force
}
Get-ChildItem $pkgDst -File | Where-Object { $_.Name -eq 'vey_bg.wasm' -or $_.Name -like 'vey_bg.wasm.*' } | ForEach-Object {
    Remove-Item $_.FullName -Force
}
$wasm = Join-Path $pkgSrc 'vey_bg.wasm'
$bytes = [System.IO.File]::ReadAllBytes($wasm)
$maxPart = $MaxPartMiB * 1MB
$parts = @()
$offset = 0
$index = 0
while ($offset -lt $bytes.Length) {
    $take = [Math]::Min($maxPart, $bytes.Length - $offset)
    $name = "vey_bg.wasm.part$index"
    $chunk = New-Object byte[] $take
    [Array]::Copy($bytes, $offset, $chunk, 0, $take)
    [System.IO.File]::WriteAllBytes((Join-Path $pkgDst $name), $chunk)
    $parts += @{ name = $name; bytes = $take }
    $offset += $take
    $index++
}
$manifest = @{ totalBytes = $bytes.Length; parts = $parts } | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText((Join-Path $pkgDst 'vey_bg.wasm.manifest.json'), $manifest)

# 3) Verify: stitched parts must hash-identically reconstruct the source wasm,
#    and every synced shell file must match its source hash.
$stitched = Join-Path $env:TEMP "vey-stitch-check-$PID.wasm"
$out = [System.IO.File]::OpenWrite($stitched)
foreach ($part in $parts) {
    $b = [System.IO.File]::ReadAllBytes((Join-Path $pkgDst $part.name))
    $out.Write($b, 0, $b.Length)
}
$out.Close()
$srcHash = (Get-FileHash $wasm -Algorithm SHA256).Hash
$stitchedHash = (Get-FileHash $stitched -Algorithm SHA256).Hash
Remove-Item $stitched -Force
if ($srcHash -ne $stitchedHash) { throw 'WASM chunk stitch check FAILED (hash mismatch)' }
$drift = @()
Get-ChildItem $srcWeb -File | ForEach-Object {
    $dst = Join-Path $appDir $_.Name
    if (-not (Test-Path $dst) -or (Get-FileHash $_.FullName -Algorithm SHA256).Hash -ne (Get-FileHash $dst -Algorithm SHA256).Hash) {
        $drift += $_.Name
    }
}
if ($drift.Count -gt 0) { throw "Shell sync drift after copy: $($drift -join ', ')" }
# 4) Verify every static import of pkg/vey.js resolves under public/app.
$veyJs = Get-Content (Join-Path $pkgDst 'vey.js') -Raw
$missingImports = @()
foreach ($m in [regex]::Matches($veyJs, "from\s+'\./([^']+)'")) {
    $target = Join-Path $pkgDst $m.Groups[1].Value
    if (-not (Test-Path $target)) { $missingImports += $m.Groups[1].Value }
}
if ($missingImports.Count -gt 0) { throw "vey.js imports missing in public/app/pkg: $($missingImports -join ', ')" }
Write-Output "Synced vey/web -> vey-web/public/app ($($parts.Count) wasm part(s), $($bytes.Length) bytes, stitch hash OK, imports OK)"
