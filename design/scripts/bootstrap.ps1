<#
.SYNOPSIS
    Bootstrap and regenerate the Vey design folder.

.DESCRIPTION
    Scaffolds design/, copies brand assets from assets/, generates the boot
    splash and regenerates the token preview from assets/design-tokens.json.

    Steps:
      -Scaffold  Create or repair the design folder tree.
      -Assets    Copy logo, icons and fonts from assets/ into design/assets/.
      -Splash    Generate design/assets/splash/*.png (calls boot-splash.ps1).
      -Tokens    Regenerate design/mockups/token-preview.html.
      -Verify    Run the Rust token sync test (cargo test --locked --lib design_tokens).

    With no switches, -Scaffold, -Assets, -Splash and -Tokens run.

.EXAMPLE
    pwsh design/scripts/bootstrap.ps1
    pwsh design/scripts/bootstrap.ps1 -Assets -Splash
    pwsh design/scripts/bootstrap.ps1 -Verify
#>
[CmdletBinding()]
param(
    [switch]$Scaffold,
    [switch]$Assets,
    [switch]$Splash,
    [switch]$Tokens,
    [switch]$Verify,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'

if ($Help) {
    Get-Help $PSCommandPath -Full
    return
}

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot '..' '..')
$designRoot = Join-Path $repoRoot 'design'

$runAll = -not ($Scaffold -or $Assets -or $Splash -or $Tokens -or $Verify)
if ($runAll) {
    $Scaffold = $true
    $Assets = $true
    $Splash = $true
    $Tokens = $true
}

function Invoke-Scaffold {
    $directories = @(
        'scripts',
        'slint/mockups',
        'assets/logo',
        'assets/icons',
        'assets/fonts',
        'assets/splash',
        'mockups'
    )
    foreach ($relative in $directories) {
        New-Item -ItemType Directory -Force -Path (Join-Path $designRoot $relative) | Out-Null
    }
    Write-Host 'Scaffolded design/.'
}

function Invoke-Assets {
    $pairs = @(
        @{ Source = 'assets/vey-logo.png';                    Target = 'design/assets/logo/vey-logo.png' },
        @{ Source = 'assets/vey-logo-transparent.png';        Target = 'design/assets/logo/vey-logo-transparent.png' },
        @{ Source = 'assets/icons/*';                         Target = 'design/assets/icons' },
        @{ Source = 'assets/fonts/README.md';                 Target = 'design/assets/fonts/README.md' },
        @{ Source = 'assets/fonts/FFL.txt';                   Target = 'design/assets/fonts/FFL.txt' },
        @{ Source = 'assets/fonts/NotoSans-OFL.txt';          Target = 'design/assets/fonts/NotoSans-OFL.txt' },
        @{ Source = 'assets/fonts/OFL-NotoSansJP.txt';        Target = 'design/assets/fonts/OFL-NotoSansJP.txt' },
        @{ Source = 'assets/fonts/OFL-Roboto.txt';            Target = 'design/assets/fonts/OFL-Roboto.txt' }
    )

    foreach ($pair in $pairs) {
        $source = Join-Path $repoRoot $pair.Source
        $target = Join-Path $repoRoot $pair.Target
        if (-not (Test-Path -Path $source)) {
            Write-Warning "Skipped missing source: $($pair.Source)"
            continue
        }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $target) | Out-Null
        Copy-Item -Path $source -Destination $target -Recurse -Force
    }

    # Font binaries are materialized here rather than committed, so the design
    # folder does not duplicate ~12 MB of font data in git. The licences and
    # README above are tracked.
    $fontSource = Join-Path $repoRoot 'assets/fonts'
    $fontTarget = Join-Path $designRoot 'assets/fonts'
    if (Test-Path -LiteralPath $fontSource) {
        Get-ChildItem -LiteralPath $fontSource -File | Where-Object {
            $_.Extension -eq '.ttf' -or $_.Extension -eq '.otf'
        } | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $fontTarget $_.Name) -Force
        }
    }

    Write-Host 'Copied brand assets into design/assets/.'
}

function Invoke-Splash {
    $script = Join-Path $designRoot 'scripts/boot-splash.ps1'
    if (-not (Test-Path -LiteralPath $script)) {
        throw "Missing generator: $script"
    }
    & $script
}

function Get-TokenValue($entry) {
    return $entry.PSObject.Properties['$value'].Value
}

function Get-TokenType($entry) {
    return $entry.PSObject.Properties['$type'].Value
}

function Resolve-TokenRef {
    param($Ref, $Tokens)
    if ($Ref -match '^\{(.+)\}$') {
        $node = $Tokens
        foreach ($part in ($matches[1] -split '\.')) {
            $node = $node.PSObject.Properties[$part].Value
        }
        return Get-TokenValue $node
    }
    return $Ref
}

function Invoke-Tokens {
    $tokensPath = Join-Path $repoRoot 'assets/design-tokens.json'
    $outPath = Join-Path $designRoot 'mockups/token-preview.html'
    $tokens = Get-Content -Raw -LiteralPath $tokensPath | ConvertFrom-Json

    $sb = New-Object System.Text.StringBuilder
    [void]$sb.AppendLine('<!doctype html>')
    [void]$sb.AppendLine('<html lang="uk">')
    [void]$sb.AppendLine('<head>')
    [void]$sb.AppendLine('<meta charset="utf-8">')
    [void]$sb.AppendLine('<meta name="viewport" content="width=device-width, initial-scale=1">')
    [void]$sb.AppendLine('<title>Vey design tokens</title>')
    [void]$sb.AppendLine('<style>')
    [void]$sb.AppendLine('  :root { color-scheme: dark; }')
    [void]$sb.AppendLine('  body { margin: 0; padding: 32px; background: #101110; color: #f0f0ef; font-family: "Roboto", "Segoe UI", system-ui, sans-serif; }')
    [void]$sb.AppendLine('  h1 { font-size: 28px; margin: 0 0 4px; }')
    [void]$sb.AppendLine('  h2 { font-size: 13px; letter-spacing: 0.4px; text-transform: uppercase; color: #bdbeba; margin: 32px 0 12px; }')
    [void]$sb.AppendLine('  p.note { color: #a3a5a1; font-size: 13px; margin: 0 0 24px; }')
    [void]$sb.AppendLine('  .group { margin: 16px 0; }')
    [void]$sb.AppendLine('  .group-label { font-size: 12px; color: #a3a5a1; margin-bottom: 8px; }')
    [void]$sb.AppendLine('  .swatches { display: flex; flex-wrap: wrap; gap: 8px; }')
    [void]$sb.AppendLine('  .swatch { width: 132px; border-radius: 12px; overflow: hidden; border: 1px solid rgba(255,255,255,0.08); }')
    [void]$sb.AppendLine('  .chip { height: 64px; }')
    [void]$sb.AppendLine('  .meta { padding: 6px 8px; font-size: 11px; color: #bdbeba; background: #1e1f1e; }')
    [void]$sb.AppendLine('  .meta code { color: #f0f0ef; }')
    [void]$sb.AppendLine('  .row { display: flex; align-items: center; gap: 12px; margin: 6px 0; font-size: 13px; }')
    [void]$sb.AppendLine('  .box { height: 12px; background: #bfdc96; border-radius: 4px; }')
    [void]$sb.AppendLine('  footer { margin-top: 40px; color: #a3a5a1; font-size: 12px; }')
    [void]$sb.AppendLine('</style>')
    [void]$sb.AppendLine('</head>')
    [void]$sb.AppendLine('<body>')
    [void]$sb.AppendLine('<h1>Vey design tokens</h1>')
    [void]$sb.AppendLine('<p class="note">Generated from <code>assets/design-tokens.json</code> by <code>design/scripts/bootstrap.ps1 -Tokens</code>. Dark only.</p>')

    # Color groups
    [void]$sb.AppendLine('<h2>Color</h2>')
    foreach ($group in $tokens.primitive.color.PSObject.Properties) {
        [void]$sb.AppendLine('<div class="group">')
        [void]$sb.AppendLine("  <div class=""group-label"">$($group.Name)</div>")
        [void]$sb.AppendLine('  <div class="swatches">')
        foreach ($item in $group.Value.PSObject.Properties) {
            $value = Get-TokenValue $item.Value
            $label = "$($group.Name)/$($item.Name)"
            [void]$sb.AppendLine('    <div class="swatch">')
            [void]$sb.AppendLine("      <div class=""chip"" style=""background: $value""></div>")
            [void]$sb.AppendLine("      <div class=""meta"">$label <br><code>$value</code></div>")
            [void]$sb.AppendLine('    </div>')
        }
        [void]$sb.AppendLine('  </div>')
        [void]$sb.AppendLine('</div>')
    }

    # Semantic color aliases
    [void]$sb.AppendLine('<h2>Semantic color</h2>')
    [void]$sb.AppendLine('<div class="group">')
    [void]$sb.AppendLine('  <div class="swatches">')
    foreach ($item in $tokens.semantic.color.PSObject.Properties) {
        $raw = Get-TokenValue $item.Value
        $value = Resolve-TokenRef -Ref $raw -Tokens $tokens
        [void]$sb.AppendLine('    <div class="swatch">')
        [void]$sb.AppendLine("      <div class=""chip"" style=""background: $value""></div>")
        [void]$sb.AppendLine("      <div class=""meta"">$($item.Name) <br><code>$value</code></div>")
        [void]$sb.AppendLine('    </div>')
    }
    [void]$sb.AppendLine('  </div>')
    [void]$sb.AppendLine('</div>')

    # Dimension scales
    function Write-Scale {
        param($Title, $Scale)
        [void]$sb.AppendLine("<h2>$Title</h2>")
        foreach ($item in $Scale.PSObject.Properties) {
            $value = Get-TokenValue $item.Value
            $width = 0
            if ($value -match '^\d+') { $width = [int]$matches[0] }
            $bar = [Math]::Min(400, [Math]::Max(2, $width))
            [void]$sb.AppendLine('<div class="row">')
            [void]$sb.AppendLine("  <span style=""width: 110px; color: #bdbeba"">$($item.Name)</span>")
            [void]$sb.AppendLine("  <span class=""box"" style=""width: $($bar)px""></span>")
            [void]$sb.AppendLine("  <code style=""color: #f0f0ef"">$value</code>")
            [void]$sb.AppendLine('</div>')
        }
    }

    Write-Scale -Title 'Type scale' -Scale $tokens.primitive.fontSize
    Write-Scale -Title 'Spacing' -Scale $tokens.primitive.spacing
    Write-Scale -Title 'Radii' -Scale $tokens.primitive.radius
    Write-Scale -Title 'Metrics' -Scale $tokens.primitive.metric

    # Motion
    [void]$sb.AppendLine('<h2>Motion</h2>')
    foreach ($item in $tokens.primitive.duration.PSObject.Properties) {
        $value = Get-TokenValue $item.Value
        [void]$sb.AppendLine('<div class="row">')
        [void]$sb.AppendLine("  <span style=""width: 110px; color: #bdbeba"">$($item.Name)</span>")
        [void]$sb.AppendLine("  <code style=""color: #f0f0ef"">$value</code>")
        [void]$sb.AppendLine('</div>')
    }

    [void]$sb.AppendLine('<footer>Generated file — do not edit by hand. Re-run <code>pwsh design/scripts/bootstrap.ps1 -Tokens</code>.</footer>')
    [void]$sb.AppendLine('</body>')
    [void]$sb.AppendLine('</html>')

    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $outPath) | Out-Null
    Set-Content -LiteralPath $outPath -Value $sb.ToString() -Encoding UTF8
    Write-Host "Wrote $outPath"
}

function Invoke-Verify {
    Push-Location $repoRoot
    try {
        & cargo test --locked --lib design_tokens
        if ($LASTEXITCODE -ne 0) {
            throw "Token sync test failed with exit code $LASTEXITCODE."
        }
    }
    finally {
        Pop-Location
    }
}

if ($Scaffold) { Invoke-Scaffold }
if ($Assets) { Invoke-Assets }
if ($Splash) { Invoke-Splash }
if ($Tokens) { Invoke-Tokens }
if ($Verify) { Invoke-Verify }

Write-Host 'Design bootstrap complete.'
