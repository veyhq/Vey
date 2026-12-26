package su.vey.app.data

import android.net.Uri
import android.util.Base64
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.LinkedHashMap
import java.util.concurrent.TimeUnit
import kotlin.math.abs

class LyricsClient {
    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    private val http = OkHttpClient.Builder()
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(12, TimeUnit.SECONDS)
        .callTimeout(18, TimeUnit.SECONDS)
        .followRedirects(true)
        .build()

    private val cache = object : LinkedHashMap<String, LyricChoice>(32, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, LyricChoice>?): Boolean =
            size > MAX_CACHE_SIZE
    }

    suspend fun fetch(
        title: String,
        artist: String,
        album: String? = null,
        durationMs: Long? = null,
        videoId: String? = null,
        preferredProvider: String? = null,
    ): LyricChoice? = withContext(Dispatchers.IO) {
        val cleanTitle = title.trim()
        val cleanArtist = artist.trim()
        if (cleanTitle.isEmpty() && cleanArtist.isEmpty() && videoId.isNullOrBlank()) return@withContext null

        val preferred = preferredProvider?.trim().orEmpty()
        val cacheKey = "${videoId.orEmpty()}|${cleanTitle.lowercase()}|${cleanArtist.lowercase()}"
        val isAuto = preferred.isEmpty() || preferred.equals("auto", ignoreCase = true)

        if (isAuto) {
            synchronized(cache) { cache[cacheKey] }?.let { return@withContext it }
        }

        val durationSecs = durationMs?.takeIf { it > 0L }?.let { (it + 500L) / 1000L }

        val candidates = coroutineScope {
            val unisonJob = async { safeCall { fetchUnison(cleanTitle, cleanArtist, album, durationSecs, durationMs, videoId) } }
            val binimumJob = async { safeCall { fetchBinimum(cleanTitle, cleanArtist, album, durationSecs, durationMs) } }
            val lrclibJob = async { safeCall { fetchLrclib(cleanTitle, cleanArtist, album, durationSecs, durationMs) } }
            val kugouJob = async { safeCall { fetchKugou(cleanTitle, cleanArtist, durationMs) } }

            listOfNotNull(
                unisonJob.await(),
                binimumJob.await(),
                lrclibJob.await(),
                kugouJob.await(),
            ).flatten()
        }

        if (candidates.isEmpty()) return@withContext null

        val available = candidates.map { it.provider }.distinct()
        val ranked = candidates.sortedWith(
            compareBy<LyricChoice> { syncRank(it.syncType) }
                .thenBy { providerRank(it.provider) },
        )

        val best = if (!isAuto) {
            ranked.firstOrNull { it.provider.equals(preferred, ignoreCase = true) } ?: ranked.first()
        } else {
            ranked.first()
        }.copy(availableProviders = available)

        if (isAuto) {
            synchronized(cache) { cache[cacheKey] = best }
        }
        best
    }

    private suspend fun <T> safeCall(block: suspend () -> T?): T? = try {
        block()
    } catch (_: Exception) {
        null
    }

    // ---- 1. Unison ----

    private fun fetchUnison(
        title: String,
        artist: String,
        album: String?,
        durationSecs: Long?,
        durationMs: Long?,
        videoId: String?,
    ): List<LyricChoice> {
        val urls = ArrayList<String>()
        if (!videoId.isNullOrBlank() && !videoId.startsWith("local:")) {
            urls.add("https://unison.betterlyrics.org/lyrics?v=${enc(videoId)}")
        }
        if (title.isNotBlank() && artist.isNotBlank()) {
            val qs = buildString {
                append("song=").append(enc(title))
                append("&artist=").append(enc(artist))
                if (!album.isNullOrBlank()) append("&album=").append(enc(album))
                if (durationSecs != null && durationSecs > 0) append("&duration=").append(durationSecs)
            }
            urls.add("https://unison.betterlyrics.org/lyrics?$qs")
        }

        for (url in urls) {
            val text = httpGet(url) ?: continue
            val root = parseJsonObj(text) ?: continue
            val data = root.obj("data") ?: continue
            if (data.bool("hidden") == true) continue
            val rawLyrics = data.str("lyrics")?.takeIf { it.isNotBlank() } ?: continue
            val choice = parseRawLyrics(
                provider = "Unison",
                raw = rawLyrics,
                sourceUrl = url,
                attribution = "Unison (BetterLyrics)",
                songDurationMs = durationMs,
            )
            if (choice != null) return listOf(choice)
        }
        return emptyList()
    }

    // ---- 2. Binimum ----

    private fun fetchBinimum(
        title: String,
        artist: String,
        album: String?,
        durationSecs: Long?,
        durationMs: Long?,
    ): List<LyricChoice> {
        if (title.isBlank() || artist.isBlank()) return emptyList()
        val qs = buildString {
            append("track=").append(enc(title))
            append("&artist=").append(enc(artist))
            if (!album.isNullOrBlank()) append("&album=").append(enc(album))
            if (durationSecs != null && durationSecs > 0) append("&duration=").append(durationSecs)
        }
        val body = httpGet("https://lyrics-api.binimum.org/?$qs") ?: return emptyList()
        val root = parseJsonObj(body) ?: return emptyList()
        val results = root.arr("results") ?: return emptyList()

        data class BiniItem(val url: String, val rank: Int)

        val items = results.mapNotNull { el ->
            val obj = el.obj() ?: return@mapNotNull null
            val lyricsUrl = obj.str("lyricsUrl")?.takeIf { it.startsWith("https://") } ?: return@mapNotNull null
            val rank = when (obj.str("timing_type")?.lowercase()) {
                "word" -> 0
                "line" -> 1
                else -> 2
            }
            BiniItem(lyricsUrl, rank)
        }.sortedBy { it.rank }.take(2)

        val out = ArrayList<LyricChoice>()
        for (item in items) {
            val raw = httpGet(item.url) ?: continue
            parseRawLyrics(
                provider = "Binimum",
                raw = raw,
                sourceUrl = item.url,
                attribution = "Binimum",
                songDurationMs = durationMs,
            )?.let(out::add)
            if (out.isNotEmpty()) break
        }
        return out
    }

    // ---- 3. LRCLIB ----

    private fun fetchLrclib(
        title: String,
        artist: String,
        album: String?,
        durationSecs: Long?,
        durationMs: Long?,
    ): List<LyricChoice> {
        if (title.isBlank() || artist.isBlank()) return emptyList()
        val out = ArrayList<LyricChoice>()

        val searchUrl = "https://lrclib.net/api/search?track_name=${enc(title)}&artist_name=${enc(artist)}"
        val searchBody = httpGet(searchUrl)
        if (searchBody != null) {
            val arr = try {
                json.parseToJsonElement(searchBody).jsonArray
            } catch (_: Exception) {
                null
            }
            val best = arr?.mapNotNull { it.obj() }
                ?.filter {
                    !it.str("syncedLyrics").isNullOrBlank() || !it.str("plainLyrics").isNullOrBlank()
                }
                ?.filter { rec ->
                    if (durationSecs == null) true
                    else {
                        val d = rec.double("duration") ?: return@filter true
                        abs(d - durationSecs.toDouble()) <= 20.0
                    }
                }
                ?.sortedWith(
                    compareBy<JsonObject> { if (!it.str("syncedLyrics").isNullOrBlank()) 0 else 1 }
                        .thenBy { rec ->
                            val d = rec.double("duration")
                            if (durationSecs != null && d != null) abs(d - durationSecs.toDouble()) else 0.0
                        },
                )
                ?.firstOrNull()

            if (best != null) {
                lrclibRecordToChoice(best, durationMs)?.let(out::add)
            }
        }

        if (out.isEmpty() && durationSecs != null && durationSecs > 0) {
            val getUrl = buildString {
                append("https://lrclib.net/api/get?track_name=").append(enc(title))
                append("&artist_name=").append(enc(artist))
                if (!album.isNullOrBlank()) append("&album_name=").append(enc(album))
                append("&duration=").append(durationSecs)
            }
            val getBody = httpGet(getUrl)
            val rec = getBody?.let(::parseJsonObj)
            if (rec != null) {
                lrclibRecordToChoice(rec, durationMs)?.let(out::add)
            }
        }
        return out
    }

    private fun lrclibRecordToChoice(rec: JsonObject, songDurationMs: Long?): LyricChoice? {
        val synced = rec.str("syncedLyrics")?.takeIf { it.isNotBlank() }
        val plain = rec.str("plainLyrics")?.takeIf { it.isNotBlank() }
        val id = rec.str("id")
        val sourceUrl = if (!id.isNullOrBlank()) "https://lrclib.net/api/get/$id" else "https://lrclib.net/"
        return when {
            synced != null -> parseRawLyrics("LRCLIB", synced, sourceUrl, "LRCLIB", songDurationMs)
            plain != null -> parseRawLyrics("LRCLIB", plain, sourceUrl, "LRCLIB", songDurationMs)
            else -> null
        }
    }

    // ---- 4. KuGou ----

    private fun fetchKugou(
        title: String,
        artist: String,
        durationMs: Long?,
    ): List<LyricChoice> {
        if (title.isBlank() || artist.isBlank()) return emptyList()
        val keyword = "$title - $artist"
        val searchUrl = "https://mobileservice.kugou.com/api/v3/search/song" +
            "?version=9108&plat=0&pagesize=6&showtype=0&keyword=${enc(keyword)}"
        val searchBody = httpGet(searchUrl) ?: return emptyList()
        val songs = parseJsonObj(searchBody)?.obj("data")?.arr("info") ?: return emptyList()

        val wantTitle = normalize(title)
        val wantArtist = normalize(artist)
        val hashes = ArrayList<String>()

        for (el in songs) {
            val song = el.obj() ?: continue
            val sTitle = normalize(song.str("songname").orEmpty())
            val sArtist = normalize(song.str("singername").orEmpty())
            if (sTitle != wantTitle) continue
            if (wantArtist.isNotEmpty() && !sArtist.contains(wantArtist) && !wantArtist.contains(sArtist)) continue
            if (durationMs != null && durationMs > 0) {
                val secs = song.double("duration")
                if (secs != null && abs(secs * 1000.0 - durationMs.toDouble()) > 10_000.0) continue
            }
            val hash = song.str("hash")?.takeIf { it.length == 32 } ?: continue
            if (hash !in hashes) hashes.add(hash)
            if (hashes.size >= 2) break
        }

        for (hash in hashes) {
            val lrcSearchUrl = "https://lyrics.kugou.com/search?ver=1&man=yes&client=pc&hash=${enc(hash)}"
            val lrcSearchBody = httpGet(lrcSearchUrl) ?: continue
            val cand = parseJsonObj(lrcSearchBody)?.arr("candidates")?.firstOrNull()?.obj() ?: continue
            val id = cand.str("id")?.takeIf { it.isNotBlank() } ?: continue
            val accesskey = cand.str("accesskey")?.takeIf { it.isNotBlank() } ?: continue

            val dlUrl = "https://lyrics.kugou.com/download?fmt=lrc&charset=utf8&client=pc&ver=1" +
                "&id=${enc(id)}&accesskey=${enc(accesskey)}"
            val dlBody = httpGet(dlUrl) ?: continue
            val contentB64 = parseJsonObj(dlBody)?.str("content")?.takeIf { it.isNotBlank() } ?: continue
            val decoded = try {
                String(Base64.decode(contentB64, Base64.DEFAULT), Charsets.UTF_8)
            } catch (_: Exception) {
                continue
            }
            val choice = parseRawLyrics("KuGou", decoded, dlUrl, "KuGou", durationMs)
            if (choice != null) return listOf(choice)
        }
        return emptyList()
    }

    // ---- Parsers powered by Kotlin port of braccato-rust (TTML / LRC / SRT / QRC / Plain) ----

    private fun parseRawLyrics(
        provider: String,
        raw: String,
        sourceUrl: String,
        attribution: String,
        songDurationMs: Long? = null,
    ): LyricChoice? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return null

        val durMs = (songDurationMs ?: 0L).toDouble()
        val format = su.vey.app.lyrics.BraccatoParsers.detectFormat(trimmed)
        val braccato = su.vey.app.lyrics.BraccatoParsers.parse(trimmed, durMs)
        if (braccato.isEmpty()) return null

        val hasWordSync = braccato.any { !it.parts.isNullOrEmpty() }
        val hasLineSync = braccato.any { it.startTimeMs > 0.0 || it.durationMs > 0.0 }
        val syncType = when {
            hasWordSync -> "wordsync"
            hasLineSync -> "synced"
            else -> "plain"
        }

        val lines = braccato.map { l ->
            LyricLine(
                startMs = if (hasLineSync) l.startTimeMs else null,
                endMs = if (hasLineSync) l.startTimeMs + l.durationMs else null,
                speaker = l.agent,
                text = l.words,
                translation = l.translation?.text ?: l.translations?.values?.firstOrNull(),
                romanization = l.romanization,
                words = l.parts.orEmpty().map { p ->
                    LyricWord(
                        startMs = p.startTimeMs,
                        endMs = p.startTimeMs + p.durationMs,
                        isBackground = p.isBackground == true,
                        text = p.words,
                    )
                },
                isInstrumental = l.instrumental,
                agent = l.agent,
            )
        }

        val formatLabel = when (format) {
            su.vey.app.lyrics.BraccatoFormat.TTML -> "ttml"
            su.vey.app.lyrics.BraccatoFormat.LRC -> "lrc"
            su.vey.app.lyrics.BraccatoFormat.SRT -> "srt"
            su.vey.app.lyrics.BraccatoFormat.QRC -> "qrc"
            su.vey.app.lyrics.BraccatoFormat.PLAIN -> "txt"
        }

        val creditNames = if (format == su.vey.app.lyrics.BraccatoFormat.LRC) {
            su.vey.app.lyrics.BraccatoParsers.lrcSongwriters(trimmed)
        } else emptyList()
        val fullAttribution = if (creditNames.isNotEmpty()) {
            "$attribution · ${creditNames.joinToString(", ")}"
        } else attribution

        return LyricChoice(
            provider = provider,
            syncType = syncType,
            format = formatLabel,
            attribution = fullAttribution,
            license = "",
            sourceUrl = sourceUrl,
            lines = lines,
            braccatoLyrics = braccato,
        )
    }

    // ---- Helpers ----

    private fun httpGet(url: String): String? {
        if (!url.startsWith("https://")) return null
        return try {
            val req = Request.Builder()
                .url(url)
                .header("User-Agent", "VeyAndroid/0.5.0")
                .header("Accept", "application/json, text/plain, application/xml, */*")
                .get()
                .build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return null
                res.body?.string()?.takeIf { it.isNotBlank() }
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun parseJsonObj(text: String): JsonObject? = try {
        val cleaned = text.trim()
            .removePrefix("callback(")
            .removePrefix("jsonp(")
            .removeSuffix(");")
            .removeSuffix(")")
        json.parseToJsonElement(cleaned).jsonObject
    } catch (_: Exception) {
        null
    }

    private fun enc(value: String): String = Uri.encode(value)

    private fun normalize(text: String): String =
        text.lowercase().filter { it.isLetterOrDigit() || it.isWhitespace() }
            .split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")

    private fun syncRank(syncType: String): Int = when (syncType.lowercase()) {
        "richsync", "wordsync" -> 0
        "synced" -> 1
        else -> 2
    }

    private fun providerRank(provider: String): Int = when (provider.lowercase()) {
        "unison" -> 0
        "binimum" -> 1
        "lrclib" -> 2
        "kugou" -> 3
        else -> 4
    }

    private fun JsonElement.obj(): JsonObject? = this as? JsonObject
    private fun JsonObject.obj(key: String): JsonObject? = this[key] as? JsonObject
    private fun JsonObject.arr(key: String): JsonArray? = this[key] as? JsonArray
    private fun JsonObject.str(key: String): String? = (this[key] as? JsonPrimitive)?.contentOrNull
    private fun JsonObject.double(key: String): Double? = (this[key] as? JsonPrimitive)?.doubleOrNull
    private fun JsonObject.bool(key: String): Boolean? =
        (this[key] as? JsonPrimitive)?.contentOrNull?.toBooleanStrictOrNull()

    companion object {
        private const val MAX_CACHE_SIZE = 32
    }
}
