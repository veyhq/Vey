package su.vey.app.lyrics

import java.util.regex.Pattern
import kotlin.math.max
import kotlin.math.roundToLong

/**
 * Robust, failure-proof parsers for synchronized lyric formats:
 * - TTML (Regex + XML-safe: parses <p begin="..." end="..."> and <span begin="..." end="...">word</span>
 *   without crashing on undeclared namespaces like xmlns:itunes, composer:* or unescaped quotes).
 * - LRC (multi-timestamp lines, word sync <mm:ss.xx>, [bg:...], [offset:...], songwriter credits).
 * - SRT, QRC, and Plain text.
 * - Automatic instrumental break insertion.
 */
object BraccatoParsers {
    private val LRC_DETECT = Regex("(?m)^\\[\\d+:\\d+(?:\\.\\d+)?]")
    private val SRT_DETECT = Regex("(?m)^\\d+\\s*\\r?\\n\\d{2}:\\d{2}:\\d{2}[,.]\\d+\\s*-->")
    private val QRC_DETECT = Regex("(?m)^\\[\\d+,\\d+]")
    private val LRC_LINE_TIME = Regex("\\[(\\d+:\\d+(?:[.:]\\d+)?)]")
    private val LRC_WORD_TIME = Regex("<(\\d+:\\d+(?:[.:]\\d+)?)>")
    private val LRC_OFFSET = Regex("(?i)^\\[offset:([+-]?(?:\\d+\\.?\\d*|\\.\\d+))]$")
    private val LRC_BG = Regex("(?s)\\[bg:(.*)]\\s*$")
    private val SRT_TIME = Regex("(?m)(\\d{2}:\\d{2}:\\d{2}[,.]\\d+)\\s*-->\\s*(\\d{2}:\\d{2}:\\d{2}[,.]\\d+)")
    private val HTML_TAG = Regex("<[^>]+>")
    private val QRC_LINE = Regex("^\\[(\\d+),(\\d+)](.*)$")
    private val QRC_WORD = Regex("\\((\\d+),(\\d+)\\)")

    // Precompiled regex for bulletproof TTML extraction
    private val TTML_P_PATTERN = Pattern.compile("(?si)<p\\b([^>]*)>(.*?)</p>")
    private val TTML_TAG_PATTERN = Pattern.compile("(?i)<span\\b([^>]*?)(/?)>|</span\\s*>|<br\\s*/?>")
    private val TTML_ATTR_PATTERN = Pattern.compile("([\\w:-]+)\\s*=\\s*(?:\"([^\"]*)\"|'([^']*)')")
    private val TTML_WS = Regex("\\s+")

    private class TtmlSpanFrame(
        val role: String,
        val begin: Double?,
        val end: Double?,
        val background: Boolean,
        val meta: Boolean,
        val explicit: Boolean,
        val timed: Boolean,
    ) {
        val allText = StringBuilder()
        val ownText = StringBuilder()
        var hasTimedChild = false
        var lastChildPartIndex = -1
    }

    private fun Char.isSpacing(): Boolean = isWhitespace() || this == '\u00A0'

    private const val NOTE_CHARS = "♪♫♬♩🎵🎶"
    private const val DEFAULT_INSTRUMENTAL_GAP_MS = 5000.0

    fun detectFormat(input: String): BraccatoFormat {
        val trimmed = input.trimStart()
        return when {
            trimmed.startsWith("<") && trimmed.lowercase().contains("<tt") -> BraccatoFormat.TTML
            LRC_DETECT.containsMatchIn(input) -> BraccatoFormat.LRC
            SRT_DETECT.containsMatchIn(input) -> BraccatoFormat.SRT
            input.contains("LyricContent=") || input.contains("<QrcInfos>") || QRC_DETECT.containsMatchIn(input) ->
                BraccatoFormat.QRC
            else -> BraccatoFormat.PLAIN
        }
    }

    fun parse(input: String, durationMs: Double = 0.0): List<BraccatoLyric> = when (detectFormat(input)) {
        BraccatoFormat.TTML -> parseTtml(input, durationMs)
        BraccatoFormat.LRC -> parseLrc(input, durationMs)
        BraccatoFormat.SRT -> parseSrt(input)
        BraccatoFormat.QRC -> parseQrc(input, durationMs)
        BraccatoFormat.PLAIN -> input.lineSequence()
            .map { it.trim() }
            .filter { it.isNotEmpty() }
            .map { BraccatoLyric(words = it) }
            .toList()
    }

