param(
    [switch]$SkipBuild,
    [ValidateSet('debug', 'release')][string]$Variant = 'debug',
    [string]$OutputDirectory = 'dist'
)
$ErrorActionPreference = 'Stop'
# Builds the Kotlin/Compose Android app with the Gradle wrapper and copies the
# APK into vey/dist (with a .sha256 sidecar). Release APKs stay unsigned.
$veyRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$androidRoot = Join-Path $veyRoot 'android'
$gradlew = Join-Path $androidRoot 'gradlew.bat'
if (-not (Test-Path -LiteralPath $gradlew -PathType Leaf)) { throw "Android Gradle project not found at $androidRoot" }
if (-not $env:JAVA_HOME) { throw 'Set JAVA_HOME to an installed JDK 17.' }
$androidSdkPath = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { $null }
if (-not $androidSdkPath) { throw 'Set ANDROID_HOME to the installed Android SDK.' }
if (-not (Test-Path -LiteralPath $androidSdkPath -PathType Container)) { throw "Android SDK not found: $androidSdkPath" }

$gradleTask = if ($Variant -eq 'release') { 'assembleRelease' } else { 'assembleDebug' }
$apkDir = Join-Path $androidRoot "app/build/outputs/apk/$Variant"

if (-not $SkipBuild) {
    Push-Location $androidRoot
    try {
        $env:ANDROID_HOME = $androidSdkPath
        & $gradlew $gradleTask --console=plain
        if ($LASTEXITCODE -ne 0) { throw "Gradle $gradleTask failed" }
    } finally { Pop-Location }
}

$sourceApk = $null
if (Test-Path -LiteralPath $apkDir -PathType Container) {
    $sourceApk = Get-ChildItem -LiteralPath $apkDir -Filter 'app-*.apk' -File |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $sourceApk) {
    throw "APK is missing under $apkDir. Run without -SkipBuild first."
}

$buildGradle = Get-Content -LiteralPath (Join-Path $androidRoot 'app/build.gradle.kts') -Raw
$version = [regex]::Match($buildGradle, '(?m)^\s*versionName = "([^"]+)"').Groups[1].Value
if (-not $version) { throw 'Could not read versionName from android/app/build.gradle.kts.' }

$requestedOutputDirectory = if ([IO.Path]::IsPathRooted($OutputDirectory)) { $OutputDirectory } else { Join-Path $veyRoot $OutputDirectory }
$outputDirectoryPath = [IO.Path]::GetFullPath($requestedOutputDirectory)
$expectedPrefix = [IO.Path]::GetFullPath($veyRoot).TrimEnd('\') + '\'
if (-not $outputDirectoryPath.StartsWith($expectedPrefix, [StringComparison]::OrdinalIgnoreCase)) {
    throw "APK output directory must remain inside vey/: $outputDirectoryPath"
}
New-Item -ItemType Directory -Force -Path $outputDirectoryPath | Out-Null
$outputApk = Join-Path $outputDirectoryPath "Vey-$version-android-$Variant.apk"
Copy-Item -LiteralPath $sourceApk -Destination $outputApk -Force
$hash = (Get-FileHash -LiteralPath $outputApk -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath "$outputApk.sha256" -Value "$hash  $(Split-Path $outputApk -Leaf)" -Encoding ascii
Write-Output "APK: $outputApk"
Write-Output "SHA256: $hash"
if ($Variant -eq 'release') { Write-Output 'Note: release APK is unsigned unless a signingConfig is added to app/build.gradle.kts.' }
