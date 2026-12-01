param(
    [switch]$SkipBuild,
    [ValidateSet('arm64','x64')][string]$Architecture = 'arm64',
    [string]$OutputDirectory = 'dist'
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$targetTriple = @{ arm64 = 'aarch64-linux-android'; x64 = 'x86_64-linux-android' }[$Architecture]
$targetEnvironment = $targetTriple.Replace('-', '_')
$expectedAbi = @{ arm64 = 'arm64-v8a'; x64 = 'x86_64' }[$Architecture]
$androidSdkPath = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { $env:ANDROID_SDK_ROOT }
if (-not $androidSdkPath) { throw 'Set ANDROID_HOME to the installed Android SDK.' }
if (-not $env:JAVA_HOME) { throw 'Set JAVA_HOME to an installed JDK (17 or newer).' }
$androidNdkPath = $env:ANDROID_NDK_HOME
if (-not $androidNdkPath) {
    $androidNdkPath = Get-ChildItem -LiteralPath (Join-Path $androidSdkPath 'ndk') -Directory |
        Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $androidNdkPath) { throw 'Install an Android NDK in the SDK, or set ANDROID_NDK_HOME.' }
$buildToolsPath = Get-ChildItem -LiteralPath (Join-Path $androidSdkPath 'build-tools') -Directory |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1 -ExpandProperty FullName
if (-not $buildToolsPath) { throw 'Install Android SDK build-tools.' }
$manifestText = Get-Content -LiteralPath (Join-Path $projectRoot 'Cargo.toml') -Raw
$targetSdk = [regex]::Match($manifestText, '(?m)^target_sdk_version\s*=\s*(\d+)').Groups[1].Value
if (-not $targetSdk) { throw 'Could not read target_sdk_version from Cargo.toml.' }
$minSdk = [regex]::Match($manifestText, '(?m)^min_sdk_version\s*=\s*(\d+)').Groups[1].Value
if (-not $minSdk) { throw 'Could not read min_sdk_version from Cargo.toml.' }
$ndkBinPath = Join-Path $androidNdkPath 'toolchains/llvm/prebuilt/windows-x86_64/bin'
$clangPath = Join-Path $ndkBinPath 'clang.exe'
$llvmArPath = Join-Path $ndkBinPath 'llvm-ar.exe'
if (-not (Test-Path -LiteralPath $clangPath) -or -not (Test-Path -LiteralPath $llvmArPath)) {
    throw "The selected Android NDK is missing clang or llvm-ar: $ndkBinPath"
}
$androidJar = Join-Path $androidSdkPath "platforms/android-$targetSdk/android.jar"
if (-not (Test-Path -LiteralPath $androidJar)) { throw "Android SDK platform $targetSdk is missing: $androidJar" }

$savedAndroidEnv = @{}
foreach ($name in @('ANDROID_HOME','ANDROID_NDK_HOME','Path','CARGO_APK_RELEASE_KEYSTORE','CARGO_APK_RELEASE_KEYSTORE_PASSWORD','VEY_ANDROID_PACKAGING_DIR',"CC_$targetEnvironment","AR_$targetEnvironment","CFLAGS_$targetEnvironment")) {
    $savedAndroidEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
$apkRoot = Join-Path $projectRoot 'target/release/apk'
$sourceApk = Join-Path $apkRoot 'playervf.apk'
$bridgeDex = Join-Path (Join-Path (Join-Path $apkRoot 'vey-android-bridge') $targetTriple) 'classes.dex'

function Invoke-CheckedTool([string]$Executable, [string[]]$Arguments, [string]$Failure) {
    & $Executable @Arguments
    if ($LASTEXITCODE -ne 0) { throw $Failure }
}

function Add-ManifestService([string]$InputManifest, [string]$OutputManifest) {
    $document = New-Object System.Xml.XmlDocument
    $document.PreserveWhitespace = $false
    $document.Load($InputManifest)
    $androidNs = 'http://schemas.android.com/apk/res/android'
    $manager = New-Object System.Xml.XmlNamespaceManager($document.NameTable)
    $manager.AddNamespace('android', $androidNs)
    $rootNode = $document.SelectSingleNode('/manifest')
    $application = $document.SelectSingleNode('/manifest/application', $manager)
    if (-not $rootNode -or -not $application) { throw "Generated Android manifest is missing its application element: $InputManifest" }
    foreach ($permissionName in @('android.permission.FOREGROUND_SERVICE','android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK')) {
        $existing = $document.SelectSingleNode("/manifest/uses-permission[@android:name='$permissionName']", $manager)
        if (-not $existing) {
            $permission = $document.CreateElement('uses-permission')
            $permission.SetAttribute('name', $androidNs, $permissionName)
            [void]$rootNode.InsertBefore($permission, $application)
        }
    }
    $application.SetAttribute('hasCode', $androidNs, 'true')
    $serviceName = 'app.vey.VeyPlaybackService'
    $service = $document.SelectSingleNode("/manifest/application/service[@android:name='$serviceName']", $manager)
    if (-not $service) {
        $service = $document.CreateElement('service')
        $service.SetAttribute('name', $androidNs, $serviceName)
        [void]$application.AppendChild($service)
    }
    $service.SetAttribute('exported', $androidNs, 'false')
    $service.SetAttribute('foregroundServiceType', $androidNs, 'mediaPlayback')
    $document.Save($OutputManifest)
}

function Repackage-WithPlaybackService {
    if (-not (Test-Path -LiteralPath $bridgeDex)) { throw "Compiled Android bridge DEX is missing: $bridgeDex. Rebuild without -SkipBuild." }
    $manifestFiles = @(Get-ChildItem -LiteralPath $apkRoot -Filter 'AndroidManifest.xml' -File -Recurse)
    $textManifests = @($manifestFiles | Where-Object {
        (Get-Content -LiteralPath $_.FullName -Raw).TrimStart().StartsWith('<')
    })
    if ($textManifests.Count -ne 1) { throw "Expected one cargo-apk generated text manifest in $apkRoot; found $($textManifests.Count)." }

    $tempRoot = Join-Path $apkRoot ('vey-fgs-packaging-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tempRoot | Out-Null
    $expectedRoot = [IO.Path]::GetFullPath($apkRoot).TrimEnd('\') + '\'
    $resolvedTemp = [IO.Path]::GetFullPath($tempRoot)
    if (-not $resolvedTemp.StartsWith($expectedRoot, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to stage Android package outside target APK directory: $resolvedTemp"
    }
    try {
        $staging = Join-Path $tempRoot 'staging'
        New-Item -ItemType Directory -Path $staging | Out-Null
        $patchedManifest = Join-Path $tempRoot 'AndroidManifest.xml'
        Add-ManifestService $textManifests[0].FullName $patchedManifest

        Add-Type -AssemblyName System.IO.Compression
        if (-not ('System.IO.Compression.ZipFile' -as [type])) {
            Add-Type -AssemblyName System.IO.Compression.FileSystem
        }
        $archive = [IO.Compression.ZipFile]::OpenRead($sourceApk)
        try {
            foreach ($entry in $archive.Entries) {
                $name = $entry.FullName.Replace('\','/')
                if (-not $name -or $name.EndsWith('/')) { continue }
                if ($name -eq 'AndroidManifest.xml' -or $name -eq 'resources.arsc' -or
                    $name -match '^classes\d*\.dex$' -or
                    $name.StartsWith('META-INF/', [StringComparison]::OrdinalIgnoreCase) -or
                    $name.StartsWith('res/', [StringComparison]::OrdinalIgnoreCase)) { continue }
                $destination = [IO.Path]::GetFullPath((Join-Path $staging $name.Replace('/','\')))
                $stagingPrefix = [IO.Path]::GetFullPath($staging).TrimEnd('\') + '\'
                if (-not $destination.StartsWith($stagingPrefix, [StringComparison]::OrdinalIgnoreCase)) { throw "Unsafe path in generated APK: $name" }
                $parent = Split-Path -Parent $destination
                if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
                $inputStream = $entry.Open()
                try {
                    $outputStream = [IO.File]::Create($destination)
                    try { $inputStream.CopyTo($outputStream) } finally { $outputStream.Dispose() }
                } finally { $inputStream.Dispose() }
            }
        } finally { $archive.Dispose() }
        Copy-Item -LiteralPath $bridgeDex -Destination (Join-Path $staging 'classes.dex')

        $unaligned = Join-Path $tempRoot 'playervf-unaligned.apk'
        $aligned = Join-Path $tempRoot 'playervf-aligned.apk'
        $signed = Join-Path $tempRoot 'playervf-signed.apk'
        $resources = Join-Path $projectRoot 'android/res'
        Invoke-CheckedTool (Join-Path $buildToolsPath 'aapt.exe') @('package','-f','-F',$unaligned,'-M',$patchedManifest,'-I',$androidJar,'-S',$resources) 'aapt failed to rebuild the APK manifest/resources.'

        $filesToAdd = @(Get-ChildItem -LiteralPath $staging -File -Recurse | ForEach-Object {
            $_.FullName.Substring($staging.Length + 1).Replace('\','/')
        })
        if ($filesToAdd.Count -eq 0) { throw 'No app DEX or native libraries were staged for the APK.' }
        Push-Location $staging
        try {
            Invoke-CheckedTool (Join-Path $buildToolsPath 'aapt.exe') (@('add',$unaligned) + $filesToAdd) 'aapt failed to add the Java DEX/native files to the APK.'
        } finally { Pop-Location }
        Invoke-CheckedTool (Join-Path $buildToolsPath 'zipalign.exe') @('-f','-P','16','4',$unaligned,$aligned) 'zipalign failed for the service-enabled APK.'
        $signArgs = @('sign','--ks',$env:CARGO_APK_RELEASE_KEYSTORE,'--ks-pass',"pass:$env:CARGO_APK_RELEASE_KEYSTORE_PASSWORD",'--out',$signed,$aligned)
        Invoke-CheckedTool (Join-Path $buildToolsPath 'apksigner.bat') $signArgs 'apksigner failed to sign the service-enabled APK.'
        Copy-Item -LiteralPath $signed -Destination $sourceApk -Force
    } finally {
        $resolvedTemp = [IO.Path]::GetFullPath($tempRoot)
        if ($resolvedTemp.StartsWith($expectedRoot, [StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $resolvedTemp)) {
            Remove-Item -LiteralPath $resolvedTemp -Recurse -Force
        }
    }
}

Push-Location $projectRoot
try {
    $env:ANDROID_HOME = $androidSdkPath
    $env:ANDROID_NDK_HOME = $androidNdkPath
    $env:Path = "$env:JAVA_HOME/bin;$env:Path"
    [Environment]::SetEnvironmentVariable("CC_$targetEnvironment", $clangPath, 'Process')
    [Environment]::SetEnvironmentVariable("AR_$targetEnvironment", $llvmArPath, 'Process')
    [Environment]::SetEnvironmentVariable("CFLAGS_$targetEnvironment", "--target=$targetTriple$minSdk", 'Process')
    $env:VEY_ANDROID_PACKAGING_DIR = Join-Path $apkRoot 'vey-android-bridge'
    if (-not $env:CARGO_APK_RELEASE_KEYSTORE) {
        $env:CARGO_APK_RELEASE_KEYSTORE = Join-Path $env:USERPROFILE '.android/debug.keystore'
        $env:CARGO_APK_RELEASE_KEYSTORE_PASSWORD = 'android'
        Write-Output 'Using the existing Android development signing key.'
    }
    if (-not (Test-Path -LiteralPath $env:CARGO_APK_RELEASE_KEYSTORE)) {
        throw 'Set CARGO_APK_RELEASE_KEYSTORE and CARGO_APK_RELEASE_KEYSTORE_PASSWORD to an existing signing key.'
    }
    if (-not $SkipBuild) {
        if (-not (Get-Command cargo-apk -ErrorAction SilentlyContinue)) { throw 'Install the packager: cargo install cargo-apk --version 0.10.0 --locked' }
        cargo apk build --lib --release --target $targetTriple
        if ($LASTEXITCODE -ne 0) { throw 'Android release compilation failed.' }
    }
    if (-not (Test-Path -LiteralPath $sourceApk)) { throw 'The signed APK is missing.' }
    Repackage-WithPlaybackService

    Invoke-CheckedTool (Join-Path $buildToolsPath 'apksigner.bat') @('verify','--verbose',$sourceApk) 'APK signature verification failed.'
    Invoke-CheckedTool (Join-Path $buildToolsPath 'zipalign.exe') @('-c','-P','16','4',$sourceApk) 'APK alignment verification failed.'
    $apkBadging = & (Join-Path $buildToolsPath 'aapt.exe') dump badging $sourceApk
    $apkBadging | Write-Output
    if ($LASTEXITCODE -ne 0) { throw 'APK manifest inspection failed.' }
    $manifestDump = & (Join-Path $buildToolsPath 'aapt.exe') dump xmltree $sourceApk AndroidManifest.xml
    if ($LASTEXITCODE -ne 0) { throw 'APK binary manifest inspection failed.' }
    $manifestTextDump = $manifestDump -join [Environment]::NewLine
    foreach ($required in @('app.vey.VeyPlaybackService','android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK')) {
        if (-not $manifestTextDump.Contains($required)) { throw "Service-enabled manifest is missing required value: $required" }
    }
    if ($manifestTextDump -notmatch 'android:hasCode\([^)]+\)=\(type 0x12\)0xffffffff') { throw 'Application manifest hasCode must be true when classes.dex is packaged.' }
    if ($manifestTextDump -notmatch 'android:foregroundServiceType\([^)]+\)=\(type 0x11\)0x2') { throw 'Playback service must declare foregroundServiceType=mediaPlayback.' }
    $apkEntries = & (Join-Path $buildToolsPath 'aapt.exe') list $sourceApk
    if ($LASTEXITCODE -ne 0 -or $apkEntries -notcontains 'classes.dex') { throw 'Service-enabled APK is missing its application classes.dex.' }

    $version = [regex]::Match($manifestText, '(?m)^version = "([^"]+)"').Groups[1].Value
    $packageLine = $apkBadging | Where-Object { $_ -like 'package:*' } | Select-Object -First 1
    if (-not $version -or $packageLine -notmatch ("versionName='" + [regex]::Escape($version) + "'")) { throw 'APK version does not match Cargo.toml; refusing to package a stale APK.' }
    if ($packageLine -notmatch "name='com.playervf.rust'") { throw 'Unexpected APK package identity.' }
    if ($apkBadging -match '^application-debuggable') { throw 'Refusing a debuggable APK in the release package.' }
    $nativeCode = $apkBadging | Where-Object { $_ -like 'native-code:*' } | Select-Object -First 1
    if ($nativeCode -notmatch ("'" + [regex]::Escape($expectedAbi) + "'")) { throw "APK ABI does not match requested architecture $Architecture." }
    $requestedOutputDirectory = if ([IO.Path]::IsPathRooted($OutputDirectory)) {
        $OutputDirectory
    } else {
        Join-Path $projectRoot $OutputDirectory
    }
    $outputDirectoryPath = [IO.Path]::GetFullPath($requestedOutputDirectory)
    $projectPrefix = [IO.Path]::GetFullPath($projectRoot).TrimEnd('\') + '\'
    if (-not $outputDirectoryPath.StartsWith($projectPrefix, [StringComparison]::OrdinalIgnoreCase)) {
        throw "APK output directory must remain inside the project: $outputDirectoryPath"
    }
    New-Item -ItemType Directory -Force -Path $outputDirectoryPath | Out-Null
    $outputApk = Join-Path $outputDirectoryPath "Vey-$version-android-$Architecture.apk"
    Copy-Item -LiteralPath $sourceApk -Destination $outputApk -Force
    $hash = (Get-FileHash -LiteralPath $outputApk -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$outputApk.sha256" -Value "$hash  $(Split-Path $outputApk -Leaf)" -Encoding ascii
    Write-Output "APK: $outputApk"
    Write-Output "SHA256: $hash"
} finally {
    Pop-Location
    foreach ($name in $savedAndroidEnv.Keys) {
        [Environment]::SetEnvironmentVariable($name, $savedAndroidEnv[$name], 'Process')
    }
}