    private fun parseClock(value: String): Double {
        val s = value.trim()
        if (s.endsWith("ms", ignoreCase = true)) return s.removeSuffix("ms").toDoubleOrNull() ?: 0.0
        if (s.endsWith("s", ignoreCase = true)) return (s.removeSuffix("s").toDoubleOrNull() ?: 0.0) * 1000.0
        val chunks = s.split(':')
        return when (chunks.size) {
            1 -> (chunks[0].toDoubleOrNull() ?: 0.0) * 1000.0
            2 -> (chunks[0].toDoubleOrNull() ?: 0.0) * 60_000.0 +
                (chunks[1].replace(':', '.').toDoubleOrNull() ?: 0.0) * 1000.0
            3 -> (chunks[0].toDoubleOrNull() ?: 0.0) * 3_600_000.0 +
                (chunks[1].toDoubleOrNull() ?: 0.0) * 60_000.0 +
                (chunks[2].replace(':', '.').toDoubleOrNull() ?: 0.0) * 1000.0
            else -> 0.0
        }
    }

    private fun parseLrcClock(raw: String): Double {
        val parts = raw.trim().split(':')
        if (parts.size != 2) return parseClock(raw)
        val min = parts[0].toDoubleOrNull() ?: 0.0
        val sec = parts[1].replace(':', '.').toDoubleOrNull() ?: 0.0
        return min * 60_000.0 + sec * 1000.0
    }

    // ---- TTML Parser (Braccato-faithful token scanner: preserves word gaps & nested spans) ----

