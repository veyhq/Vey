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
    $docs = @(
        @{ Source = 'docs/guides/RELEASE.md'; Name = 'README.md' },
        @{ Source = 'docs/guides/ACCOUNTS.md'; Name = 'ACCOUNTS.md' },
        @{ Source = 'docs/guides/MUSIC-ACCOUNTS.md'; Name = 'MUSIC-ACCOUNTS.md' }
    )
    $payload = @('vey.exe')
    foreach ($doc in $docs) {
        if (Test-Path -LiteralPath $doc.Source -PathType Leaf) {
            Copy-Item -LiteralPath $doc.Source -Destination (Join-Path $packagePath $doc.Name) -Force
            $payload += $doc.Name
        }
    }
    if ($payload -notcontains 'README.md') {
        Set-Content -LiteralPath (Join-Path $packagePath 'README.md') -Value @"
Vey $version (Windows x64)

Native Rust + Slint music player with synchronized lyrics.
Run vey.exe. The desktop client targets the C service stack (svc-gateway on 127.0.0.1:4173) for search, streaming, lyrics and library.
"@ -Encoding utf8
        $payload += 'README.md'
    }
    $archivePath = Join-Path $projectRoot "dist/$packageName.zip"
    Remove-Item -LiteralPath $archivePath -Force -ErrorAction SilentlyContinue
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
