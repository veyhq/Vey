package su.vey.app.lyrics

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * Port of `braccato-types` (`vey/third-party/braccato-rust/crates/types/src/lib.rs`).
 * Shared, serializable lyric data used by parsers, engine, highlighters, and Compose renderers.
 */

@Serializable
data class BraccatoTranslation(
    val text: String,
    val lang: String,
)

@Serializable
enum class BraccatoSyncType {
    @SerialName("richsync")
    RICHSYNC,

    @SerialName("synced")
    SYNCED,

    @SerialName("none")
    NONE,
}

@Serializable
data class BraccatoPart(
    val startTimeMs: Double = 0.0,
    val words: String = "",
    val durationMs: Double = 0.0,
    val isBackground: Boolean? = null,
    val explicit: Boolean? = null,
)

@Serializable
data class BraccatoLyric(
    val startTimeMs: Double = 0.0,
    val words: String = "",
    val durationMs: Double = 0.0,
    val key: String? = null,
    val parts: List<BraccatoPart>? = null,
    val agent: String? = null,
    val translations: Map<String, String>? = null,
    val translation: BraccatoTranslation? = null,
    val romanization: String? = null,
    val timedRomanization: List<BraccatoPart>? = null,
    val isInstrumental: Boolean? = null,
) {
    val instrumental: Boolean
        get() = isInstrumental == true

    fun syncType(): BraccatoSyncType = when {
        !parts.isNullOrEmpty() -> BraccatoSyncType.RICHSYNC
        startTimeMs != 0.0 || durationMs != 0.0 -> BraccatoSyncType.SYNCED
        else -> BraccatoSyncType.NONE
    }
}

enum class BraccatoFormat {
    TTML,
    LRC,
    SRT,
    QRC,
    PLAIN,
}