    fun parseTtml(input: String, durationMs: Double = 0.0): List<BraccatoLyric> {
        val lyrics = ArrayList<BraccatoLyric>()

        // 1. Extract head metadata translations / transliterations if present
        val keyedTranslations = HashMap<String, String>()
        val keyedRoman = HashMap<String, String>()
        val headMatcher = Pattern.compile("(?si)<head\\b[^>]*>(.*?)</head>").matcher(input)
        if (headMatcher.find()) {
            val head = headMatcher.group(1).orEmpty()
            extractHeadTexts(head, "translation", keyedTranslations)
            extractHeadTexts(head, "transliteration", keyedRoman)
            // Fallback: <text for="key">...</text> directly inside metadata
            val textMatcher = Pattern.compile("(?si)<text\\b([^>]*)>(.*?)</text>").matcher(head)
            while (textMatcher.find()) {
                val attrs = parseAttrs(textMatcher.group(1))
                val targetKey = attrs["for"]
                val text = stripTagsAndClean(textMatcher.group(2).orEmpty())
                if (!targetKey.isNullOrBlank() && text.isNotBlank() && targetKey !in keyedTranslations) {
                    keyedTranslations[targetKey] = text
                }
            }
        }

        // 2. Parse <p> lines with a stack scanner so nested <span role="x-bg"> and
        //    whitespace text nodes between word spans are preserved (like braccato-rust).
        val pMatcher = TTML_P_PATTERN.matcher(input)
        while (pMatcher.find()) {
            val pAttrs = parseAttrs(pMatcher.group(1))
            val pBody = pMatcher.group(2).orEmpty()

            val pStart = pAttrs["begin"]?.let(::parseClock) ?: 0.0
            val pEnd = pAttrs["end"]?.let(::parseClock)
                ?: pAttrs["dur"]?.let { pStart + parseClock(it) }
            val key = pAttrs["key"] ?: pAttrs["id"]
            val agent = pAttrs["agent"]

            val parts = ArrayList<BraccatoPart>()
            val lineRaw = StringBuilder()
            val stack = ArrayDeque<TtmlSpanFrame>()
            var inlineTrans: String? = null
            var inlineRom: String? = null

            fun appendToPart(index: Int, addition: String) {
                if (index !in parts.indices || addition.isEmpty()) return
                val existing = parts[index].words
                val add = if (existing.isEmpty() || existing.last().isSpacing()) {
                    addition.trimStart()
                } else {
                    addition
                }
                if (add.isNotEmpty()) {
                    parts[index] = parts[index].copy(words = existing + add)
                }
            }

            fun registerPartWithAncestors(index: Int) {
                for (ancestor in stack) {
                    ancestor.hasTimedChild = true
                    ancestor.lastChildPartIndex = index
                }
            }

            fun emitPart(frame: TtmlSpanFrame, start: Double, end: Double): Int? {
                var words = TTML_WS.replace(cleanXmlEntities(frame.ownText.toString()), " ")
                if (words.isBlank()) return null
                if (parts.isEmpty() || parts.last().words.lastOrNull()?.isSpacing() == true) {
                    words = words.trimStart()
                }
                if (words.isBlank()) return null
                parts.add(
                    BraccatoPart(
                        startTimeMs = start,
                        words = words,
                        durationMs = max(0.0, end - start),
                        isBackground = frame.background,
                        explicit = frame.explicit,
                    ),
                )
                return parts.lastIndex
            }

            fun handleText(raw: String) {
                if (raw.isEmpty()) return
                val clean = TTML_WS.replace(cleanXmlEntities(HTML_TAG.replace(raw, "")), " ")
                if (clean.isEmpty()) return
                if (stack.isNotEmpty()) {
                    for (frame in stack) frame.allText.append(clean)
                }
                val metaFrame = stack.lastOrNull { it.meta }
                if (metaFrame != null) {
                    metaFrame.ownText.append(clean)
                    return
                }
                // Keep background vocals readable on line-synced/inactive rendering
                if (lineRaw.isNotEmpty() &&
                    stack.any { it.role == "x-bg" } &&
                    !lineRaw[lineRaw.length - 1].isSpacing() &&
                    !clean.first().isSpacing()
                ) {
                    lineRaw.append(' ')
                }
                lineRaw.append(clean)
                if (stack.isEmpty()) {
                    if (parts.isNotEmpty()) appendToPart(parts.lastIndex, clean)
                    return
                }
                val top = stack.last()
                // Text between timed children (including gaps inside wrapper/x-bg spans)
                // belongs to the most recent child part so word spacing survives.
                if (top.lastChildPartIndex >= 0) {
                    appendToPart(top.lastChildPartIndex, clean)
                } else {
                    top.ownText.append(clean)
                }
            }

            val tagMatcher = TTML_TAG_PATTERN.matcher(pBody)
            var cursor = 0
            while (tagMatcher.find()) {
                if (tagMatcher.start() > cursor) {
                    handleText(pBody.substring(cursor, tagMatcher.start()))
                }
                val attrsRaw = tagMatcher.group(1)
                val token = tagMatcher.group()
                if (attrsRaw != null) {
                    val attrs = parseAttrs(attrsRaw)
                    val role = attrs["role"]?.lowercase().orEmpty()
                    val parent = stack.lastOrNull()
                    val isBg = role == "x-bg" || parent?.background == true
                    val begin = attrs["begin"]?.let(::parseClock)
                    val end = attrs["end"]?.let(::parseClock)
                        ?: attrs["dur"]?.let { d -> begin?.plus(parseClock(d)) }
                    val frame = TtmlSpanFrame(
                        role = role,
                        begin = begin,
                        end = end,
                        background = isBg,
                        meta = role == "x-translation" || role == "x-roman",
                        explicit = attrs["explicit"] == "true" || attrs["obscene"] == "true",
                        timed = attrs.containsKey("begin") || attrs.containsKey("end") || attrs.containsKey("dur"),
                    )
                    if (tagMatcher.group(2) != "/") {
                        stack.addLast(frame)
                    }
                } else if (token.startsWith("</")) {
                    if (stack.isNotEmpty()) {
                        val frame = stack.removeLast()
                        when {
                            frame.meta -> {
                                val txt = TTML_WS.replace(frame.ownText.toString(), " ").trim()
                                if (txt.isNotBlank()) {
                                    if (frame.role == "x-translation") {
                                        inlineTrans = listOfNotNull(inlineTrans, txt).joinToString(" ")
                                    } else {
                                        inlineRom = listOfNotNull(inlineRom, txt).joinToString(" ")
                                    }
                                }
                            }
                            frame.hasTimedChild -> {
                                val direct = TTML_WS.replace(cleanXmlEntities(frame.ownText.toString()), " ")
                                if (direct.isNotBlank() && frame.lastChildPartIndex >= 0) {
                                    appendToPart(frame.lastChildPartIndex, direct)
                                }
                            }
                            !frame.timed && frame.role != "x-bg" -> {
                                // Untimed inline formatting/grouping span: fold its text into
                                // the enclosing timed word (or emit at line timing at top level).
                                val parent = stack.lastOrNull()
                                if (parent != null) {
                                    parent.ownText.append(frame.ownText)
                                } else {
                                    val index = emitPart(frame, pStart, pEnd ?: pStart)
                                    if (index != null) registerPartWithAncestors(index)
                                }
                            }
                            else -> {
                                val start = frame.begin ?: pStart
                                val end = frame.end
                                    ?: if (frame.role == "x-bg") (pEnd ?: start) else start
                                val index = emitPart(frame, start, end)
                                if (index != null) registerPartWithAncestors(index)
                            }
                        }
                    }
                } else {
                    // <br/>
                    handleText(" ")
                }
                cursor = tagMatcher.end()
            }
            if (cursor < pBody.length) handleText(pBody.substring(cursor))

            var lineText = TTML_WS.replace(lineRaw.toString(), " ").trim()
            if (lineText.isEmpty()) {
                lineText = stripTagsAndClean(pBody)
            }

            if (lineText.isNotEmpty()) {
                val dur = pEnd?.let { max(0.0, it - pStart) } ?: 0.0
                val translation = inlineTrans ?: key?.let { keyedTranslations[it] }
                val roman = inlineRom ?: key?.let { keyedRoman[it] }

                lyrics.add(
                    BraccatoLyric(
                        startTimeMs = pStart,
                        words = lineText,
                        durationMs = dur,
                        key = key,
                        parts = parts.takeIf { it.isNotEmpty() },
                        agent = agent,
                        translation = translation?.let { BraccatoTranslation(it, "") },
                        romanization = roman,
                    ),
                )
            }
        }

        // Fill missing line durations from next line start or song duration
        for (i in lyrics.indices) {
            val l = lyrics[i]
            if (l.durationMs <= 0.0) {
                val nextStart = lyrics.getOrNull(i + 1)?.startTimeMs ?: durationMs
                if (nextStart > l.startTimeMs) {
                    lyrics[i] = l.copy(durationMs = nextStart - l.startTimeMs)
                }
            }
        }

        return insertInstrumentalBreaks(lyrics, durationMs, DEFAULT_INSTRUMENTAL_GAP_MS)
    }

