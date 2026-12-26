package su.vey.app.lyrics

import kotlin.math.floor
import kotlin.math.max

/**
 * Port of `braccato-engine` (`vey/third-party/braccato-rust/crates/engine/src/lib.rs`)
 * and `braccato-slint::sweep` (`vey/third-party/braccato-rust/crates/slint/src/sweep.rs`).
 *
 * Renderer-independent lyric clock, overlapping duet stage selection,
 * line-sync word stagger phase, and letter-by-letter mask sweep planner.
 */
object BraccatoEngine {
    data class Playback(
        val timeMs: Double = 0.0,
        val playing: Boolean = false,
        val rate: Double = 1.0,
        val offsetMs: Double = 0.0,
    )

    data class FrameState(
        val line: Int?,
        val part: Int?,
        val previousLine: Int?,
        val nextLine: Int?,
        val syncType: BraccatoSyncType,
    )

    enum class StageRole {
        CURRENT,
        PREVIOUS,
        QUEUED,
        GONE,
    }

    data class StageSelection(
        val current: Int? = null,
        val previous: Int? = null,
    ) {
        fun role(index: Int): StageRole = when {
            previous == index -> StageRole.PREVIOUS
            current != null && index == current -> StageRole.CURRENT
            current != null && index < current -> StageRole.GONE
            else -> StageRole.QUEUED
        }
    }

    enum class StageItemKind {
        LINE,
        BLANK,
        INSTRUMENTAL,
        CREDITS,
    }

    data class StageItem(
        val kind: StageItemKind,
        val startTimeMs: Double,
        val endTimeMs: Double,
    )

    private const val STAGE_LEAD_MS = 500.0
    private const val STAGE_HANDOFF_MS = 120.0
    private const val STAGE_OVERLAP_MS = 150.0

    fun frame(lyrics: List<BraccatoLyric>, playback: Playback): FrameState {
        val time = playback.timeMs - playback.offsetMs
        val line = lyrics.indexOfLast { l ->
            l.startTimeMs <= time && time < l.startTimeMs + l.durationMs
        }.takeIf { it >= 0 }
        val active = line?.let { lyrics.getOrNull(it) }
        val part = active?.parts?.indexOfLast { p ->
            p.startTimeMs <= time && time < p.startTimeMs + p.durationMs
        }?.takeIf { it >= 0 }
        val syncType = when {
            active?.parts?.isNotEmpty() == true -> BraccatoSyncType.RICHSYNC
            active != null -> BraccatoSyncType.SYNCED
            else -> BraccatoSyncType.NONE
        }
        return FrameState(
            line = line,
            part = part,
            previousLine = line?.let { if (it > 0) it - 1 else null },
            nextLine = line?.let { if (it + 1 < lyrics.size) it + 1 else null },
            syncType = syncType,
        )
    }

    private fun stageOverlap(previous: StageItem, item: StageItem): Boolean =
        previous.kind == StageItemKind.LINE &&
            item.kind != StageItemKind.BLANK &&
            item.startTimeMs < previous.endTimeMs - STAGE_OVERLAP_MS

    fun stageSelection(lyrics: List<BraccatoLyric>, timeMs: Double): StageSelection {
        fun itemAt(index: Int): StageItem {
            val l = lyrics[index]
            val kind = when {
                l.instrumental -> StageItemKind.INSTRUMENTAL
                l.words.isBlank() -> StageItemKind.BLANK
                else -> StageItemKind.LINE
            }
            return StageItem(kind, l.startTimeMs, l.startTimeMs + l.durationMs)
        }

        val current = (lyrics.lastIndex downTo 0).firstOrNull { index ->
            val item = itemAt(index)
            val early = item.startTimeMs - STAGE_LEAD_MS
            val previous = if (index > 0) itemAt(index - 1) else null
            val enter = when {
                item.kind == StageItemKind.CREDITS && previous?.kind == StageItemKind.INSTRUMENTAL ->
                    (previous.startTimeMs + previous.endTimeMs) / 2.0
                previous == null || previous.kind != StageItemKind.LINE || stageOverlap(previous, item) ->
                    early
                else -> max(early, minOf(previous.endTimeMs, item.startTimeMs) - STAGE_HANDOFF_MS)
            }
            enter <= timeMs
        }

        val previous = current?.takeIf { it > 0 }?.let { it - 1 }?.takeIf { idx ->
            val prev = itemAt(idx)
            prev.kind == StageItemKind.LINE &&
                stageOverlap(prev, itemAt(idx + 1)) &&
                timeMs < prev.endTimeMs
        }
        return StageSelection(current = current, previous = previous)
    }

    fun stageRoles(lyrics: List<BraccatoLyric>, timeMs: Double): List<StageRole> {
        val sel = stageSelection(lyrics, timeMs)
        return List(lyrics.size) { sel.role(it) }
    }

    /**
     * Exact port of `line_sync_phase`: tracks the 50ms word stagger and 330ms highlight window.
     * Returns `(startedCount, finishedCount)`.
     */
    fun lineSyncPhase(lyric: BraccatoLyric, timeMs: Double): Pair<Int, Int> {
        val count = lyric.words.split(Regex("\\s+")).count { it.isNotEmpty() }
        val elapsed = timeMs - lyric.startTimeMs
        fun crossed(delay: Double): Int {
            if (elapsed < delay) return 0
            val v = floor((elapsed - delay) / 50.0)
            return if (!v.isFinite() || v >= count.toDouble()) count else (v.toInt() + 1).coerceAtMost(count)
        }
        return crossed(0.0) to crossed(330.0)
    }

    fun seekTime(lyric: BraccatoLyric, partIndex: Int? = null): Double {
        if (partIndex != null) {
            lyric.parts?.getOrNull(partIndex)?.let { return it.startTimeMs }
        }
        return lyric.startTimeMs
    }

    // ---- Letter Mask Sweep Planner (from braccato-slint/src/sweep.rs) ----

    data class SwipeRamp(
        val startFrom: Float = -0.2f,
        val endFrom: Float = -0.1f,
        val startTo: Float = 1.4f,
        val endTo: Float = 1.5f,
    )

    data class LetterSweep(
        val delayMs: Float,
        val durationMs: Float,
        val from: Float,
        val to: Float,
        val feather: Float,
    )

    fun planLetterMaskSweep(
        count: Int,
        durationMs: Float,
        ramp: SwipeRamp = SwipeRamp(),
    ): List<LetterSweep> {
        val values = floatArrayOf(ramp.startFrom, ramp.endFrom, ramp.startTo, ramp.endTo, durationMs)
        if (count <= 0 || values.any { !it.isFinite() } || durationMs <= 0f ||
            ramp.startTo <= ramp.startFrom || ramp.endTo <= ramp.endFrom
        ) {
            return emptyList()
        }
        val n = count.toFloat()
        fun startAt(time: Float): Float =
            ramp.startFrom + (ramp.startTo - ramp.startFrom) * time / durationMs

        return List(count) { index ->
            val i = index.toFloat()
            val begin = (durationMs * (i / n - ramp.endFrom) / (ramp.endTo - ramp.endFrom))
                .coerceIn(0f, durationMs)
            val finish = (durationMs * ((i + 1f) / n - ramp.startFrom) / (ramp.startTo - ramp.startFrom))
                .coerceIn(0f, durationMs)
            LetterSweep(
                delayMs = begin,
                durationMs = max(1f, finish - begin),
                from = startAt(begin) * n - i,
                to = startAt(finish) * n - i,
                feather = 0.1f * n,
            )
        }
    }
}
