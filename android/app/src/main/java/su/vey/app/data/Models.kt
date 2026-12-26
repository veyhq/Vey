package su.vey.app.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement

@Serializable
enum class ThemeMode(val label: String, val subtitle: String, val isLight: Boolean = false) {
    DYNAMIC_ART("Динамічна", "Кольори з обкладинки"),
    LIME("Vey Lime", "Фірмовий неоновий лайм"),
    SYSTEM("Material You", "Системні кольори Android"),
    OBSIDIAN("Vey Obsidian", "Глибокий темний синій"),
    SAGE("Stage Sage", "Спокійний шавлієвий"),
    FROST("White Frost", "Крижана світла тема", isLight = true),
    MONO("Minimal Mono", "Чистий монохром"),
}

@Serializable
enum class SliderStyle(val label: String) {
    SQUIGGLY("Хвилястий"),
    SLIM("Мінімальний"),
    EXPRESSIVE("M3 Expressive"),
}

@Serializable
enum class PlayerBgStyle(val label: String) {
    GRADIENT("Градієнт"),
    BLUR("Розмиття"),
    AMOLED("AMOLED"),
}

@Serializable
enum class MiniPlayerStyle(val label: String) {
    FLOATING("Плаваючий"),
    BLUR("Скляний"),
    COMPACT("Компактний"),
}

@Serializable
enum class SearchFilter(val label: String) {
    ALL("Усі"),
    SONGS("Пісні"),
    VIDEOS("Відео"),
    ALBUMS("Альбоми"),
    ARTISTS("Виконавці"),
    LOCAL("Пристрій"),
}

@Serializable
enum class LibrarySort(val label: String) {
    RECENT("Нещодавні"),
    TITLE("За назвою"),
    ARTIST("За виконавцем"),
    ALBUM("За альбомом"),
    DURATION("За тривалістю"),
}

@Serializable
data class Track(
    val videoId: String = "",
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val thumbnailUrl: String = "",
    val durationSecs: Double = 0.0,
    val category: String? = null,
    val kind: String? = null,
    val localUri: String? = null,
    val isLocal: Boolean = false,
    val clipVideoId: String? = null,
    val hasVideo: Boolean = false,
)

@Serializable
data class LibraryTrack(
    val id: String = "",
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val thumbnailUrl: String = "",
    val durationSecs: Double = 0.0,
    val favorite: Boolean = false,
    val playedAtMs: Long = 0L,
    val localUri: String? = null,
    val isLocal: Boolean = false,
    val clipVideoId: String? = null,
    val hasVideo: Boolean = false,
)

@Serializable
data class Playlist(
    val id: String = "",
    val title: String = "",
    val trackIds: List<String> = emptyList(),
)

@Serializable
data class HomeItem(
    val key: String = "",
    val title: String = "",
    val subtitle: String = "",
    val artist: String = "",
    val album: String = "",
    val videoId: String = "",
    val browseId: String = "",
    val thumbnailUrl: String = "",
    val kind: String = "song",
    val durationSecs: Double = 0.0,
    val hasVideo: Boolean = false,
    val clipVideoId: String? = null,
)

@Serializable
data class HomeShelf(
    val key: String = "",
    val title: String = "",
    val subtitle: String = "",
    val kind: String = "songs",
    val items: List<HomeItem> = emptyList(),
)

@Serializable
data class CatalogResponse(
    val updatedAt: Long = 0L,
    val sections: List<HomeShelf> = emptyList(),
)

@Serializable
data class ArtistPageModel(
    val id: String = "",
    val name: String = "",
    val description: String = "",
    val subscribers: String = "",
    val thumbnailUrl: String = "",
    val tracks: List<Track> = emptyList(),
    val sections: List<HomeShelf> = emptyList(),
    val catalog: CatalogResponse? = null,
) {
    val allSections: List<HomeShelf>
        get() = sections.ifEmpty { catalog?.sections.orEmpty() }
}