    private fun extractHeadTexts(head: String, tag: String, out: MutableMap<String, String>) {
        val blockMatcher = Pattern.compile("(?si)<$tag\\b([^>]*)>(.*?)</$tag>").matcher(head)
        while (blockMatcher.find()) {
            val attrs = parseAttrs(blockMatcher.group(1))
            val blockKey = attrs["for"] ?: attrs["key"]
            val body = blockMatcher.group(2).orEmpty()
            val texts = ArrayList<Pair<String?, String>>()
            val textMatcher = Pattern.compile("(?si)<text\\b([^>]*)>(.*?)</text>").matcher(body)
            while (textMatcher.find()) {
                val textAttrs = parseAttrs(textMatcher.group(1))
                val t = stripTagsAndClean(textMatcher.group(2).orEmpty())
                if (t.isNotBlank()) texts.add((textAttrs["for"] ?: textAttrs["key"]) to t)
            }
            if (texts.isNotEmpty()) {
                for ((textKey, t) in texts) {
                    val key = textKey ?: blockKey
                    if (!key.isNullOrBlank() && key !in out) out[key] = t
                }
            } else if (!blockKey.isNullOrBlank()) {
                val content = stripTagsAndClean(body)
                if (content.isNotBlank()) out[blockKey] = content
            }
        }
    }

    private fun stripTagsAndClean(raw: String): String =
        TTML_WS.replace(cleanXmlEntities(HTML_TAG.replace(raw, " ")), " ").trim()

