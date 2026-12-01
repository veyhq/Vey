<#
.SYNOPSIS
    Generate the Vey boot/splash images.

.DESCRIPTION
    Reads the transparent Vey logo and the canvas token, then writes the
    square and wide splash PNGs used by design/BOOT.md.

    Outputs:
      design/assets/splash/vey-splash-square.png  (1024x1024)
      design/assets/splash/vey-splash-wide.png    (1920x1080)

    Requires System.Drawing (Windows PowerShell or PowerShell 7 on Windows).

.PARAMETER Logo
    Path to the transparent logo. Defaults to design/assets/logo/vey-logo-transparent.png.

.PARAMETER OutDir
    Output directory. Defaults to design/assets/splash.

.EXAMPLE
    pwsh design/scripts/boot-splash.ps1
#>
[CmdletBinding()]
param(
    [string]$Logo,
    [string]$OutDir
)

$ErrorActionPreference = 'Stop'

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot '..' '..')
$designRoot = Join-Path $repoRoot 'design'

if (-not $Logo) {
    $Logo = Join-Path $designRoot 'assets/logo/vey-logo-transparent.png'
}
if (-not $OutDir) {
    $OutDir = Join-Path $designRoot 'assets/splash'
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

if (-not (Test-Path -LiteralPath $Logo)) {
    throw "Logo not found: $Logo. Run design/scripts/bootstrap.ps1 -Assets first."
}

# Canvas color comes from the token source of truth so the splash always
# matches the interface background.
$tokensPath = Join-Path $repoRoot 'assets/design-tokens.json'
$tokens = Get-Content -Raw -LiteralPath $tokensPath | ConvertFrom-Json
$canvasHex = $tokens.primitive.color.neutral.PSObject.Properties['0'].Value.PSObject.Properties['$value'].Value

Add-Type -AssemblyName System.Drawing

$canvas = [System.Drawing.ColorTranslator]::FromHtml($canvasHex)
$logoImage = [System.Drawing.Image]::FromFile((Resolve-Path -LiteralPath $Logo))

function New-Splash {
    param(
        [int]$Width,
        [int]$Height,
        [string]$Path
    )

    $bitmap = New-Object System.Drawing.Bitmap($Width, $Height)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.Clear($canvas)
        $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
        $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality

        # The logo occupies 38% of the canvas width, centered on both axes.
        $logoWidth = [int]($Width * 0.38)
        $logoHeight = [int]($logoImage.Height * ($logoWidth / $logoImage.Width))
        $x = [int](($Width - $logoWidth) / 2)
        $y = [int](($Height - $logoHeight) / 2)

        $graphics.DrawImage($logoImage, $x, $y, $logoWidth, $logoHeight)
    }
    finally {
        $graphics.Dispose()
    }

    $bitmap.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    Write-Host "Wrote $Path"
}

New-Splash -Width 1024 -Height 1024 -Path (Join-Path $OutDir 'vey-splash-square.png')
New-Splash -Width 1920 -Height 1080 -Path (Join-Path $OutDir 'vey-splash-wide.png')

$logoImage.Dispose()