@Serializable
data class LocalCollection(
    val kind: String,
    val key: String,
    val title: String,
    val subtitle: String,
    val artworkUrl: String?,
    val tracks: List<Track>,
)

@Serializable
data class SavedQueueSnapshot(
    val tracks: List<Track> = emptyList(),
    val currentIndex: Int = -1,
    val positionMs: Long = 0L,
    val shuffle: Boolean = false,
    val repeatMode: Int = 0,
    val speed: Float = 1.0f,
)

@Serializable
data class SaveTrackBody(
    val id: String,
    val videoId: String,
    val title: String,
    val artist: String,
    val album: String,
    val thumbnailUrl: String,
    val durationSecs: Long,
)

@Serializable
data class ToggleFavoriteResult(val favorite: Boolean = false)

@Serializable
data class CreatePlaylistBody(
    val id: String,
    val title: String,
    val trackIds: List<String> = emptyList(),
)

@Serializable
data class TrackIdBody(val trackId: String)

@Serializable
data class LyricQuery(
    val title: String,
    val artist: String,
    val album: String? = null,
    @SerialName("duration_ms") val durationMs: Long? = null,
    @SerialName("video_id") val videoId: String? = null,
    val provider: String? = null,
)

@Serializable
data class LyricWord(
    @SerialName("start_ms") val startMs: Double = 0.0,
    @SerialName("end_ms") val endMs: Double? = null,
    val speaker: String? = null,
    @SerialName("is_background") val isBackground: Boolean = false,
    val text: String? = null,
)

@Serializable
data class LyricLine(
    @SerialName("start_ms") val startMs: Double? = null,
    @SerialName("end_ms") val endMs: Double? = null,
    val speaker: String? = null,
    @SerialName("is_background") val isBackground: Boolean = false,
    val text: String? = null,
    val translation: String? = null,
    val romanization: String? = null,
    val words: List<LyricWord> = emptyList(),
    val isInstrumental: Boolean = false,
    val agent: String? = null,
)

@Serializable
data class LyricDocument(
    val title: String? = null,
    val artist: String? = null,
    val album: String? = null,
    val lines: List<LyricLine> = emptyList(),
)

@Serializable
data class LyricAlt(
    val provider: String = "",
    @SerialName("source_url") val sourceUrl: String = "",
    val attribution: String = "",
    val license: String = "",
    @SerialName("sync_type") val syncType: String = "",
    val priority: Int? = null,
    val format: String = "",
    val lyrics: LyricDocument? = null,
)

@Serializable
data class LyricPriority(
    val provider: String = "",
    @SerialName("sync_type") val syncType: String = "",
    val priority: Int? = null,
)

@Serializable
data class LyricResponse(
    val query: JsonElement? = null,
    val meta: JsonElement? = null,
    @SerialName("priority_order") val priorityOrder: List<LyricPriority> = emptyList(),
    val providers: Map<String, List<LyricAlt>> = emptyMap(),
    val errors: JsonElement? = null,
)

data class LyricChoice(
    val provider: String,
    val syncType: String,
    val format: String,
    val attribution: String,
    val license: String,
    val sourceUrl: String,
    val lines: List<LyricLine>,
    val braccatoLyrics: List<su.vey.app.lyrics.BraccatoLyric> = emptyList(),
    val availableProviders: List<String> = emptyList(),
)

sealed interface LyricsUiState {
    data object Idle : LyricsUiState
    data object Loading : LyricsUiState
    data class Ready(val lyrics: LyricChoice) : LyricsUiState
    data object Empty : LyricsUiState
    data class Error(val message: String) : LyricsUiState
}

fun LibraryTrack.toTrack(): Track = Track(
    videoId = id,
    title = title.ifBlank { "Без назви" },
    artist = artist,
    album = album,
    thumbnailUrl = thumbnailUrl,
    durationSecs = durationSecs,
    localUri = localUri,
    isLocal = isLocal,
    clipVideoId = clipVideoId,
    hasVideo = hasVideo,
)