    private fun parseAttrs(raw: String?): Map<String, String> {
        if (raw.isNullOrBlank()) return emptyMap()
        val map = HashMap<String, String>()
        val m = TTML_ATTR_PATTERN.matcher(raw)
        while (m.find()) {
            val key = m.group(1)?.substringAfter(':')?.lowercase() ?: continue
            val v = m.group(2) ?: m.group(3) ?: ""
            map[key] = v
        }
        return map
    }

    private fun cleanXmlEntities(s: String): String =
        s.replace("&nbsp;", " ")
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&#39;", "'")
            .replace("&#34;", "\"")

    // ---- LRC Parser ----

    fun parseLrc(input: String, durationMs: Double = 0.0): List<BraccatoLyric> {
        var offsetMs = 0.0
        data class Entry(var lyric: BraccatoLyric, val closedAt: Double?)
        val entries = ArrayList<Entry>()

        for (rawLine in input.lineSequence()) {
            val raw = rawLine.trim()
            if (raw.isEmpty()) continue
            val offMatch = LRC_OFFSET.matchEntire(raw)
            if (offMatch != null) {
                offsetMs = (offMatch.groupValues[1].toDoubleOrNull() ?: 0.0) * 1000.0
                continue
            }
            val starts = LRC_LINE_TIME.findAll(raw).map { parseLrcClock(it.groupValues[1]) }.toList()
            if (starts.isEmpty()) continue

            val start = starts.minOrNull() ?: 0.0
            val statedEnd = starts.maxOrNull() ?: start
            val body = LRC_LINE_TIME.replace(raw, "").trim()
            val bgMatch = LRC_BG.find(body)
            val lead = if (bgMatch != null) body.substring(0, bgMatch.range.first) else body
            if (isCreditLine(lead)) continue

            val parts = ArrayList<BraccatoPart>()
            val wordsBuf = StringBuilder()
            var closedAt: Double? = null

            closedAt = parseLrcSegment(lead, false, parts, wordsBuf, closedAt)
            if (bgMatch != null) {
                closedAt = parseLrcSegment(bgMatch.groupValues[1], true, parts, wordsBuf, closedAt)
            }
            if (parts.lastOrNull()?.words?.isBlank() == true) {
                val closing = parts.removeAt(parts.lastIndex)
                closedAt = if (closedAt == null) closing.startTimeMs else max(closedAt, closing.startTimeMs)
            }
            val fullWords = wordsBuf.toString().trim()
            val cleanWords = if (fullWords.all { it.isWhitespace() || it in NOTE_CHARS }) "" else fullWords
            entries.add(
                Entry(
                    lyric = BraccatoLyric(
                        startTimeMs = start,
                        words = cleanWords,
                        durationMs = max(0.0, statedEnd - start),
                        parts = parts.takeIf { it.isNotEmpty() },
                    ),
                    closedAt = closedAt ?: statedEnd.takeIf { starts.size > 1 },
                ),
            )
        }

        entries.sortBy { it.lyric.startTimeMs }
        for (i in entries.indices) {
            val nextStart = entries.getOrNull(i + 1)?.lyric?.startTimeMs
            val statedEnd = entries[i].closedAt
            var l = entries[i].lyric
            val newDur = when {
                statedEnd != null -> max(0.0, statedEnd - l.startTimeMs)
                nextStart != null && l.durationMs == 0.0 -> max(0.0, nextStart - l.startTimeMs)
                l.durationMs == 0.0 && durationMs > l.startTimeMs -> durationMs - l.startTimeMs
                else -> l.durationMs
            }
            val fixedParts = l.parts?.let { pList ->
                pList.mapIndexed { p, part ->
                    if (part.durationMs != 0.0) part
                    else {
                        val end = pList.getOrNull(p + 1)?.startTimeMs
                            ?: statedEnd
                            ?: nextStart
                            ?: (l.startTimeMs + newDur)
                        part.copy(durationMs = max(0.0, end - part.startTimeMs))
                    }
                }
            }
            entries[i].lyric = l.copy(durationMs = newDur, parts = fixedParts)
        }

        val sung = entries
            .map { (lyric, _) ->
                lyric.copy(
                    startTimeMs = lyric.startTimeMs - offsetMs,
                    parts = lyric.parts?.map { it.copy(startTimeMs = it.startTimeMs - offsetMs) },
                )
            }
            .filter { it.words.isNotBlank() }

        return insertInstrumentalBreaks(sung, durationMs, DEFAULT_INSTRUMENTAL_GAP_MS)
    }

