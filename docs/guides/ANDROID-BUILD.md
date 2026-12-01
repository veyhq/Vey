# Android APK builds

Build an optimized ARM64 (`arm64-v8a`) APK with:

```powershell
cargo install cargo-apk --version 0.10.0 --locked
./scripts/build-android.ps1
```

Set `ANDROID_HOME` to an installed Android SDK and `JAVA_HOME` to JDK 17 or
newer. Install SDK platform 35, build-tools and an NDK. The script uses
`ANDROID_NDK_HOME`, or the newest installed NDK under the SDK. This build used
NDK 28.2.13676358 and build-tools 37.0.0. The Rust target is
`aarch64-linux-android` (`rustup target add aarch64-linux-android`).

The package keeps `com.playervf.rust` for data compatibility and displays Vey
with the supplied transparent plate logo. Minimum API is 26 and target API 35.
The native application library remains `playervf`, matching the activity entry.
Permissions include INTERNET, READ_MEDIA_AUDIO (requested at runtime on API 33+),
READ_EXTERNAL_STORAGE capped at API 32 for older devices, and POST_NOTIFICATIONS
so the media notification is visible on Android 13+.

Outputs are `dist/Vey-VERSION-android-arm64.apk` and its SHA-256 file. The
script checks the APK signature, alignment and manifest before copying it.
`-SkipBuild` rechecks and packages an existing signed APK.

## Signing

For local installs, the script can use an existing
`$env:USERPROFILE/.android/debug.keystore` with the standard development
password. Compilation still uses the optimized release profile, and the APK
manifest has `debuggable=false`. The published 0.1.4 APK uses this development
certificate; it is not signed with a private production/store certificate.

To use another existing key, set `CARGO_APK_RELEASE_KEYSTORE` and
`CARGO_APK_RELEASE_KEYSTORE_PASSWORD` before running the script. Signing keys
and passwords are not bundled into the APK or committed to the repository.
Keep the same signing key for compatible in-place updates.

## Runtime scope

On 2026-11-15, a Galaxy A35 (SM-A356B, API 37) ran the
`target/player-android-final-20261115` build. A synthetic local track played
in the foreground and continued after Home; the mediaPlayback foreground
service was active and the Android media pause command changed the session to
paused. The later `target/player-separate-android-20261115` build was installed
with a matching certificate: the library Settings entry opened, and a
synthetic track played, sought and responded to system pause. Its cover and
player menu were inspected on device. This does not establish online-service
or document-picker behavior.
Android uses the Rust/Slint lyric fallback, rather than the Windows WebView2
host. Native Android file/folder and save/open dialogs are
currently stubs. Since 0.1.5, adding music starts permission-aware device audio
discovery through MediaStore; manual path entry remains available. Import/export
document picking is incomplete. See ANDROID-FIXES.md and PARITY.md for checks
and the remaining platform differences.

## Phone navigation layout

Android opens on the music view. Flat tabs switch among Songs, Albums and Artists;
Playlists have a separate top-level tab. Global music search stays in the app bar.
Library sorting, filters, hidden-track recovery, source management, playlist
import and tag sync live in Settings → Library. Track-specific relinking stays
in that track's actions. A letter index jumps within title-sorted track lists;
the bottom pill controls playback and opens Now Playing or the queue.

The layouts live in `crates/vey-ui/src/mobile/`: `library.slint` owns the category
strip and lists, `player.slint` owns the cover, seek and transport screen, and
`parts.slint` supplies the palette, icons and mini player. `main.slint` wires
them to the existing models, settings, lyrics and audio callbacks.

On the cover screen, pausing shrinks the cover to 81% of its playing size.
The screen reserves a fixed area for both sizes, so the title, timeline, and
transport stay in place. The change takes 260 ms and snaps to the new size
when reduced motion is on or page motion is off. Video keeps its own aspect ratio.

The phone layout fixture passed 28 cases. On the Galaxy A35 the signed ARM64
build opened the track list, jumped to a letter, played a local track, opened
the full player with its actual artwork, and paused through Android's media
session. The APK and device captures are in `target/mobile-reference-android/`.

`cargo apk build --lib` was verified end to end in this environment: the bridge
compiles to DEX, the manifest merges, and the signed APK passes alignment. The
`vey` binary target, some examples and some tests still reference desktop-only
items and do not compile for Android; the release script builds `--lib` only and
is unaffected.

### Verified Android behaviour

- Downloads insert into shared `Music/Vey` through `MediaStore` on API 29+.
  The insert is staged with `IS_PENDING`, the bytes are copied, the row is
  published and the real `_data` path is returned to the decoder. Any failure
  deletes the staged row and falls back to app-external storage plus a
  `MediaScanner` pass, which is the pre-0.1.49 path.
- `MediaSession` is created with a `PendingIntent` back to the activity, so the
  media notification opens the player, and its metadata carries title, artist,
  album, duration and a downsampled cover when the artwork cache has a file.
- The notification permission is requested once at startup on Android 13+.
- While Rust reports active playback, `VeyPlaybackService` runs as a
  `mediaPlayback` foreground service and publishes a media notification. Its
  controls enter the existing Java-to-Rust media command queue; Rodio/CPAL
  remains the audio owner. The service stops when playback pauses or ends.
- The Android build compiles the bridge and service into one DEX, then the APK
  script adds it to the application class path, patches the generated manifest,
  rebuilds resources, aligns and signs the APK. `-OutputDirectory` can direct
  the packaged APK to a separate folder inside the project.

### Known Android gaps

- **SAF pickers.** `src/dialogs.rs` returns `None` on Android, so cover choice,
  lyric-font import and backup/restore silently do nothing. A fix needs a custom
  `app.vey.VeyActivity` subclass of `android.app.NativeActivity` with
  `onActivityResult`; cargo-apk 0.10 supports that through
  `[package.metadata.android.application.activity] name = "..."`. It is not
  implemented because it changes the launch entry point and cannot be tested
  without a device.
- **Process death.** The foreground service protects background playback while
  the process remains alive. If Android force-kills the process, Rust playback
  ends and Vey does not automatically resume it.
- **Predictive back.** `android:enableOnBackInvokedCallback` has no
  `Application` field in cargo-apk 0.10/ndk-build 0.10, so the attribute cannot
  be set from `Cargo.toml`. Back navigation works through Slint's legacy
  `back-pressed()` path, but the Android 13+ predictive-back animation is not
  available.
- **Removable volumes.** API 30+ enumerates every external volume through
  `MediaStore.getExternalVolumeNames`; older releases query only the primary
  collection.

## Additional release ABI

The default remains ARM64. Use scripts/build-android.ps1 -Architecture x64 for
Android x86_64 (compatible devices/emulators). The packager verifies the actual
APK ABI, version, signature, alignment and non-debuggable manifest before naming
the output. Both variants use the existing signing identity. Installation and
playback on physical devices or emulators are separate checks.

ARMv7 is not published for 0.1.12: the selected Skia dependency has no prebuilt
armv7 archive for this configuration and its source-build fallback needs extra
toolchain setup. macOS/iOS and Windows ARM64 are not available from this build
environment.
