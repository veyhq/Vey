# Vey Android

Standalone native Android music player: **Kotlin + Jetpack Compose (Material 3 Expressive)**, Media3 ExoPlayer, OkHttp + kotlinx.serialization, Coil.

Vey Android connects directly over HTTPS to public YouTube Music Innertube
endpoints and keyless lyrics providers, alongside local on-device `MediaStore`
audio. Its native fast-tube library is built from the sibling workspace
repositories `../fast-tube` and `../vey-fw`.

## Layout

```
android/
  settings.gradle.kts, build.gradle.kts, gradle.properties
  gradle/ + gradlew(.bat)         Gradle 8.14.3 wrapper
  app/build.gradle.kts            compileSdk 36, targetSdk 36, minSdk 26, JDK 17
  app/src/main/
    AndroidManifest.xml
    java/su/vey/app/
      VeyApplication.kt           app graph (AppPrefs, YouTubeMusicClient, LyricsClient, LibraryStore, PlayerManager)
      MainActivity.kt             single-activity Compose root
      data/                       Models, AppPrefs, YouTubeMusicClient, LyricsClient, LibraryStore, LocalAudioScanner
      playback/                   PlaybackService (: MediaSessionService), PlayerManager
      ui/                         VeyViewModel, theme, components, screens
    res/                          strings, colors, themes, adaptive icon
```

## Architecture

- **YouTube Music Direct (`YouTubeMusicClient`)**: Scrapes guest `visitorData` and `INNERTUBE_API_KEY` from `https://music.youtube.com/`, fetches home shelves (`FEmusic_home`), searches songs/videos, browses artist pages, imports public playlists (`VL...`), and resolves plain-URL audio streams directly using the official `ANDROID_MUSIC` client first, followed by mobile Innertube fallbacks, with a 20-minute LRU cache.
- **Direct Keyless Lyrics (`LyricsClient`)**: Queries **Unison**, **Binimum**, **LRCLIB**, and **KuGou** directly over HTTPS in parallel; parses TTML (word/line sync + translation/romanization), LRC (enhanced `<mm:ss.xx>` and line `[mm:ss.xx]`), and plain text.
- **Playback (`PlaybackService` & `PlayerManager`)**: Online tracks use `vey://yt/<videoId>` URIs resolved lazily on ExoPlayer's IO thread via `ResolvingDataSource.Factory` with proper client `User-Agent`/`Origin`/`Referer` headers and automatic stream cache invalidation on playback error. Local `MediaStore` tracks play directly from `content://` URIs.
- **On-Device Library (`LibraryStore` & `AppPrefs`)**: Tracks, favorites, playlists, listening history, and queue snapshots are persisted atomically as JSON files under `filesDir/vey_store/` and work completely offline.

## Build

Requirements: JDK 17 (`JAVA_HOME`) and Android SDK (`ANDROID_HOME`) with platform `android-36` and build-tools `36.1.0`.
The complete `lemon-ay` workspace must be checked out so those C repositories
are available. yyjson and QuickJS are vendored under `vey/third_party/` and
shared with the root C workspace build.

From `vey/android/`:

```powershell
$env:JAVA_HOME = 'C:\Program Files\Java\jdk-17'
$env:ANDROID_HOME = 'C:\Android\android-sdk'
.\gradlew.bat assembleDebug
```

The APK is written to `app/build/outputs/apk/debug/app-debug.apk` (debug builds use the `su.vey.app.debug` application id). Release builds are not signed (`app/build.gradle.kts` has no signingConfig yet).
