package su.vey.app.data

import android.content.Context
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File

class AppPrefs(context: Context) {
    private val appContext = context.applicationContext
    private val prefs = appContext.getSharedPreferences("vey_prefs", Context.MODE_PRIVATE)
    private val storeDir = File(appContext.filesDir, "vey_store").apply { mkdirs() }

    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
        coerceInputValues = true
        explicitNulls = false
    }

    var themeMode: ThemeMode
        get() {
            val raw = prefs.getString(KEY_THEME_MODE, null)
            return ThemeMode.entries.firstOrNull { it.name == raw } ?: ThemeMode.DYNAMIC_ART
        }
        set(value) {
            prefs.edit().putString(KEY_THEME_MODE, value.name).apply()
        }

    var reducedMotion: Boolean
        get() = prefs.getBoolean(KEY_REDUCED_MOTION, false)
        set(value) {
            prefs.edit().putBoolean(KEY_REDUCED_MOTION, value).apply()
        }

    var playbackSpeed: Float
        get() = prefs.getFloat(KEY_PLAYBACK_SPEED, 1.0f).coerceIn(0.5f, 2.0f)
        set(value) {
            prefs.edit().putFloat(KEY_PLAYBACK_SPEED, value.coerceIn(0.5f, 2.0f)).apply()
        }

    var autoplay: Boolean
        get() = prefs.getBoolean(KEY_AUTOPLAY, true)
        set(value) {
            prefs.edit().putBoolean(KEY_AUTOPLAY, value).apply()
        }

    var lyricsTranslation: Boolean
        get() = prefs.getBoolean(KEY_LYRICS_TRANSLATION, true)
        set(value) {
            prefs.edit().putBoolean(KEY_LYRICS_TRANSLATION, value).apply()
        }

    var lyricsRomanization: Boolean
        get() = prefs.getBoolean(KEY_LYRICS_ROMANIZATION, false)
        set(value) {
            prefs.edit().putBoolean(KEY_LYRICS_ROMANIZATION, value).apply()
        }

    var lyricsProvider: String
        get() = prefs.getString(KEY_LYRICS_PROVIDER, "Auto").orEmpty().ifBlank { "Auto" }
        set(value) {
            prefs.edit().putString(KEY_LYRICS_PROVIDER, value.ifBlank { "Auto" }).apply()
        }

    var lyricsOffsetMs: Long
        get() = prefs.getLong(KEY_LYRICS_OFFSET_MS, 0L).coerceIn(-10_000L, 10_000L)
        set(value) {
            prefs.edit().putLong(KEY_LYRICS_OFFSET_MS, value.coerceIn(-10_000L, 10_000L)).apply()
        }

    var sliderStyle: SliderStyle
        get() {
            val raw = prefs.getString(KEY_SLIDER_STYLE, null)
            return SliderStyle.entries.firstOrNull { it.name == raw } ?: SliderStyle.SQUIGGLY
        }
        set(value) {
            prefs.edit().putString(KEY_SLIDER_STYLE, value.name).apply()
        }

    var playerBgStyle: PlayerBgStyle
        get() {
            val raw = prefs.getString(KEY_PLAYER_BG_STYLE, null)
            return PlayerBgStyle.entries.firstOrNull { it.name == raw } ?: PlayerBgStyle.BLUR
        }
        set(value) {
            prefs.edit().putString(KEY_PLAYER_BG_STYLE, value.name).apply()
        }

    var miniPlayerStyle: MiniPlayerStyle
        get() {
            val raw = prefs.getString(KEY_MINI_PLAYER_STYLE, null)
            return MiniPlayerStyle.entries.firstOrNull { it.name == raw } ?: MiniPlayerStyle.FLOATING
        }
        set(value) {
            prefs.edit().putString(KEY_MINI_PLAYER_STYLE, value.name).apply()
        }

    var braccatoThemeId: String
        get() = prefs.getString(KEY_BRACCATO_THEME, "sustain").orEmpty().ifBlank { "sustain" }
        set(value) {
            prefs.edit().putString(KEY_BRACCATO_THEME, value.ifBlank { "sustain" }).apply()
        }

    var recentSearches: List<String>
        get() {
            val raw = prefs.getString(KEY_RECENT_SEARCHES, null) ?: return emptyList()
            return try {
                json.decodeFromString<List<String>>(raw)
                    .map { it.trim() }
                    .filter { it.isNotEmpty() }
                    .distinct()
                    .take(MAX_RECENT_SEARCHES)
            } catch (_: Exception) {
                emptyList()
            }
        }
        set(value) {
            val cleaned = value.map { it.trim() }.filter { it.isNotEmpty() }.distinct().take(MAX_RECENT_SEARCHES)
            prefs.edit().putString(KEY_RECENT_SEARCHES, json.encodeToString(cleaned)).apply()
        }

    fun addRecentSearch(query: String): List<String> {
        val clean = query.trim()
        if (clean.isEmpty()) return recentSearches
        val updated = (listOf(clean) + recentSearches.filterNot { it.equals(clean, ignoreCase = true) })
            .take(MAX_RECENT_SEARCHES)
        recentSearches = updated
        return updated
    }

    fun removeRecentSearch(query: String): List<String> {
        val updated = recentSearches.filterNot { it.equals(query, ignoreCase = true) }
        recentSearches = updated
        return updated
    }

    fun clearRecentSearches(): List<String> {
        recentSearches = emptyList()
        return emptyList()
    }

    // ---- File-backed offline JSON persistence ----

    private fun readFile(name: String): String? = try {
        val file = File(storeDir, name)
        if (file.isFile) file.readText(Charsets.UTF_8) else null
    } catch (_: Exception) {
        null
    }

    private fun writeFile(name: String, content: String) {
        try {
            val target = File(storeDir, name)
            val tmp = File(storeDir, "$name.tmp")
            tmp.writeText(content, Charsets.UTF_8)
            if (!tmp.renameTo(target)) {
                target.writeText(content, Charsets.UTF_8)
                tmp.delete()
            }
        } catch (_: Exception) {
            // Keep app running even if storage is momentarily full.
        }
    }

    fun loadSavedQueue(): SavedQueueSnapshot? = try {
        readFile(FILE_QUEUE)?.let { json.decodeFromString<SavedQueueSnapshot>(it) }
    } catch (_: Exception) {
        null
    }

    fun saveQueue(snapshot: SavedQueueSnapshot) {
        writeFile(FILE_QUEUE, json.encodeToString(snapshot))
    }

    fun clearSavedQueue() {
        try {
            File(storeDir, FILE_QUEUE).delete()
        } catch (_: Exception) {
        }
    }

    fun loadTracks(): List<LibraryTrack> = try {
        readFile(FILE_TRACKS)?.let { json.decodeFromString<List<LibraryTrack>>(it) }.orEmpty()
    } catch (_: Exception) {
        emptyList()
    }

    fun saveTracks(tracks: List<LibraryTrack>) {
        writeFile(FILE_TRACKS, json.encodeToString(tracks))
    }

    fun loadFavorites(): List<LibraryTrack> = try {
        readFile(FILE_FAVORITES)?.let { json.decodeFromString<List<LibraryTrack>>(it) }.orEmpty()
    } catch (_: Exception) {
        emptyList()
    }

    fun saveFavorites(favorites: List<LibraryTrack>) {
        writeFile(FILE_FAVORITES, json.encodeToString(favorites))
    }

    fun loadPlaylists(): List<Playlist> = try {
        readFile(FILE_PLAYLISTS)?.let { json.decodeFromString<List<Playlist>>(it) }.orEmpty()
    } catch (_: Exception) {
        emptyList()
    }

    fun savePlaylists(playlists: List<Playlist>) {
        writeFile(FILE_PLAYLISTS, json.encodeToString(playlists))
    }

    fun loadHistory(): List<Track> = try {
        readFile(FILE_HISTORY)?.let { json.decodeFromString<List<Track>>(it) }.orEmpty()
            .take(MAX_HISTORY)
    } catch (_: Exception) {
        emptyList()
    }

    fun saveHistory(history: List<Track>) {
        writeFile(FILE_HISTORY, json.encodeToString(history.take(MAX_HISTORY)))
    }

    companion object {
        const val MAX_RECENT_SEARCHES = 12
        const val MAX_HISTORY = 100

        private const val KEY_THEME_MODE = "theme_mode"
        private const val KEY_REDUCED_MOTION = "reduced_motion"
        private const val KEY_PLAYBACK_SPEED = "playback_speed"
        private const val KEY_AUTOPLAY = "autoplay"
        private const val KEY_LYRICS_TRANSLATION = "lyrics_translation"
        private const val KEY_LYRICS_ROMANIZATION = "lyrics_romanization"
        private const val KEY_LYRICS_PROVIDER = "lyrics_provider"
        private const val KEY_LYRICS_OFFSET_MS = "lyrics_offset_ms"
        private const val KEY_SLIDER_STYLE = "slider_style"
        private const val KEY_PLAYER_BG_STYLE = "player_bg_style"
        private const val KEY_MINI_PLAYER_STYLE = "mini_player_style"
        private const val KEY_BRACCATO_THEME = "braccato_theme"
        private const val KEY_RECENT_SEARCHES = "recent_searches"

        private const val FILE_QUEUE = "queue_snapshot.json"
        private const val FILE_TRACKS = "library_tracks.json"
        private const val FILE_FAVORITES = "library_favorites.json"
        private const val FILE_PLAYLISTS = "library_playlists.json"
        private const val FILE_HISTORY = "listening_history.json"
    }
}
