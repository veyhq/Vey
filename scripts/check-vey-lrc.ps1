param(
    [switch]$Screenshots
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$veyDir = Join-Path $root 'vey'
$lrcDir = Join-Path $root 'vey-lrc'

function Run-Step($Label, [scriptblock]$Block) {
    Write-Host "==> $Label"
    & $Block
    if ($LASTEXITCODE -ne 0) {
        throw "Step failed ($LASTEXITCODE): $Label"
    }
}

Run-Step 'vendored vey-lrc Rust crate tests' {
    cargo test --manifest-path (Join-Path $lrcDir 'Cargo.toml') --locked
}

Run-Step 'vey desktop cargo check --all-targets --locked' {
    cargo check --manifest-path (Join-Path $veyDir 'Cargo.toml') --all-targets --locked
}

Run-Step 'vey desktop full test suite --locked' {
    cargo test --manifest-path (Join-Path $veyDir 'Cargo.toml') --locked
}

if ($Screenshots) {
    Run-Step 'vey desktop lyrics visual snapshots' {
        $shotDir = Join-Path $env:TEMP 'vey-lyrics-verify'
        Remove-Item $shotDir -Recurse -Force -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force -Path $shotDir | Out-Null
        $prevDir = $env:VEY_SCREENSHOT_DIR
        $prevOnly = $env:VEY_SCREENSHOT_ONLY
        try {
            $env:VEY_SCREENSHOT_DIR = $shotDir
            $env:VEY_SCREENSHOT_ONLY = 'lyrics'
            cargo run --manifest-path (Join-Path $veyDir 'Cargo.toml') -- --screenshots
        } finally {
            if ($null -eq $prevDir) { Remove-Item Env:VEY_SCREENSHOT_DIR -ErrorAction SilentlyContinue } else { $env:VEY_SCREENSHOT_DIR = $prevDir }
            if ($null -eq $prevOnly) { Remove-Item Env:VEY_SCREENSHOT_ONLY -ErrorAction SilentlyContinue } else { $env:VEY_SCREENSHOT_ONLY = $prevOnly }
        }
        Get-ChildItem $shotDir -Filter *.png | Select-Object Name, Length | Format-Table -AutoSize
    }
}

Write-Host "ALL CHECKS PASSED"