    private fun parseLrcSegment(
        source: String,
        background: Boolean,
        parts: MutableList<BraccatoPart>,
        fullText: StringBuilder,
        initialClosedAt: Double?,
    ): Double? {
        var cursor = 0
        var prevIdx: Int? = null
        var closedAt = initialClosedAt

        for (match in LRC_WORD_TIME.findAll(source)) {
            val fragment = source.substring(cursor, match.range.first)
            fullText.append(fragment)
            if (prevIdx != null) {
                val p = parts[prevIdx]
                parts[prevIdx] = p.copy(words = p.words + fragment)
            }
            val time = parseLrcClock(match.groupValues[1])
            if (prevIdx != null) {
                val p = parts[prevIdx]
                parts[prevIdx] = p.copy(durationMs = max(0.0, time - p.startTimeMs))
                if (parts[prevIdx].words.isBlank()) {
                    closedAt = time
                }
            }
            parts.add(
                BraccatoPart(
                    startTimeMs = time,
                    words = "",
                    durationMs = 0.0,
                    isBackground = background,
                ),
            )
            prevIdx = parts.lastIndex
            cursor = match.range.last + 1
        }
        val tail = source.substring(cursor)
        fullText.append(tail)
        if (prevIdx != null) {
            val p = parts[prevIdx]
            parts[prevIdx] = p.copy(words = p.words + tail)
            if (parts[prevIdx].words.isBlank()) {
                val closing = parts.removeAt(prevIdx)
                closedAt = if (closedAt == null) closing.startTimeMs else max(closedAt, closing.startTimeMs)
            }
        }
        return closedAt
    }

    fun insertInstrumentalBreaks(
        lyrics: List<BraccatoLyric>,
        songDurationMs: Double,
        gapThresholdMs: Double = DEFAULT_INSTRUMENTAL_GAP_MS,
    ): List<BraccatoLyric> {
        if (lyrics.isEmpty()) return lyrics
        fun instrumental(start: Double, dur: Double) = BraccatoLyric(
            startTimeMs = start,
            durationMs = dur,
            words = "",
            parts = emptyList(),
            isInstrumental = true,
        )
        val result = ArrayList<BraccatoLyric>(lyrics.size + 4)
        if (lyrics.first().startTimeMs > gapThresholdMs) {
            result.add(instrumental(0.0, lyrics.first().startTimeMs))
        }
        for (i in lyrics.indices) {
            val lyric = lyrics[i]
            result.add(lyric)
            val next = lyrics.getOrNull(i + 1)
            if (next != null) {
                val end = lyric.startTimeMs + lyric.durationMs
                val gap = next.startTimeMs - end
                if (gap > gapThresholdMs) {
                    result.add(instrumental(end, gap))
                }
            }
        }
        val last = lyrics.last()
        val end = last.startTimeMs + last.durationMs
        val outro = songDurationMs - end
        if (songDurationMs > 0 && outro > gapThresholdMs) {
            result.add(instrumental(end, outro))
        }
        return result
    }

    fun parseSrt(input: String): List<BraccatoLyric> {
        return input.split(Regex("\\r?\\n\\r?\\n")).mapNotNull { block ->
            val match = SRT_TIME.find(block) ?: return@mapNotNull null
            fun toMs(v: String): Double {
                val norm = v.replace(',', '.')
                var n = parseClock(norm)
                val frac = norm.substringAfter('.', "")
                if (frac.length < 3) n = ((n / 10.0).roundToLong() * 10.0)
                return n
            }
            val start = toMs(match.groupValues[1])
            val end = toMs(match.groupValues[2])
            val text = block.substring(match.range.last + 1)
                .lineSequence()
                .map { HTML_TAG.replace(it, "") }
                .joinToString("\n")
                .trim()
            if (text.isEmpty()) null
            else BraccatoLyric(startTimeMs = start, words = text, durationMs = max(0.0, end - start))
        }
    }