fun Track.toLibraryTrack(favorite: Boolean = false, playedAtMs: Long = System.currentTimeMillis()): LibraryTrack =
    LibraryTrack(
        id = videoId,
        title = title.ifBlank { "Без назви" },
        artist = artist,
        album = album,
        thumbnailUrl = thumbnailUrl,
        durationSecs = durationSecs,
        favorite = favorite,
        playedAtMs = playedAtMs,
        localUri = localUri,
        isLocal = isLocal,
        clipVideoId = clipVideoId,
        hasVideo = hasVideo,
    )

fun HomeItem.toTrack(): Track = Track(
    videoId = videoId.ifBlank { key },
    title = title.ifBlank { "Без назви" },
    artist = artist.ifBlank { subtitle },
    album = album,
    thumbnailUrl = thumbnailUrl,
    durationSecs = durationSecs,
    kind = kind,
    hasVideo = hasVideo || kind.equals("video", ignoreCase = true),
    clipVideoId = clipVideoId,
)

fun Track.toHomeItem(index: Int = 0): HomeItem = HomeItem(
    key = videoId.ifBlank { "item-$index" },
    title = title.ifBlank { "Без назви" },
    subtitle = listOf(artist, album).filter { it.isNotBlank() }.joinToString(" · "),
    artist = artist,
    album = album,
    videoId = videoId,
    thumbnailUrl = thumbnailUrl,
    kind = kind ?: if (hasVideo) "video" else "song",
    durationSecs = durationSecs,
    hasVideo = hasVideo,
    clipVideoId = clipVideoId,
)

fun LyricResponse.pickBestLyrics(preferredProvider: String? = null): LyricChoice? {
    val ordered = ArrayList<LyricAlt>()
    val seen = java.util.IdentityHashMap<LyricAlt, Boolean>()

    val available = providers.entries
        .filter { (_, alts) -> alts.any { alt -> alt.lyrics?.lines.orEmpty().any { !it.text.isNullOrBlank() } } }
        .map { it.key }

    val preferred = preferredProvider?.trim().orEmpty()
    if (preferred.isNotEmpty() && !preferred.equals("auto", ignoreCase = true)) {
        for ((name, alts) in providers) {
            if (name.equals(preferred, ignoreCase = true)) {
                for (alt in alts) {
                    if (seen.put(alt, true) == null) ordered.add(alt)
                }
            }
        }
    }

    for (entry in priorityOrder) {
        for (alt in providers[entry.provider].orEmpty()) {
            if (seen.put(alt, true) == null) ordered.add(alt)
        }
    }
    for (alts in providers.values) {
        for (alt in alts) {
            if (seen.put(alt, true) == null) ordered.add(alt)
        }
    }

    for (alt in ordered) {
        val lines = alt.lyrics?.lines.orEmpty()
            .filter { !it.text.isNullOrBlank() }
            .map { line ->
                line.copy(
                    text = line.text?.trim().orEmpty(),
                    translation = line.translation?.trim()?.takeIf { it.isNotEmpty() },
                    romanization = line.romanization?.trim()?.takeIf { it.isNotEmpty() },
                    words = line.words.filter { !it.text.isNullOrBlank() && it.text.trim().isNotEmpty() }
                        .map { it.copy(text = it.text?.trim().orEmpty()) },
                )
            }
        if (lines.isEmpty()) continue
        return LyricChoice(
            provider = alt.provider,
            syncType = alt.syncType,
            format = alt.format,
            attribution = alt.attribution,
            license = alt.license,
            sourceUrl = alt.sourceUrl,
            lines = lines,
            availableProviders = available,
        )
    }
    return null
}

val LyricProviders = listOf("Auto", "Unison", "Binimum", "LRCLIB", "KuGou")
