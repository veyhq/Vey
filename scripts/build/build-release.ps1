param([switch]$SkipBuild, [switch]$NoPack)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent

function Find-Upx {
    $candidates = @()
    $cmd = Get-Command upx -ErrorAction SilentlyContinue
    if ($cmd) { $candidates += $cmd.Source }
    if (${env:ProgramFiles(x86)}) {
        $candidates += (Join-Path ${env:ProgramFiles(x86)} 'Alternate\EXE Packer\bin\upx.exe')
    }
    if ($env:ProgramFiles) {
        $candidates += (Join-Path $env:ProgramFiles 'upx\upx.exe')
    }
    foreach ($path in $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) }) {
        $ver = (& $path --version 2>$null | Select-Object -First 1)
        if ($ver -match 'upx\s+(\d+)\.' -and [int]$Matches[1] -ge 4) { return $path }
    }
    return $null
}

Push-Location $projectRoot
try {
    if (-not $SkipBuild) {
        Push-Location tools/braccato-widget
        try {
            if (-not (Test-Path 'node_modules/esbuild')) {
                npm ci --no-audit --no-fund
                if ($LASTEXITCODE -ne 0) { throw 'Widget dependency install failed' }
            }
            npm run build
            if ($LASTEXITCODE -ne 0) { throw 'Widget build failed' }
        } finally { Pop-Location }
        cargo build --release --bin vey --locked
        if ($LASTEXITCODE -ne 0) { throw 'Release compilation failed' }
    }
    $binaryPath = Join-Path $projectRoot 'target/release/vey.exe'
    if (-not (Test-Path -LiteralPath $binaryPath)) { throw 'Release executable is missing' }
    if (-not $NoPack) {
        $upx = Find-Upx
        if ($upx) {
            & $upx -t $binaryPath *>$null
            if ($LASTEXITCODE -ne 0) {
                & $upx -9 -q $binaryPath
                if ($LASTEXITCODE -ne 0) { throw 'UPX compression failed' }
            }
        } else {
            Write-Warning 'UPX 4+ not found; packaging unpacked executable'
        }
    }
    $manifest = Get-Content Cargo.toml -Raw
    $version = [regex]::Match($manifest, '(?m)^version = "([^"]+)"').Groups[1].Value
    if (-not $version) { throw 'Package version is missing' }
    $packageName = "Vey-$version-windows-x64"
    $packagePath = Join-Path $projectRoot "dist/$packageName"
    New-Item -ItemType Directory -Force -Path $packagePath | Out-Null
    Copy-Item -LiteralPath $binaryPath -Destination (Join-Path $packagePath 'vey.exe') -Force
    Copy-Item -LiteralPath docs/guides/RELEASE.md -Destination (Join-Path $packagePath 'README.md') -Force
    Copy-Item -LiteralPath docs/guides/ACCOUNTS.md -Destination (Join-Path $packagePath 'ACCOUNTS.md') -Force
    Copy-Item -LiteralPath docs/guides/MUSIC-ACCOUNTS.md -Destination (Join-Path $packagePath 'MUSIC-ACCOUNTS.md') -Force
    Copy-Item -LiteralPath web/braccato/LICENSES.txt -Destination (Join-Path $packagePath 'THIRD-PARTY-LICENSES.txt') -Force
    $archivePath = Join-Path $projectRoot "dist/$packageName.zip"
    Remove-Item -LiteralPath $archivePath -Force -ErrorAction SilentlyContinue
    # Only the release payload ships. `vey.exe.WebView2` is the Edge profile the
    # app generates next to the executable at runtime (History, Cookies, Login
    # Data); running the packaged copy recreated it in dist/ and Compress-Archive
    # swept it into the ZIP. Keep it out of the archive without deleting the
    # local profile.
    $payload = @('vey.exe', 'README.md', 'ACCOUNTS.md', 'MUSIC-ACCOUNTS.md', 'THIRD-PARTY-LICENSES.txt')
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::Open($archivePath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($entry in $payload) {
            $source = Join-Path $packagePath $entry
            if (-not (Test-Path -LiteralPath $source)) { throw "Package payload is missing: $entry" }
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $source, "$packageName/$entry")
        }
    } finally {
        $archive.Dispose()
    }
    $hash = (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$archivePath.sha256" -Value "$hash  $packageName.zip" -Encoding ascii
    Write-Output "Release: $archivePath"
    Write-Output "SHA256: $hash"
} finally { Pop-Location }