    fun parseQrc(input: String, durationMs: Double = 0.0): List<BraccatoLyric> {
        val unwrapped = if (input.contains("LyricContent=\"")) {
            val m = Pattern.compile("LyricContent=\"([^\"]*)\"").matcher(input)
            if (m.find()) m.group(1).orEmpty() else input
        } else input

        val lyrics = unwrapped.lineSequence().mapNotNull { rawLine ->
            val match = QRC_LINE.matchEntire(rawLine.trim()) ?: return@mapNotNull null
            val start = match.groupValues[1].toDoubleOrNull() ?: return@mapNotNull null
            val dur = match.groupValues[2].toDoubleOrNull() ?: return@mapNotNull null
            val body = match.groupValues[3]

            var cursor = 0
            val parts = ArrayList<BraccatoPart>()
            val text = StringBuilder()
            for (wm in QRC_WORD.findAll(body)) {
                val words = body.substring(cursor, wm.range.first)
                val at = wm.groupValues[1].toDoubleOrNull() ?: start
                val d = wm.groupValues[2].toDoubleOrNull() ?: 0.0
                text.append(words)
                parts.add(BraccatoPart(startTimeMs = at, words = words, durationMs = d))
                cursor = wm.range.last + 1
            }
            val tail = body.substring(cursor)
            text.append(tail)
            if (parts.isNotEmpty()) {
                val last = parts.last()
                val fixedDur = if (last.durationMs == 0.0) max(0.0, durationMs - last.startTimeMs) else last.durationMs
                parts[parts.lastIndex] = last.copy(words = last.words + tail, durationMs = fixedDur)
            }
            BraccatoLyric(
                startTimeMs = start,
                words = text.toString(),
                durationMs = if (dur > 0.0) dur else max(0.0, durationMs - start),
                parts = parts.takeIf { it.isNotEmpty() },
            )
        }.toList()
        return insertInstrumentalBreaks(lyrics, durationMs, DEFAULT_INSTRUMENTAL_GAP_MS)
    }

    fun lrcSongwriters(input: String): List<String> {
        val names = LinkedHashSet<String>()
        for (rawLine in input.lineSequence()) {
            val line = rawLine.trim()
            if (line.startsWith("[") && line.endsWith("]")) {
                val inner = line.substring(1, line.lastIndex)
                val sep = inner.indexOf(':')
                if (sep > 0) {
                    val tag = inner.substring(0, sep).lowercase()
                    if (tag == "au" || tag == "lr") {
                        splitCreditNames(inner.substring(sep + 1)).forEach(names::add)
                    }
                }
            }
            val stripped = LRC_BG.replace(LRC_LINE_TIME.replace(line, ""), "").trim()
            val sep = stripped.indexOfFirst { it == ':' || it == '：' }
            if (sep > 0 && isSongwriterRole(stripped.substring(0, sep))) {
                splitCreditNames(stripped.substring(sep + 1)).forEach(names::add)
            }
        }
        return names.toList()
    }

    private fun splitCreditNames(value: String): List<String> =
        value.split('/', '、', '，', ',')
            .map { it.trim() }
            .filter { it.isNotEmpty() }

    private fun isCreditLine(value: String): Boolean {
        val sep = value.trim().indexOfFirst { it == ':' || it == '：' }
        if (sep <= 0) return false
        val role = value.trim().substring(0, sep)
        val names = value.trim().substring(sep + 1)
        return names.isNotBlank() && isCreditRole(role)
    }

    private fun isSongwriterRole(rawRole: String): Boolean {
        val role = rawRole.lowercase().filterNot { it.isWhitespace() }
        val exact = setOf(
            "au", "lr", "词", "詞", "作词", "作詞", "曲", "作曲", "词曲", "詞曲",
            "lyricsby", "writtenby", "composedby", "lyricist", "composer",
        )
        if (role in exact) return true
        val parts = setOf("词", "詞", "作词", "作詞", "曲", "作曲", "词曲", "詞曲")
        return role.split('/', '&', '、', ',', '，', '・', '·').any { it in parts }
    }

    private fun isCreditRole(role: String): Boolean {
        if (isSongwriterRole(role)) return true
        val r = role.trim().lowercase()
        return r in setOf(
            "编曲", "編曲", "和声", "和聲", "混音", "演唱", "原唱", "翻唱",
            "produced by", "arranged by", "producer", "arranger",
            "vocals", "guitar", "bass", "drums",
        )
    }
}
