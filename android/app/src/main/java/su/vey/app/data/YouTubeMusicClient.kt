package su.vey.app.data

import android.content.Context
import android.net.Uri
import android.os.Build
import android.util.Base64
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.File
import java.io.IOException
import java.security.SecureRandom
import java.util.Collections
import java.util.LinkedHashMap
import java.util.concurrent.Callable
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutorCompletionService
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.regex.Pattern

data class ResolvedStream(
    val url: String,
    val userAgent: String,
    val mimeType: String,
    val bitrate: Long,
    val durationSecs: Long,
    val webOrigin: String? = null,
    val needsStreamingToken: Boolean = false,
)

private data class YtAuth(
    val apiKey: String,
    val visitorData: String?,
    val fetchedAtMs: Long,
)

private data class PlayerClient(
    val name: String,
    val version: String,
    val headerName: String,
    val host: String,
    val origin: String,
)

private data class CachedStream(
    val stream: ResolvedStream,
    val cachedAtMs: Long,
)

private data class CipheredAudio(
    val baseUrl: String,
    val sigParam: String,
    val sig: String?,
    val n: String?,
    val mimeType: String,
    val bitrate: Long,
)

class YouTubeMusicClient {
    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    // One shared browser-like identity: YouTube binds visitorData and PO tokens to cookies.
    private val cookieJar = object : CookieJar {
        private val store = ConcurrentHashMap<String, List<Cookie>>()

        override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
            if (cookies.isEmpty()) return
            val key = url.host
            val current = store[key].orEmpty().toMutableList()
            for (cookie in cookies) {
                current.removeAll { it.name == cookie.name }
                current.add(cookie)
            }
            store[key] = current
        }

        override fun loadForRequest(url: HttpUrl): List<Cookie> {
            val now = System.currentTimeMillis()
            return store.entries
                .filter { (host, _) -> url.host == host || url.host.endsWith(".$host") }
                .flatMap { it.value }
                .filter { it.expiresAt > now }
        }
    }

    private val http = OkHttpClient.Builder()
        .connectTimeout(12, TimeUnit.SECONDS)
        .readTimeout(25, TimeUnit.SECONDS)
        .writeTimeout(15, TimeUnit.SECONDS)
        .callTimeout(30, TimeUnit.SECONDS)
        .followRedirects(true)
        .cookieJar(cookieJar)
        .build()

    private val jsonMediaType = "application/json; charset=utf-8".toMediaType()
    private val random = SecureRandom()

    private val authLock = Any()
    private val bgScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val racePool = Executors.newCachedThreadPool()
    private val prewarmingIds = Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())
    private val forceSabrIds = Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())

    @Volatile
    private var appContext: Context? = null

    @Volatile
    private var botGuardMinter: BotGuardMinter? = null

    @Volatile
    private var prewarmStarted = false

    @Volatile
    private var cachedAuth: YtAuth? = null

    @Volatile
    private var cachedSignatureTimestamp: Int? = null

    @Volatile
    private var signatureTimestampFetchedAtMs = 0L

    @Volatile
    var sessionCookie: String? = null
        private set

    @Volatile
    var sessionSapisid: String? = null
        private set

    @Volatile
    var lastStreamError: String? = null
        private set

    val isSignedIn: Boolean
        get() = !sessionSapisid.isNullOrBlank() && !sessionCookie.isNullOrBlank()

    fun setSessionCookie(raw: String?) {
        val parsed = parseSessionCookie(raw)
        sessionCookie = parsed?.first
        sessionSapisid = parsed?.second
        botGuardMinter?.setSessionCookie(sessionCookie)
        synchronized(streamCache) { streamCache.clear() }
        cachedAuth = null
        appContext?.getSharedPreferences("vey_prefs", Context.MODE_PRIVATE)?.edit()?.apply {
            if (parsed != null) putString(PREF_YT_COOKIE, parsed.first)
            else remove(PREF_YT_COOKIE)
            apply()
        }
    }

    private fun loadStoredSession(context: Context) {
        if (sessionCookie != null) return
        val raw = context.getSharedPreferences("vey_prefs", Context.MODE_PRIVATE)
            .getString(PREF_YT_COOKIE, null)
        val parsed = parseSessionCookie(raw)
        sessionCookie = parsed?.first
        sessionSapisid = parsed?.second
    }

    private fun parseSessionCookie(raw: String?): Pair<String, String>? {
        val header = raw?.trim().orEmpty()
        if (header.isEmpty()) return null
        val cookies = LinkedHashMap<String, String>()
        for (part in header.split(';')) {
            val trimmed = part.trim()
            val eq = trimmed.indexOf('=')
            if (eq <= 0) continue
            val name = trimmed.substring(0, eq).trim()
            val value = trimmed.substring(eq + 1).trim().trim('"')
            if (name.isEmpty() || value.isEmpty() || value.any { it.isISOControl() }) continue
            cookies[name] = value
        }
        val sapisid = cookies["SAPISID"]
            ?: cookies["__Secure-3PAPISID"]
            ?: cookies["__Secure-1PAPISID"]
            ?: return null
        val cookieHeader = cookies.entries.joinToString("; ") { (name, value) -> "$name=$value" }
        return cookieHeader to sapisid
    }

    private fun sapisidHash(sapisid: String, origin: String): String {
        val ts = System.currentTimeMillis() / 1000L
        val digest = java.security.MessageDigest.getInstance("SHA-1")
            .digest("$ts $sapisid $origin".toByteArray(Charsets.UTF_8))
        val hex = digest.joinToString("") { "%02x".format(it) }
        return "${ts}_${hex}"
    }

    val mintState: StateFlow<MintEngineState>?
        get() = botGuardMinter?.status

    private val streamCache = object : LinkedHashMap<String, CachedStream>(64, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, CachedStream>?): Boolean =
            size > MAX_STREAM_CACHE
    }

    /**
     * Warms homepage auth (`visitorData` + `apiKey`), HTTP/2 connections,
     * native `fast-tube` QuickJS solver, and the BotGuard PO-token minter on startup
     * so the very first song click resolves with minimal delay.
     */
    fun prewarmEngine(context: Context, force: Boolean = false) {
        appContext = context.applicationContext
        loadStoredSession(context.applicationContext)
        if (botGuardMinter == null) {
            synchronized(authLock) {
                if (botGuardMinter == null) {
                    botGuardMinter = BotGuardMinter(context.applicationContext, http)
                }
            }
        }
        if (prewarmStarted && !force) return
        prewarmStarted = true
        botGuardMinter?.setSessionCookie(sessionCookie)
        bgScope.launch {
            runCatching { FastTubeNative.ensureInitialized(context.applicationContext, http) }
        }
        bgScope.launch {
            runCatching { getSignatureTimestamp() }
        }
        bgScope.launch {
            val auth = runCatching { getAuth(forceRefresh = force) }.getOrNull()
            runCatching { botGuardMinter?.prewarmBlocking(auth?.visitorData) }
        }
    }

    fun prewarmTracks(tracks: List<Track>, limit: Int = 2) {
        val ids = tracks
            .filter { !it.isLocal && isValidVideoId(it.videoId) }
            .map { it.videoId.trim() }
            .distinct()
            .take(limit)
        if (ids.isEmpty()) return
        for (id in ids) {
            val cached = synchronized(streamCache) {
                streamCache[id]?.takeIf { System.currentTimeMillis() - it.cachedAtMs < STREAM_TTL_MS }
            }
            if (cached != null) continue
            if (!prewarmingIds.add(id)) continue
            bgScope.launch {
                try {
                    runCatching { resolveAudioStreamBlocking(id, forceRefresh = false) }
                    runCatching {
                        val minter = botGuardMinter
                        if (minter != null && minter.isReady && minter.getCachedStreamingToken(id) == null) {
                            minter.mintTokensBlocking(id, cachedAuth?.visitorData)
                        }
                    }
                } finally {
                    prewarmingIds.remove(id)
                }
            }
        }
    }

    fun markForceSabr(videoId: String) {
        if (videoId.isNotBlank()) forceSabrIds.add(videoId.trim())
    }

    // ---- Auth / Guest Visitor Context ----

    private fun getAuth(forceRefresh: Boolean = false): YtAuth {
        val now = System.currentTimeMillis()
        if (!forceRefresh) {
            cachedAuth?.takeIf { now - it.fetchedAtMs < AUTH_TTL_MS }?.let { return it }
        }
        synchronized(authLock) {
            val freshNow = System.currentTimeMillis()
            if (!forceRefresh) {
                cachedAuth?.takeIf { freshNow - it.fetchedAtMs < AUTH_TTL_MS }?.let { return it }
            }
            val (visitor, key) = scrapeHomepageContext()
            val previous = cachedAuth
            val auth = YtAuth(
                apiKey = key?.takeIf { it.isNotBlank() }
                    ?: previous?.apiKey?.takeIf { it.isNotBlank() }
                    ?: YT_API_KEY_DEFAULT,
                visitorData = visitor?.takeIf { it.isNotBlank() }
                    ?: previous?.visitorData?.takeIf { it.isNotBlank() },
                fetchedAtMs = freshNow,
            )
            cachedAuth = auth
            return auth
        }
    }

    private fun scrapeHomepageContext(): Pair<String?, String?> {
        return try {
            val req = Request.Builder()
                .url("https://music.youtube.com/")
                .header("User-Agent", WEB_SCRAPE_UA)
                .header("Accept-Language", ACCEPT_LANGUAGE)
                .header("Cookie", sessionCookie ?: "SOCS=CAI; CONSENT=YES+1")
                .get()
                .build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return null to null
                val html = res.body?.string().orEmpty()
                if (html.isEmpty()) return null to null

                val cfg = extractYtCfg(html)
                val visitor = cfg?.obj("INNERTUBE_CONTEXT")
                    ?.obj("client")
                    ?.str("visitorData")
                    ?.takeIf { it.isNotBlank() }
                    ?: matchFirst(VISITOR_REGEX, html)
                val key = cfg?.str("INNERTUBE_API_KEY")
                    ?.takeIf { it.isNotBlank() }
                    ?: matchFirst(API_KEY_REGEX, html)
                visitor to key
            }
        } catch (_: Exception) {
            null to null
        }
    }

    private fun getSignatureTimestamp(): Int? {
        val now = System.currentTimeMillis()
        if (now - signatureTimestampFetchedAtMs < signatureTimestampTtlMs()) return cachedSignatureTimestamp
        synchronized(authLock) {
            val freshNow = System.currentTimeMillis()
            if (freshNow - signatureTimestampFetchedAtMs < signatureTimestampTtlMs()) return cachedSignatureTimestamp
            var homepageLoaded = false
            var playerScriptLoaded = false
            val timestamp = runCatching {
                val request = Request.Builder()
                    .url("https://music.youtube.com/")
                    .header("User-Agent", WEB_SCRAPE_UA)
                    .header("Cookie", "SOCS=CAI; CONSENT=YES+1")
                    .get()
                    .build()
                http.newCall(request).execute().use responseUse@{ response ->
                    if (!response.isSuccessful) return@responseUse null
                    val html = response.body?.string().orEmpty()
                    homepageLoaded = html.isNotEmpty()
                    val playerPath = matchFirst(PLAYER_JS_URL_REGEX, html) ?: return@responseUse null
                    val playerRequest = Request.Builder()
                        .url("https://music.youtube.com$playerPath")
                        .header("User-Agent", WEB_SCRAPE_UA)
                        .get()
                        .build()
                    http.newCall(playerRequest).execute().use playerUse@{ playerResponse ->
                        if (!playerResponse.isSuccessful) return@playerUse null
                        val playerJs = playerResponse.body?.string().orEmpty()
                        playerScriptLoaded = playerJs.isNotEmpty()
                        matchFirst(SIGNATURE_TIMESTAMP_REGEX, playerJs)
                            ?.toIntOrNull()
                            ?.takeIf { it > 0 }
                    }
                }
            }.getOrNull()
            Log.d(TAG, "player sts lookup: homepage=$homepageLoaded script=$playerScriptLoaded found=${timestamp != null}")
            cachedSignatureTimestamp = timestamp
            signatureTimestampFetchedAtMs = freshNow
            return timestamp
        }
    }

    private fun signatureTimestampTtlMs(): Long =
        if (cachedSignatureTimestamp == null) SIGNATURE_TIMESTAMP_RETRY_MS else AUTH_TTL_MS

    private fun extractYtCfg(html: String): JsonObject? {
        val marker = "ytcfg.set("
        var searchFrom = 0
        while (true) {
            val pos = html.indexOf(marker, searchFrom)
            if (pos < 0) return null
            var idx = pos + marker.length
            while (idx < html.length && html[idx].isWhitespace()) idx++
            if (idx >= html.length || html[idx] != '{') {
                searchFrom = pos + marker.length
                continue
            }
            val raw = extractJsonObject(html, idx) ?: run {
                searchFrom = pos + marker.length
                continue
            }
            val parsed = try {
                json.parseToJsonElement(raw).jsonObject
            } catch (_: Exception) {
                null
            }
            if (parsed != null && (parsed.containsKey("INNERTUBE_API_KEY") || parsed.containsKey("INNERTUBE_CONTEXT"))) {
                return parsed
            }
            searchFrom = pos + marker.length
        }
    }

    private fun extractJsonObject(text: String, start: Int): String? {
        var depth = 0
        var inString = false
        var escaped = false
        for (i in start until text.length) {
            val ch = text[i]
            if (inString) {
                if (escaped) {
                    escaped = false
                } else if (ch == '\\') {
                    escaped = true
                } else if (ch == '"') {
                    inString = false
                }
            } else {
                when (ch) {
                    '"' -> inString = true
                    '{' -> depth++
                    '}' -> {
                        depth--
                        if (depth == 0) return text.substring(start, i + 1)
                    }
                }
            }
        }
        return null
    }

    private fun matchFirst(pattern: Pattern, text: String): String? {
        val m = pattern.matcher(text)
        return if (m.find()) m.group(1) else null
    }

    // ---- Innertube WEB_REMIX helpers ----

    private fun webRemixContext(visitor: String?): JsonObject = buildJsonObject {
        putJsonObject("client") {
            put("clientName", "WEB_REMIX")
            put("clientVersion", YT_REMIX_VERSION)
            put("hl", "en")
            put("gl", "US")
            put("originalUrl", "https://music.youtube.com")
            if (!visitor.isNullOrBlank()) {
                put("visitorData", visitor)
            }
        }
        putJsonObject("user") {
            put("lockedSafetyMode", false)
        }
    }

    private fun postWebRemix(
        endpoint: String,
        body: JsonObject,
        auth: YtAuth,
        continuation: String? = null,
    ): JsonObject? {
        val base = "https://music.youtube.com/youtubei/v1/$endpoint"
        val encodedCont = continuation?.takeIf { it.isNotBlank() }?.let { Uri.encode(it) }
        val urls = listOf(
            if (encodedCont != null) "$base?prettyPrint=false&continuation=$encodedCont"
            else "$base?prettyPrint=false",
            if (encodedCont != null) "$base?key=${auth.apiKey}&prettyPrint=false&continuation=$encodedCont"
            else "$base?key=${auth.apiKey}&prettyPrint=false",
        )
        val payload = body.toString().toRequestBody(jsonMediaType)
        for (url in urls) {
            try {
                val builder = Request.Builder()
                    .url(url)
                    .header("User-Agent", WEB_UA)
                    .header("Content-Type", "application/json")
                    .header("X-Goog-Api-Format-Version", "1")
                    .header("Origin", "https://music.youtube.com")
                    .header("Referer", "https://music.youtube.com/")
                    .header("Accept-Language", ACCEPT_LANGUAGE)
                    .header("x-youtube-client-name", "67")
                    .header("x-youtube-client-version", YT_REMIX_VERSION)
                if (!auth.visitorData.isNullOrBlank()) {
                    builder.header("X-Goog-Visitor-Id", auth.visitorData)
                }
                val cookie = sessionCookie
                val sapisid = sessionSapisid
                if (!cookie.isNullOrBlank() && !sapisid.isNullOrBlank()) {
                    builder.header("Cookie", cookie)
                    builder.header("Authorization", "SAPISIDHASH ${sapisidHash(sapisid, "https://music.youtube.com")}")
                    builder.header("X-Goog-AuthUser", "0")
                }
                http.newCall(builder.post(payload).build()).execute().use { res ->
                    if (!res.isSuccessful) return@use
                    val raw = res.body?.string().orEmpty()
                    if (raw.isBlank()) return@use
                    return json.parseToJsonElement(raw).jsonObject
                }
            } catch (_: Exception) {
                // Try next URL
            }
        }
        return null
    }

    private fun postWebRemixWithRefresh(
        endpoint: String,
        continuation: String? = null,
        bodyBuilder: (YtAuth) -> JsonObject,
    ): JsonObject? {
        val auth = getAuth(forceRefresh = false)
        postWebRemix(endpoint, bodyBuilder(auth), auth, continuation)?.let { return it }
        val fresh = getAuth(forceRefresh = true)
        return postWebRemix(endpoint, bodyBuilder(fresh), fresh, continuation)
    }

    // ---- Public API: Home ----

    suspend fun home(): CatalogResponse = withContext(Dispatchers.IO) {
        val response = postWebRemixWithRefresh("browse") { auth ->
            buildJsonObject {
                put("context", webRemixContext(auth.visitorData))
                put("browseId", "FEmusic_home")
            }
        }
        val shelves = response?.let(::parseBrowseShelves).orEmpty().toMutableList()

        // If FEmusic_home returns empty shelves, fall back to a curated search shelf.
        if (shelves.isEmpty()) {
            val fallback = searchInternal("top music hits", 24)
            if (fallback.isNotEmpty()) {
                val quick = fallback.take(8)
                val hits = fallback.drop(8).take(12)
                val more = fallback.drop(20)
                shelves.add(
                    HomeShelf(
                        key = "quick_picks",
                        title = "Швидкий вибір",
                        subtitle = "Популярні треки з YouTube Music",
                        kind = "quick_picks",
                        items = quick.mapIndexed { i, t -> t.toHomeItem(i) },
                    ),
                )
                if (hits.isNotEmpty()) {
                    shelves.add(
                        HomeShelf(
                            key = "top_hits",
                            title = "Хіти зараз",
                            subtitle = "Свіжа добірка",
                            kind = "song",
                            items = hits.mapIndexed { i, t -> t.toHomeItem(i) },
                        ),
                    )
                }
                if (more.isNotEmpty()) {
                    shelves.add(
                        HomeShelf(
                            key = "more_hits",
                            title = "Більше музики",
                            kind = "songs",
                            items = more.mapIndexed { i, t -> t.toHomeItem(i) },
                        ),
                    )
                }
            }
        }

        if (shelves.isEmpty()) {
            throw IOException("Немає інтернету або YouTube Music тимчасово недоступний.")
        }

        CatalogResponse(
            updatedAt = System.currentTimeMillis(),
            sections = shelves.take(10),
        )
    }

    // ---- Public API: Search ----

    suspend fun search(query: String, limit: Int = 30): List<Track> = withContext(Dispatchers.IO) {
        val clean = query.trim()
        if (clean.isEmpty()) return@withContext emptyList()
        searchInternal(clean, limit.coerceIn(1, 60))
    }

    private fun searchInternal(query: String, limit: Int): List<Track> {
        val response = postWebRemixWithRefresh("search") { auth ->
            buildJsonObject {
                put("context", webRemixContext(auth.visitorData))
                put("query", query)
            }
        } ?: throw IOException("Не вдалося підключитися до YouTube Music.")

        return parseSearchTracks(response, limit)
    }

    // ---- Public API: Artist ----

    suspend fun artist(idOrQuery: String, isId: Boolean = false): ArtistPageModel? =
        withContext(Dispatchers.IO) {
            val clean = idOrQuery.trim()
            if (clean.isEmpty()) return@withContext null

            val artistId = if (isId && clean.startsWith("UC")) {
                clean
            } else {
                val primary = clean.split(',', '&', '·', ';').firstOrNull()?.trim().orEmpty()
                    .ifEmpty { clean }
                resolveArtistBrowseId(primary)
            } ?: return@withContext null

            val jsonResp = postWebRemixWithRefresh("browse") { auth ->
                buildJsonObject {
                    put("context", webRemixContext(auth.visitorData))
                    put("browseId", artistId)
                }
            } ?: return@withContext null

            parseArtistPage(artistId, jsonResp)
        }

    private fun resolveArtistBrowseId(query: String): String? {
        val attempts = listOf(SEARCH_PARAMS_ARTISTS, null)
        for (params in attempts) {
            val resp = postWebRemixWithRefresh("search") { auth ->
                buildJsonObject {
                    put("context", webRemixContext(auth.visitorData))
                    put("query", query)
                    if (params != null) put("params", params)
                }
            } ?: continue
            val id = parseArtistIdFromSearch(resp, query)
            if (id != null) return id
        }
        return null
    }

    private fun parseArtistIdFromSearch(root: JsonObject, query: String): String? {
        val target = normalizeText(query)
        val candidates = ArrayList<Pair<String, String>>()

        fun visit(el: JsonElement, depth: Int) {
            if (depth > 20) return
            when (el) {
                is JsonObject -> {
                    for (key in listOf("musicCardShelfRenderer", "musicResponsiveListItemRenderer", "musicTwoRowItemRenderer")) {
                        val node = el.obj(key) ?: continue
                        val id = node.obj("navigationEndpoint")?.obj("browseEndpoint")?.str("browseId")
                            ?: node.obj("title")?.arr("runs")?.firstOrNull()?.obj()
                                ?.obj("navigationEndpoint")?.obj("browseEndpoint")?.str("browseId")
                        if (id != null && id.startsWith("UC")) {
                            val title = node.obj("title")?.let(::extractText)
                                ?: node.arr("flexColumns")?.firstOrNull()?.obj()
                                    ?.obj("musicResponsiveListItemFlexColumnRenderer")
                                    ?.obj("text")?.let(::extractText)
                                ?: ""
                            candidates.add(id to title)
                        }
                    }
                    for (child in el.values) visit(child, depth + 1)
                }
                is JsonArray -> el.forEach { visit(it, depth + 1) }
                else -> Unit
            }
        }

        visit(root, 0)
        if (target.isNotEmpty()) {
            candidates.firstOrNull { normalizeText(it.second) == target }?.let { return it.first }
        }
        return candidates.firstOrNull()?.first
    }

    // ---- Public API: Public Playlist Import ----

    suspend fun importPlaylist(urlOrId: String): Pair<String, List<Track>> =
        withContext(Dispatchers.IO) {
            val rawId = extractPlaylistId(urlOrId)
                ?: throw IOException("Не вдалося розпізнати ID плейлиста YouTube Music.")
            val browseId = if (rawId.startsWith("VL")) rawId else "VL$rawId"

            var title = ""
            val tracks = ArrayList<Track>()
            val seenIds = HashSet<String>()
            var continuation: String? = null
            val seenTokens = HashSet<String>()

            repeat(3) { pageIndex ->
                val resp = postWebRemixWithRefresh("browse", continuation) { auth ->
                    buildJsonObject {
                        put("context", webRemixContext(auth.visitorData))
                        if (continuation != null) {
                            put("continuation", continuation)
                        } else {
                            put("browseId", browseId)
                        }
                    }
                } ?: if (pageIndex == 0) {
                    throw IOException("Плейлист приватний, недоступний або немає інтернету.")
                } else {
                    return@repeat
                }

                if (title.isEmpty()) {
                    title = parsePlaylistTitle(resp).orEmpty()
                }
                val (rows, next) = parsePlaylistPage(resp)
                for (row in rows) {
                    if (row.videoId.isNotBlank() && seenIds.add(row.videoId)) {
                        tracks.add(row)
                    }
                }
                if (next.isNullOrBlank() || !seenTokens.add(next)) {
                    return@withContext (title.ifBlank { "YouTube Music · $rawId" }) to tracks
                }
                continuation = next
            }

            (title.ifBlank { "YouTube Music · $rawId" }) to tracks
        }

    suspend fun collectionTracks(browseId: String): List<Track> = withContext(Dispatchers.IO) {
        val clean = browseId.trim()
        if (clean.isEmpty()) return@withContext emptyList()
        if (clean.startsWith("VL")) {
            return@withContext try {
                importPlaylist(clean).second
            } catch (_: Exception) {
                emptyList()
            }
        }
        val resp = postWebRemixWithRefresh("browse") { auth ->
            buildJsonObject {
                put("context", webRemixContext(auth.visitorData))
                put("browseId", clean)
            }
        } ?: return@withContext emptyList()

        val tracks = ArrayList<Track>()
        val seen = HashSet<String>()
        parseBrowseShelves(resp).flatMap { it.items }.forEach { item ->
            val t = item.toTrack()
            if (isValidVideoId(t.videoId) && seen.add(t.videoId)) {
                tracks.add(t)
            }
        }
        tracks
    }

    // ---- Public API: YouTube Music Radio / Autoplay ----

    /**
     * Fetches the YouTube Music radio queue (`RDAMVM<videoId>`) used for autoplay.
     * Sends the signed-in account cookie + SAPISIDHASH when available so the mix is
     * personalised; guests still receive the public radio mix.
     */
    suspend fun radioTracks(videoId: String, limit: Int = 24): List<Track> = withContext(Dispatchers.IO) {
        val seed = videoId.trim()
        if (!isValidVideoId(seed)) return@withContext emptyList()
        val out = ArrayList<Track>()
        val seen = HashSet<String>()
        var continuation: String? = null
        repeat(2) { page ->
            val resp = postWebRemixWithRefresh("next", continuation) { auth ->
                buildJsonObject {
                    put("context", webRemixContext(auth.visitorData))
                    if (continuation != null) {
                        put("continuation", continuation)
                    } else {
                        put("videoId", seed)
                        put("playlistId", "RDAMVM$seed")
                        put("isAudioOnly", true)
                        put("enablePersistentPlaylistPanel", true)
                    }
                }
            } ?: return@repeat
            val (tracks, next) = parseRadioPage(resp)
            for (t in tracks) {
                if (out.size >= limit) break
                if (t.videoId == seed) continue
                if (isValidVideoId(t.videoId) && seen.add(t.videoId)) out.add(t)
            }
            if (out.size >= limit || next.isNullOrBlank() || next == continuation) {
                return@withContext out
            }
            continuation = next
        }
        out
    }

    private fun parseRadioPage(root: JsonObject): Pair<List<Track>, String?> {
        val tracks = ArrayList<Track>()
        var next: String? = null
        fun visit(el: JsonElement, depth: Int) {
            if (depth > 32) return
            when (el) {
                is JsonObject -> {
                    el.obj("playlistPanelVideoRenderer")?.let { renderer ->
                        parseRadioTrack(renderer)?.let(tracks::add)
                    }
                    el.obj("continuationItemRenderer")
                        ?.obj("continuationEndpoint")
                        ?.obj("continuationCommand")
                        ?.str("token")
                        ?.takeIf { it.isNotBlank() }
                        ?.let { next = it }
                    el.arr("continuations")?.forEach { c ->
                        c.obj()?.obj("nextContinuationData")?.str("continuation")
                            ?.takeIf { it.isNotBlank() }
                            ?.let { next = it }
                    }
                    el.values.forEach { visit(it, depth + 1) }
                }
                is JsonArray -> el.forEach { visit(it, depth + 1) }
                else -> Unit
            }
        }
        visit(root, 0)
        return tracks to next
    }

    private fun parseRadioTrack(renderer: JsonObject): Track? {
        if (renderer.str("isPlayable") == "false") return null
        val id = renderer.str("videoId")?.takeIf(::isValidVideoId) ?: return null
        val title = renderer.obj("title")?.let(::extractText)?.trim().orEmpty()
        if (title.isEmpty()) return null
        val byline = renderer.obj("longBylineText") ?: renderer.obj("shortBylineText")
        val artist = byline?.let(::extractText).orEmpty().trim()
            .substringBefore(" • ").substringBefore(" · ").trim()
        val duration = renderer.obj("lengthText")?.let(::extractText)?.let(::parseDurationSecs) ?: 0.0
        return Track(
            videoId = id,
            title = title,
            artist = artist,
            album = "",
            thumbnailUrl = bestThumbnailUrl(renderer),
            durationSecs = duration,
            kind = "song",
            hasVideo = false,
        )
    }

    // ---- Public API: Direct Audio Stream Resolution ----

    fun invalidateStream(videoId: String) {
        if (videoId.isBlank()) return
        synchronized(streamCache) {
            streamCache.remove(videoId)
        }
    }

    fun resolveAudioStreamBlocking(videoId: String, forceRefresh: Boolean = false): ResolvedStream {
        val id = videoId.trim()
        if (!isValidVideoId(id)) {
            throw IOException("Некоректний ідентифікатор треку: $id")
        }

        val ctx = appContext
        val now = System.currentTimeMillis()

        // 0. Check already-extracted local fast-tube Ogg cache (0ms instant play)
        if (ctx != null && !forceRefresh) {
            val cachedOgg = File(File(ctx.cacheDir, "vey_sabr"), "$id.ogg")
            if (cachedOgg.isFile && cachedOgg.length() > 4096L) {
                lastStreamError = null
                return ResolvedStream(
                    url = Uri.fromFile(cachedOgg).toString(),
                    userAgent = WEB_UA,
                    mimeType = "audio/ogg",
                    bitrate = 160_000L,
                    durationSecs = 0L,
                )
            }
        }

        if (!forceRefresh) {
            synchronized(streamCache) {
                val entry = streamCache[id]
                if (entry != null && now - entry.cachedAtMs < STREAM_TTL_MS) {
                    lastStreamError = null
                    return entry.stream
                } else if (entry != null) {
                    streamCache.remove(id)
                }
            }
        }

        val minter = botGuardMinter
        val cipherSolver: ((String?, String?) -> Pair<String?, String?>?)? = ctx?.let { c ->
            { sig, n ->
                if (FastTubeNative.ensureInitialized(c, http)) {
                    FastTubeNative.solveCipher(id, sig, n)
                } else {
                    null
                }
            }
        }

        // 1. Try SABR fast path first (ANDROID_VR client - no PO tokens, ~200ms)
        if (ctx != null) {
            tryFastTubeExtraction(ctx, minter, id)?.let { sabrStream ->
                lastStreamError = null
                cacheStream(id, sabrStream)
                return sabrStream
            }
        }

        var lastError: String? = null
        for (attempt in 0 until 2) {
            val auth = getAuth(forceRefresh = attempt > 0)
            val signatureTimestamp = getSignatureTimestamp()
            val playerToken = minter?.getCachedPlayerToken(auth.visitorData)
                ?: auth.visitorData?.let { minter?.mintPlayerTokenBlocking(it) }

            // Use the official YouTube Music Android identity before generic fallbacks.
            val officialClient = AUDIO_PLAYER_CLIENTS.first()
            val officialResult = resolvePlayerCandidate(
                auth, officialClient, id, playerToken, signatureTimestamp, cipherSolver,
            )
            val officialCandidate = officialResult.first?.let { attachPoTokenIfReady(it, minter, id) }
            val officialError = officialResult.second
            if (officialError != null) lastError = officialError
            var primaryBotCheck = officialError?.startsWith("BOT_CHECK:") == true
            var bestOverall = officialCandidate
            if (officialCandidate != null && containerRank(officialCandidate.mimeType) == 0 &&
                officialCandidate.bitrate >= 96_000L
            ) {
                lastStreamError = null
                cacheStream(id, officialCandidate)
                return officialCandidate
            }

            // Keep generic fallback fan-out small; a bot-check applies to the network.
            val primaryClients = AUDIO_PLAYER_CLIENTS.drop(1).take(2)
            val completion = ExecutorCompletionService<Pair<ResolvedStream?, String?>>(racePool)
            val futures = if (primaryBotCheck) emptyList() else primaryClients.map { client ->
                completion.submit(Callable {
                    resolvePlayerCandidate(auth, client, id, playerToken, signatureTimestamp, cipherSolver)
                })
            }
            for (i in futures.indices) {
                val res = runCatching { completion.take().get() }.getOrNull() ?: continue
                val candidate = res.first
                val err = res.second
                if (err != null) {
                    lastError = err
                    if (err.startsWith("BOT_CHECK:")) primaryBotCheck = true
                }
                if (candidate != null) {
                    val enriched = attachPoTokenIfReady(candidate, minter, id)
                    if (containerRank(enriched.mimeType) == 0 && enriched.bitrate >= 96_000L) {
                        futures.forEach { it.cancel(true) }
                        lastStreamError = null
                        cacheStream(id, enriched)
                        return enriched
                    }
                    if (bestOverall == null || isBetterStream(enriched, bestOverall)) {
                        bestOverall = enriched
                    }
                } else if (primaryBotCheck) {
                    // The official profile already answered the bot-check; stop other requests.
                    futures.forEach { it.cancel(true) }
                    break
                }
            }
            if (bestOverall != null) {
                lastStreamError = null
                cacheStream(id, bestOverall)
                return bestOverall
            }

            // 3. Fallback batch. After a bot-check, only the tokenless progressive profile is left.
            val fallbackClients = if (primaryBotCheck) {
                AUDIO_PLAYER_CLIENTS.filter { it.name == "WEB_CREATOR" || it.name == "IOS_PRODUCER" }
            } else {
                AUDIO_PLAYER_CLIENTS.drop(1 + primaryClients.size)
            }
            if (fallbackClients.isNotEmpty()) {
                val fallbackPlayerToken = if (minter != null && playerToken.isNullOrBlank()) {
                    auth.visitorData?.let(minter::mintPlayerTokenBlocking)
                } else playerToken
                val fbCompletion = ExecutorCompletionService<Pair<ResolvedStream?, String?>>(racePool)
                val fbFutures = fallbackClients.map { client ->
                    fbCompletion.submit(Callable {
                        resolvePlayerCandidate(auth, client, id, fallbackPlayerToken, signatureTimestamp, cipherSolver)
                    })
                }
                var fallbackBotCheck = false
                for (i in fallbackClients.indices) {
                    val res = runCatching { fbCompletion.take().get() }.getOrNull() ?: continue
                    val candidate = res.first
                    val err = res.second
                    if (err != null) {
                        lastError = err
                        if (err.startsWith("BOT_CHECK:")) fallbackBotCheck = true
                    }
                    if (candidate != null) {
                        val enriched = attachPoTokenIfReady(candidate, minter, id)
                        if (containerRank(enriched.mimeType) == 0 && enriched.bitrate >= 96_000L) {
                            fbFutures.forEach { it.cancel(true) }
                            lastStreamError = null
                            cacheStream(id, enriched)
                            return enriched
                        }
                        if (bestOverall == null || isBetterStream(enriched, bestOverall)) {
                            bestOverall = enriched
                        }
                    } else if (fallbackBotCheck) {
                        fbFutures.forEach { it.cancel(true) }
                        break
                    }
                }
                if (bestOverall != null) {
                    lastStreamError = null
                    cacheStream(id, bestOverall)
                    return bestOverall
                }
            }
            if (primaryBotCheck) break
        }

        // The native WEB_REMIX SABR request carries freshly minted BotGuard tokens;
        // it can succeed even when the earlier tokenless direct player request bot-checks.
        if (ctx != null) {
            val retryAuth = getAuth().let { auth ->
                val minted = minter?.mintTokensBlocking(id, auth.visitorData)
                if (minted == null) null else auth.copy(visitorData = minted.visitorData) to minted
            }
            if (retryAuth != null) {
                val (auth, minted) = retryAuth
                AUDIO_PLAYER_CLIENTS.filter { it.name == "VISIONOS" || it.name == "ANDROID" }.forEach { client ->
                    resolvePlayerCandidate(auth, client, id, null, null, cipherSolver)
                        .first?.let { candidate ->
                            val enriched = attachPoTokenIfReady(candidate, minter, id)
                            lastStreamError = null
                            cacheStream(id, enriched)
                            return enriched
                        }
                }
                resolvePlayerCandidate(
                    auth,
                    AUDIO_PLAYER_CLIENTS.first { it.name == "WEB_REMIX" },
                    id,
                    minted.playerToken,
                    getSignatureTimestamp(),
                    cipherSolver,
                ).first?.let { candidate ->
                    val enriched = attachPoTokenIfReady(candidate, minter, id)
                    lastStreamError = null
                    cacheStream(id, enriched)
                    return enriched
                }
            }
            tryFastTubeExtraction(ctx, minter, id)?.let { sabrStream ->
                lastStreamError = null
                cacheStream(id, sabrStream)
                return sabrStream
            }
        }

        // If still failing without a session, surface a clear sign-in hint on bot check.
        val errMsg = if (lastError?.startsWith("BOT_CHECK:") == true && !isSignedIn) {
            "YouTube блокує анонімне відтворення з цієї мережі (bot-check). Вимкніть VPN/проксі або спробуйте іншу мережу."
        } else {
            lastError?.removePrefix("BOT_CHECK:")?.trim()
                ?: "Не вдалося отримати аудіопотік YouTube Music."
        }
        lastStreamError = errMsg
        throw IOException(errMsg)
    }

    private fun attachPoTokenIfReady(
        stream: ResolvedStream,
        minter: BotGuardMinter?,
        videoId: String,
    ): ResolvedStream {
        if (!stream.needsStreamingToken || minter == null || stream.url.contains("pot=")) return stream
        val token = minter.getCachedStreamingToken(videoId)
            ?: minter.mintTokensBlocking(videoId, cachedAuth?.visitorData)?.streamingToken
        if (token.isNullOrBlank()) return stream
        val sep = if (stream.url.contains('?')) '&' else '?'
        return stream.copy(url = "${stream.url}${sep}pot=${Uri.encode(token)}")
    }

    private fun tryFastTubeExtraction(
        ctx: Context,
        minter: BotGuardMinter?,
        videoId: String,
    ): ResolvedStream? {
        if (!FastTubeNative.ensureInitialized(ctx, http)) return null

        // 1. Try fast path without tokens (ANDROID_VR client - no PO tokens needed)
        var extracted = FastTubeNative.extractAudioOgg(
            cacheDir = ctx.cacheDir,
            videoId = videoId,
            cookie = sessionCookie,
            visitorData = "",
            playerToken = "",
            streamingToken = "",
        )
        if (extracted != null) {
            val (oggFile, durationSecs) = extracted
            return ResolvedStream(
                url = Uri.fromFile(oggFile).toString(),
                userAgent = WEB_UA,
                mimeType = "audio/ogg",
                bitrate = 160_000L,
                durationSecs = durationSecs,
            )
        }

        // 2. Fallback: try with BotGuard tokens (WEB_MUSIC / WEB_REMIX)
        val minted = minter?.mintTokensBlocking(videoId, cachedAuth?.visitorData) ?: return null
        extracted = FastTubeNative.extractAudioOgg(
            cacheDir = ctx.cacheDir,
            videoId = videoId,
            cookie = sessionCookie,
            visitorData = minted.visitorData,
            playerToken = minted.playerToken,
            streamingToken = minted.streamingToken,
        ) ?: return null
        val (oggFile, durationSecs) = extracted
        return ResolvedStream(
            url = Uri.fromFile(oggFile).toString(),
            userAgent = WEB_UA,
            mimeType = "audio/ogg",
            bitrate = 160_000L,
            durationSecs = durationSecs,
        )
    }

    private fun cacheStream(videoId: String, stream: ResolvedStream) {
        synchronized(streamCache) {
            streamCache[videoId] = CachedStream(stream, System.currentTimeMillis())
        }
    }

    private fun resolvePlayerCandidate(
        auth: YtAuth,
        client: PlayerClient,
        videoId: String,
        playerToken: String?,
        signatureTimestamp: Int?,
        cipherSolver: ((String?, String?) -> Pair<String?, String?>?)? = null,
    ): Pair<ResolvedStream?, String?> {
        val (response, error) = callPlayerEndpoint(auth, client, videoId, playerToken, signatureTimestamp)
        if (error != null || response == null) return null to error
        return pickBestAudio(response, client, videoId, cipherSolver) to null
    }

    private fun callPlayerEndpoint(
        auth: YtAuth,
        client: PlayerClient,
        videoId: String,
        playerToken: String? = null,
        signatureTimestamp: Int? = null,
    ): Pair<JsonObject?, String?> {
        val isWeb = client.name == "WEB_REMIX" || client.name == "WEB_CREATOR" || client.name == "WEB"
        val ua = userAgentForClient(client)
        val body = buildJsonObject {
            putJsonObject("context") {
                putJsonObject("client") {
                    put("clientName", client.name)
                    put("clientVersion", client.version)
                    put("hl", "en")
                    put("gl", "US")
                    auth.visitorData?.takeIf { it.isNotBlank() }?.let { put("visitorData", it) }
                    when (client.name) {
                        "VISIONOS" -> {
                            put("deviceMake", "Apple")
                            put("deviceModel", "RealityDevice17,1")
                            put("osName", "visionOS")
                            put("osVersion", "26.5.23O471")
                            put("userAgent", ua)
                        }
                        "ANDROID_VR" -> {
                            put("deviceMake", "Oculus")
                            put("deviceModel", "Quest 3")
                            put("osName", "Android")
                            put("osVersion", "12L")
                            put("androidSdkVersion", 32)
                            put("userAgent", ua)
                        }
                        "IOS" -> {
                            put("deviceMake", "Apple")
                            put("deviceModel", "iPhone16,2")
                            put("osName", "iPhone")
                            put("osVersion", "18.3.2.22D82")
                            put("userAgent", ua)
                        }
                        "ANDROID" -> {
                            put("androidSdkVersion", 34)
                            put("userAgent", ua)
                        }
                        "ANDROID_MUSIC" -> {
                            put("osName", "Android")
                            put("osVersion", Build.VERSION.RELEASE)
                            put("androidSdkVersion", Build.VERSION.SDK_INT)
                            put("userAgent", ua)
                        }
                        "TVHTML5" -> {
                            put("osName", "Tizen")
                            put("osVersion", "2.4.0")
                            put("deviceMake", "Samsung")
                            put("deviceModel", "UKS9800")
                            put("userAgent", ua)
                        }
                        "IOS_PRODUCER" -> {
                            put("deviceMake", "Apple")
                            put("deviceModel", "iPhone16,2")
                            put("osName", "iPhone")
                            put("osVersion", "18.6.2.22G100")
                        }
                    }
                }
                putJsonObject("user") {
                    put("lockedSafetyMode", false)
                }
            }
            if (!playerToken.isNullOrBlank() && (isWeb || client.name == "ANDROID_MUSIC")) {
                putJsonObject("serviceIntegrityDimensions") {
                    put("poToken", playerToken)
                }
            }
            put("videoId", videoId)
            put("contentCheckOk", true)
            put("racyCheckOk", true)
            if (isWeb) put("videoCheckOk", true)
            if (client.name == "VISIONOS") {
                val nonce = ByteArray(12).also(random::nextBytes)
                put("cpn", Base64.encodeToString(nonce, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP))
            }
            if (isWeb) {
                putJsonObject("playbackContext") {
                    putJsonObject("contentPlaybackContext") {
                        put("html5Preference", "HTML5_PREF_WANTS")
                        signatureTimestamp?.takeIf { client.name == "WEB_REMIX" || client.name == "WEB_CREATOR" }?.let {
                            put("signatureTimestamp", it)
                        }
                    }
                }
            }
        }

        val url = "${client.host}/youtubei/v1/player?key=${auth.apiKey}&prettyPrint=false&alt=json"
        val attachSession = isSignedIn && (isWeb || client.name == "ANDROID_MUSIC")
        val reqBuilder = Request.Builder()
            .url(url)
            .header("User-Agent", ua)
            .header("Content-Type", "application/json")
            .header("X-Goog-Api-Format-Version", "1")
            .header("Origin", client.origin)
            .header("X-Origin", client.origin)
            .header("Referer", "${client.origin}/")
            .header("x-youtube-client-name", client.headerName)
            .header("x-youtube-client-version", client.version)
            .header("Accept-Language", ACCEPT_LANGUAGE)
        auth.visitorData?.takeIf { it.isNotBlank() }?.let {
            reqBuilder.header("X-Goog-Visitor-Id", it)
        }
        if (attachSession) {
            val cookie = sessionCookie
            val sapisid = sessionSapisid
            if (!cookie.isNullOrBlank() && !sapisid.isNullOrBlank()) {
                reqBuilder.header("Cookie", cookie)
                reqBuilder.header("Authorization", "SAPISIDHASH ${sapisidHash(sapisid, client.origin)}")
                reqBuilder.header("X-Goog-AuthUser", "0")
            }
        }

        return try {
            http.newCall(reqBuilder.post(body.toString().toRequestBody(jsonMediaType)).build())
                .execute()
                .use { res ->
                    if (!res.isSuccessful) {
                        Log.d(
                            TAG,
                            "player ${client.name}: HTTP ${res.code} " +
                                "token=${!playerToken.isNullOrBlank()} session=$attachSession",
                        )
                        return null to "YouTube Music (${client.name}) HTTP ${res.code}"
                    }
                    val text = res.body?.string().orEmpty()
                    if (text.isBlank()) return null to null
                    val parsed = json.parseToJsonElement(text).jsonObject
                    val returnedId = parsed.obj("videoDetails")?.str("videoId")
                    if (!returnedId.isNullOrBlank() && returnedId != videoId) {
                        return null to null
                    }
                    val status = parsed.obj("playabilityStatus")?.str("status")
                    if (status != "OK") {
                        val reason = parsed.obj("playabilityStatus")?.str("reason").orEmpty()
                        Log.d(
                            TAG,
                            "player ${client.name}: status=$status token=${!playerToken.isNullOrBlank()} " +
                                "visitor=${!auth.visitorData.isNullOrBlank()} " +
                                "session=$attachSession " +
                                "sts=${(client.name == "WEB_REMIX" || client.name == "WEB_CREATOR") && signatureTimestamp != null} reason=${reason.take(120)}",
                        )
                        val msg = if (reason.contains("not a bot", ignoreCase = true) ||
                            reason.contains("confirm you're not a bot", ignoreCase = true) ||
                            reason.contains("confirm you’re not a bot", ignoreCase = true)
                        ) {
                            "BOT_CHECK: YouTube блокує анонімне відтворення з цієї мережі. Вимкніть VPN/проксі або спробуйте іншу мережу."
                        } else if (status == "LOGIN_REQUIRED") {
                            "YouTube вимагає перевірку для цього треку."
                        } else if (reason.isNotBlank()) {
                            reason
                        } else {
                            "Трек недоступний (${status ?: "ERROR"})"
                        }
                        return null to msg
                    }
                    Log.d(
                        TAG,
                        "player ${client.name}: OK token=${!playerToken.isNullOrBlank()} " +
                            "formats=${parsed.obj("streamingData")?.let { sd -> (sd.arr("adaptiveFormats")?.size ?: 0) + (sd.arr("formats")?.size ?: 0) } ?: 0}",
                    )
                    parsed to null
                }
        } catch (e: IOException) {
            null to "Помилка мережі під час завантаження потоку."
        } catch (_: Exception) {
            null to null
        }
    }

    private fun userAgentForClient(client: PlayerClient): String = when (client.name) {
        "VISIONOS" -> VISIONOS_UA
        "ANDROID_VR" -> "com.google.android.apps.youtube.vr.oculus/${client.version} (Linux; U; Android 12L; en_US; Quest 3 Build/SQ3A.220605.009.A1) gzip"
        "IOS" -> "com.google.ios.youtube/${client.version} (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)"
        "ANDROID" -> "com.google.android.youtube/${client.version} (Linux; U; Android 14) gzip"
        "ANDROID_MUSIC" -> "com.google.android.apps.youtube.music/${client.version} (Linux; U; Android ${Build.VERSION.RELEASE}) gzip"
        "TVHTML5" -> "Mozilla/5.0 (SMART-TV; Linux; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1"
        "IOS_PRODUCER" -> "com.google.ios.youtubeproducer/${client.version} (iPhone16,2; U; CPU iOS 18_6_2 like Mac OS X;)"
        "WEB_REMIX", "WEB_CREATOR", "WEB" -> WEB_UA
        else -> WEB_UA
    }

    private fun pickBestAudio(
        root: JsonObject,
        client: PlayerClient,
        videoId: String,
        cipherSolver: ((String?, String?) -> Pair<String?, String?>?)? = null,
    ): ResolvedStream? {
        val durationSecs = root.obj("videoDetails")?.str("lengthSeconds")?.toLongOrNull() ?: 0L
        val streamingData = root.obj("streamingData") ?: return null
        val ua = userAgentForClient(client)
        val isWeb = client.name == "WEB_REMIX" || client.name == "WEB_CREATOR" || client.name == "WEB"
        var best: ResolvedStream? = null
        var bestCiphered: CipheredAudio? = null
        var audioFormats = 0
        var directFormats = 0

        for (key in listOf("adaptiveFormats", "formats")) {
            val formats = streamingData.arr(key) ?: continue
            for (el in formats) {
                val fmt = el.obj() ?: continue
                val mimeRaw = fmt.str("mimeType").orEmpty()
                val hasAudio = mimeRaw.contains("audio/", ignoreCase = true) ||
                    mimeRaw.contains("mp4a", ignoreCase = true) ||
                    mimeRaw.contains("opus", ignoreCase = true) ||
                    mimeRaw.contains("vorbis", ignoreCase = true)
                if (!hasAudio) continue
                audioFormats++
                val mimeBase = mimeRaw.substringBefore(';').trim().lowercase()
                val bitrate = fmt.long("bitrate") ?: fmt.long("averageBitrate") ?: 0L
                val plainUrl = fmt.str("url")?.takeIf { it.startsWith("https://") }
                if (plainUrl == null) {
                    val cipher = fmt.str("signatureCipher") ?: fmt.str("cipher") ?: continue
                    val params = runCatching { Uri.parse("https://cipher.local/?$cipher") }.getOrNull() ?: continue
                    val cipherUrl = params.getQueryParameter("url") ?: continue
                    val ciphered = CipheredAudio(
                        baseUrl = cipherUrl,
                        sigParam = params.getQueryParameter("sp") ?: "sig",
                        sig = params.getQueryParameter("s"),
                        n = runCatching { Uri.parse(cipherUrl).getQueryParameter("n") }.getOrNull(),
                        mimeType = mimeBase,
                        bitrate = bitrate,
                    )
                    if (bestCiphered == null || isBetterCiphered(ciphered, bestCiphered)) {
                        bestCiphered = ciphered
                    }
                    continue
                }
                directFormats++
                val candidate = ResolvedStream(
                    url = plainUrl,
                    userAgent = if (client.name == "VISIONOS") "" else ua,
                    mimeType = mimeBase,
                    bitrate = bitrate,
                    durationSecs = durationSecs,
                    webOrigin = client.origin.takeIf { isWeb },
                    needsStreamingToken = isWeb || client.name == "ANDROID_MUSIC",
                )
                if (best == null || isBetterStream(candidate, best)) {
                    best = candidate
                }
            }
        }

        var solvedNote = "none"
        if (best == null && bestCiphered != null) {
            val ciphered = bestCiphered
            val solved = cipherSolver?.invoke(ciphered.sig, ciphered.n)
            if (solved != null) {
                val finalUrl = rebuildCipheredUrl(ciphered, solved.first, solved.second)
                best = ResolvedStream(
                    url = finalUrl,
                    userAgent = if (client.name == "VISIONOS") "" else ua,
                    mimeType = ciphered.mimeType,
                    bitrate = ciphered.bitrate,
                    durationSecs = durationSecs,
                    webOrigin = client.origin.takeIf { isWeb },
                    needsStreamingToken = isWeb || client.name == "ANDROID_MUSIC",
                )
                solvedNote = "${ciphered.mimeType}@${ciphered.bitrate}"
            } else {
                solvedNote = "failed"
            }
        }

        Log.d(
            TAG,
            "pick ${client.name}: audio=$audioFormats direct=$directFormats " +
                "ciphered=${audioFormats - directFormats} best=${best?.let { "${it.mimeType}@${it.bitrate}" } ?: "none"} solved=$solvedNote",
        )
        return best
    }

    private fun isBetterCiphered(candidate: CipheredAudio, current: CipheredAudio): Boolean {
        val cRank = containerRank(candidate.mimeType)
        val curRank = containerRank(current.mimeType)
        if (cRank != curRank) return cRank < curRank
        return candidate.bitrate > current.bitrate
    }

    private fun rebuildCipheredUrl(ciphered: CipheredAudio, sig: String?, n: String?): String {
        var url = ciphered.baseUrl
        if (!sig.isNullOrBlank()) {
            url += (if (url.contains('?')) "&" else "?") + ciphered.sigParam + "=" + Uri.encode(sig)
        }
        if (!n.isNullOrBlank()) {
            url = url.replace(Regex("([?&])n=[^&]*"), "$1n=" + Uri.encode(n))
        }
        return url
    }

    private fun containerRank(mime: String): Int = when {
        mime.contains("audio/mp4") -> 0
        mime.contains("audio/mpeg") -> 1
        mime.contains("audio/webm") -> 2
        else -> 3
    }

    private fun isBetterStream(candidate: ResolvedStream, current: ResolvedStream): Boolean {
        val cRank = containerRank(candidate.mimeType)
        val curRank = containerRank(current.mimeType)
        if (cRank != curRank) return cRank < curRank
        return candidate.bitrate > current.bitrate
    }

    // ---- Innertube Response Parsers ----

    private fun parseBrowseShelves(root: JsonObject): List<HomeShelf> {
        val contents = root.obj("contents") ?: return emptyList()
        val sections = contents
            .obj("singleColumnBrowseResultsRenderer")
            ?.arr("tabs")?.firstOrNull()?.obj()
            ?.obj("tabRenderer")?.obj("content")
            ?.obj("sectionListRenderer")?.arr("contents")
            ?: contents
                .obj("twoColumnBrowseResultsRenderer")
                ?.obj("secondaryContents")
                ?.obj("sectionListRenderer")?.arr("contents")
            ?: contents
                .obj("twoColumnBrowseResultsRenderer")
                ?.arr("tabs")?.firstOrNull()?.obj()
                ?.obj("tabRenderer")?.obj("content")
                ?.obj("sectionListRenderer")?.arr("contents")
            ?: return emptyList()

        val shelves = ArrayList<HomeShelf>()
        sections.forEachIndexed { idx, sectionEl ->
            val sec = sectionEl.obj() ?: return@forEachIndexed
            val carousel = sec.obj("musicCarouselShelfRenderer")
            val shelf = sec.obj("musicShelfRenderer")
            val node = carousel ?: shelf ?: return@forEachIndexed

            val title = carousel?.obj("header")?.let(::extractHeaderText)
                ?: shelf?.obj("title")?.let(::extractText)
                ?: shelf?.obj("header")?.let(::extractHeaderText)
                ?: ""
            val subtitle = carousel?.obj("header")
                ?.obj("musicCarouselShelfBasicHeaderRenderer")
                ?.obj("strapline")?.let(::extractText)
                .orEmpty()
            val inferredKind = inferShelfKind(title)
            val rawItems = node.arr("contents") ?: return@forEachIndexed
            val items = ArrayList<HomeItem>()
            val seen = HashSet<String>()

            for (itemEl in rawItems) {
                val obj = itemEl.obj() ?: continue
                val parsed = obj.obj("musicResponsiveListItemRenderer")?.let {
                    parseHomeItemFromRow(it, inferredKind)
                } ?: obj.obj("musicTwoRowItemRenderer")?.let {
                    parseHomeItemFromTile(it, inferredKind)
                }
                if (parsed != null) {
                    val dedupKey = parsed.videoId.ifBlank { parsed.browseId.ifBlank { parsed.title } }
                    if (seen.add(dedupKey)) items.add(parsed)
                }
            }

            if (items.isNotEmpty()) {
                val shelfKind = when {
                    shelf != null && inferredKind == "song" && idx == 0 -> "quick_picks"
                    shelf != null && inferredKind in setOf("song", "other") -> "songs"
                    title.contains("quick", ignoreCase = true) || title.contains("швидк", ignoreCase = true) -> "quick_picks"
                    items.all { it.kind == "video" } -> "video"
                    items.all { it.kind == "artist" } -> "artist"
                    items.all { it.kind == "album" } -> "album"
                    items.all { it.kind == "playlist" } -> "playlist"
                    inferredKind == "other" -> "cards"
                    else -> inferredKind
                }
                shelves.add(
                    HomeShelf(
                        key = "shelf-$idx-$shelfKind",
                        title = title.ifBlank { "Рекомендації" },
                        subtitle = subtitle,
                        kind = shelfKind,
                        items = items,
                    ),
                )
            }
        }
        return shelves
    }

    private fun parseSearchTracks(root: JsonObject, limit: Int): List<Track> {
        val out = ArrayList<Track>()
        val seen = HashSet<String>()

        fun push(track: Track) {
            if (out.size >= limit) return
            if (isValidVideoId(track.videoId) && seen.add(track.videoId)) {
                out.add(track)
            }
        }

        val tabs = root.obj("contents")
            ?.obj("tabbedSearchResultsRenderer")
            ?.arr("tabs") ?: return out

        for (tabEl in tabs) {
            val sections = tabEl.obj()
                ?.obj("tabRenderer")?.obj("content")
                ?.obj("sectionListRenderer")?.arr("contents") ?: continue

            for (secEl in sections) {
                val sec = secEl.obj() ?: continue

                sec.obj("musicCardShelfRenderer")?.let { card ->
                    val title = card.obj("title")?.let(::extractText).orEmpty().trim()
                    val subtitleTexts = extractSubtitleTexts(card.obj("subtitle"))
                    val artist = subtitleTexts.firstOrNull().orEmpty()
                    val album = subtitleTexts.getOrNull(1).orEmpty()
                    val cardKind = inferShelfKind(card.obj("subtitle")?.toString().orEmpty())
                        .let { if (it == "other") "song" else it }
                    val videoType = card.obj("onTap")?.obj("watchEndpoint")?.str("videoType").orEmpty()
                    val topId = card.obj("title")?.arr("runs")?.firstNotNullOfOrNull { watchIdFrom(it.obj()) }
                        ?: watchIdFrom(card.obj("onTap"))
                        ?: watchIdFrom(card)
                    if (topId != null && title.isNotEmpty() && cardKind in setOf("song", "video", "top")) {
                        push(
                            Track(
                                videoId = topId,
                                title = title,
                                artist = artist,
                                album = album,
                                thumbnailUrl = bestThumbnailUrl(card, preferWide = cardKind == "video"),
                                durationSecs = 0.0,
                                kind = if (cardKind == "video") "video" else "song",
                                hasVideo = isRealVideo(cardKind, videoType),
                            ),
                        )
                    }
                    card.arr("contents")?.forEach { itemEl ->
                        itemEl.obj()?.obj("musicResponsiveListItemRenderer")?.let { row ->
                            parseTrackFromRow(row, "song")?.let(::push)
                        }
                    }
                }

                sec.obj("musicShelfRenderer")?.let { shelf ->
                    val kind = inferShelfKind(shelf.obj("title")?.let(::extractText).orEmpty())
                    shelf.arr("contents")?.forEach { itemEl ->
                        val item = itemEl.obj() ?: return@forEach
                        item.obj("musicResponsiveListItemRenderer")?.let { row ->
                            parseTrackFromRow(row, kind)?.let(::push)
                        } ?: item.obj("musicTwoRowItemRenderer")?.let { tile ->
                            parseTrackFromTile(tile, kind)?.let(::push)
                        }
                    }
                }

                sec.obj("musicCarouselShelfRenderer")?.let { carousel ->
                    val kind = inferShelfKind(carousel.obj("header")?.let(::extractHeaderText).orEmpty())
                    carousel.arr("contents")?.forEach { itemEl ->
                        val item = itemEl.obj() ?: return@forEach
                        item.obj("musicResponsiveListItemRenderer")?.let { row ->
                            parseTrackFromRow(row, kind)?.let(::push)
                        } ?: item.obj("musicTwoRowItemRenderer")?.let { tile ->
                            parseTrackFromTile(tile, kind)?.let(::push)
                        }
                    }
                }
            }
        }
        return out
    }

    private fun parseArtistPage(browseId: String, root: JsonObject): ArtistPageModel? {
        val header = root.obj("header")?.let { h ->
            h.obj("musicImmersiveHeaderRenderer")
                ?: h.obj("musicVisualHeaderRenderer")
                ?: h.obj("musicDetailHeaderRenderer")
        }
        val name = header?.obj("title")?.let(::extractText)?.trim().orEmpty()
        val description = header?.obj("description")?.let(::extractText)?.trim().orEmpty()
        val monthly = (header?.obj("monthlyListenerCount") ?: header?.obj("subtitle"))
            ?.let(::extractText)?.trim().orEmpty()
        val subs = header?.obj("subscriptionButton")?.obj("subscribeButtonRenderer")?.let { btn ->
            btn.obj("longSubscriberCountText")
                ?: btn.obj("subscriberCountText")
                ?: btn.obj("shortSubscriberCountText")
        }?.let(::extractText)?.trim().orEmpty()
        val subscribers = when {
            monthly.isNotEmpty() && subs.isNotEmpty() && monthly != subs -> "$monthly · $subs"
            monthly.isNotEmpty() -> monthly
            else -> subs
        }
        val thumbnailUrl = header?.let { bestThumbnailUrl(it, preferWide = true) }.orEmpty()

        val allShelves = parseBrowseShelves(root)
        val seenTracks = HashSet<String>()
        val topTracks = allShelves
            .filter { it.kind == "songs" || it.kind == "song" || it.kind == "quick_picks" }
            .flatMap { it.items }
            .map { it.toTrack() }
            .filter { isValidVideoId(it.videoId) && seenTracks.add(it.videoId) }

        val releaseShelves = allShelves.filter {
            it.kind in setOf("album", "video", "artist", "playlist", "cards")
        }.mapIndexed { i, shelf -> shelf.copy(key = "artist-sec-$i-${shelf.kind}") }

        if (name.isBlank() && topTracks.isEmpty() && releaseShelves.isEmpty()) return null

        return ArtistPageModel(
            id = browseId,
            name = name,
            description = description,
            subscribers = subscribers,
            thumbnailUrl = thumbnailUrl,
            tracks = topTracks,
            sections = releaseShelves,
            catalog = CatalogResponse(
                updatedAt = System.currentTimeMillis(),
                sections = releaseShelves,
            ),
        )
    }

    private fun parsePlaylistTitle(root: JsonObject): String? {
        val header = findFirstNode(
            root,
            listOf("musicResponsiveHeaderRenderer", "musicDetailHeaderRenderer"),
            0,
        )
        return header?.obj("title")?.let(::extractText)?.trim()?.takeIf { it.isNotEmpty() }
    }

    private fun parsePlaylistPage(root: JsonObject): Pair<List<Track>, String?> {
        val shelf = findFirstNode(
            root,
            listOf("musicPlaylistShelfRenderer", "musicPlaylistShelfContinuation", "musicShelfContinuation"),
            0,
        ) ?: findFirstNode(root, listOf("appendContinuationItemsAction"), 0)
            ?: return emptyList<Track>() to null

        val items = shelf.arr("contents") ?: shelf.arr("continuationItems") ?: return emptyList<Track>() to null
        val tracks = ArrayList<Track>()
        var next = shelf.arr("continuations")?.firstOrNull()?.obj()
            ?.obj("nextContinuationData")?.str("continuation")

        for (itemEl in items) {
            val item = itemEl.obj() ?: continue
            item.obj("musicResponsiveListItemRenderer")?.let { row ->
                parseTrackFromRow(row, "song")?.let(tracks::add)
            }
            item.obj("continuationItemRenderer")
                ?.obj("continuationEndpoint")
                ?.obj("continuationCommand")
                ?.str("token")
                ?.takeIf { it.isNotBlank() }
                ?.let { next = it }
        }
        return tracks to next?.takeIf { it.isNotBlank() }
    }

    private fun findFirstNode(el: JsonElement, keys: List<String>, depth: Int): JsonObject? {
        if (depth > 32) return null
        when (el) {
            is JsonObject -> {
                for (k in keys) {
                    el.obj(k)?.let { return it }
                }
                for (child in el.values) {
                    findFirstNode(child, keys, depth + 1)?.let { return it }
                }
            }
            is JsonArray -> {
                for (child in el) {
                    findFirstNode(child, keys, depth + 1)?.let { return it }
                }
            }
            else -> Unit
        }
        return null
    }

    private fun parseTrackFromRow(row: JsonObject, defaultKind: String): Track? {
        if (row.str("musicItemRendererDisplayPolicy") == "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT") {
            return null
        }
        val columns = row.arr("flexColumns") ?: return null
        val title = columns.getOrNull(0)?.obj()
            ?.obj("musicResponsiveListItemFlexColumnRenderer")
            ?.obj("text")?.let(::extractText)?.trim().orEmpty()
        if (title.isEmpty()) return null

        val subTexts = extractSubtitleTexts(
            columns.getOrNull(1)?.obj()
                ?.obj("musicResponsiveListItemFlexColumnRenderer")
                ?.obj("text"),
        )
        val artist = subTexts.firstOrNull().orEmpty()
        val album = subTexts.getOrNull(1).orEmpty()

        val id = overlayWatchId(row)
            ?: columns.getOrNull(0)?.obj()
                ?.obj("musicResponsiveListItemFlexColumnRenderer")
                ?.obj("text")?.arr("runs")?.firstOrNull()?.obj()?.let(::watchIdFrom)
            ?: watchIdFrom(row)
            ?: watchIdFrom(row.obj("doubleTapCommand"))
            ?: row.obj("playlistItemData")?.str("videoId")?.takeIf(::isValidVideoId)
            ?: return null

        val videoType = overlayVideoType(row)
        val kind = if (defaultKind == "other" || defaultKind == "top") {
            if (isRealVideo("video", videoType) && videoType.isNotEmpty()) "video" else "song"
        } else {
            defaultKind
        }
        val durationSecs = row.arr("fixedColumns")?.firstOrNull()?.obj()
            ?.obj("musicResponsiveListItemFixedColumnRenderer")
            ?.obj("text")?.let(::extractText)?.let(::parseDurationSecs) ?: 0.0

        return Track(
            videoId = id,
            title = title,
            artist = artist,
            album = album,
            thumbnailUrl = bestThumbnailUrl(row, preferWide = kind == "video"),
            durationSecs = durationSecs,
            kind = if (kind == "video") "video" else "song",
            hasVideo = isRealVideo(kind, videoType),
        )
    }

    private fun parseTrackFromTile(tile: JsonObject, defaultKind: String): Track? {
        val title = tile.obj("title")?.let(::extractText)?.trim().orEmpty()
        if (title.isEmpty()) return null
        val subTexts = extractSubtitleTexts(tile.obj("subtitle"))
        val artist = subTexts.firstOrNull().orEmpty()
        val id = watchIdFrom(tile.obj("navigationEndpoint"))
            ?: overlayWatchId(tile)
            ?: tile.obj("playlistItemData")?.str("videoId")?.takeIf(::isValidVideoId)
            ?: return null
        val videoType = overlayVideoType(tile)
        val kind = if (defaultKind == "video") "video" else "song"
        return Track(
            videoId = id,
            title = title,
            artist = artist,
            album = "",
            thumbnailUrl = bestThumbnailUrl(tile, preferWide = kind == "video"),
            durationSecs = 0.0,
            kind = kind,
            hasVideo = isRealVideo(kind, videoType),
        )
    }

    private fun parseHomeItemFromRow(row: JsonObject, defaultKind: String): HomeItem? {
        if (row.str("musicItemRendererDisplayPolicy") == "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT") {
            return null
        }
        val columns = row.arr("flexColumns") ?: return null
        val title = columns.getOrNull(0)?.obj()
            ?.obj("musicResponsiveListItemFlexColumnRenderer")
            ?.obj("text")?.let(::extractText)?.trim().orEmpty()
        if (title.isEmpty()) return null

        val subTexts = extractSubtitleTexts(
            columns.getOrNull(1)?.obj()
                ?.obj("musicResponsiveListItemFlexColumnRenderer")
                ?.obj("text"),
        )
        val artist = subTexts.firstOrNull().orEmpty()
        val album = subTexts.getOrNull(1).orEmpty()
        val videoId = overlayWatchId(row)
            ?: columns.getOrNull(0)?.obj()
                ?.obj("musicResponsiveListItemFlexColumnRenderer")
                ?.obj("text")?.arr("runs")?.firstOrNull()?.obj()?.let(::watchIdFrom)
            ?: watchIdFrom(row)
            ?: row.obj("playlistItemData")?.str("videoId")?.takeIf(::isValidVideoId)
            ?: ""
        val browseId = rowBrowseId(row).orEmpty()
        if (videoId.isEmpty() && browseId.isEmpty()) return null

        val videoType = overlayVideoType(row)
        val kind = kindFromBrowseId(browseId)
            ?: if (defaultKind == "other") (if (videoId.isNotEmpty()) "song" else "playlist") else defaultKind
        val durationSecs = row.arr("fixedColumns")?.firstOrNull()?.obj()
            ?.obj("musicResponsiveListItemFixedColumnRenderer")
            ?.obj("text")?.let(::extractText)?.let(::parseDurationSecs) ?: 0.0

        return HomeItem(
            key = videoId.ifBlank { browseId },
            title = title,
            subtitle = subTexts.joinToString(" · "),
            artist = artist,
            album = album,
            videoId = videoId,
            browseId = browseId,
            thumbnailUrl = bestThumbnailUrl(row, preferWide = kind == "video"),
            kind = kind,
            durationSecs = durationSecs,
            hasVideo = isRealVideo(kind, videoType),
        )
    }

    private fun parseHomeItemFromTile(tile: JsonObject, defaultKind: String): HomeItem? {
        val title = tile.obj("title")?.let(::extractText)?.trim().orEmpty()
        if (title.isEmpty()) return null
        val subTexts = extractSubtitleTexts(tile.obj("subtitle"))
        val artist = subTexts.firstOrNull().orEmpty()
        val videoId = watchIdFrom(tile.obj("navigationEndpoint"))
            ?: overlayWatchId(tile)
            ?: tile.obj("playlistItemData")?.str("videoId")?.takeIf(::isValidVideoId)
            ?: ""
        val browseId = rowBrowseId(tile).orEmpty()
        if (videoId.isEmpty() && browseId.isEmpty()) return null

        val videoType = overlayVideoType(tile)
        val kind = kindFromBrowseId(browseId)
            ?: if (defaultKind == "other") {
                if (videoId.isNotEmpty()) "song" else "playlist"
            } else {
                defaultKind
            }

        return HomeItem(
            key = videoId.ifBlank { browseId },
            title = title,
            subtitle = subTexts.joinToString(" · "),
            artist = artist,
            album = "",
            videoId = videoId,
            browseId = browseId,
            thumbnailUrl = bestThumbnailUrl(tile, preferWide = kind == "video"),
            kind = kind,
            durationSecs = 0.0,
            hasVideo = isRealVideo(kind, videoType),
        )
    }

    // ---- Field Extractors ----

    private fun extractHeaderText(header: JsonObject): String {
        val direct = extractText(header)
        if (direct.isNotBlank()) return direct
        return header.obj("musicCarouselShelfBasicHeaderRenderer")
            ?.obj("title")?.let(::extractText).orEmpty()
    }

    private fun extractText(node: JsonObject): String {
        node.str("simpleText")?.let { return it }
        val runs = node.arr("runs") ?: return ""
        return buildString {
            for (r in runs) {
                r.obj()?.str("text")?.let(::append)
            }
        }
    }

    private fun extractSubtitleTexts(subtitle: JsonObject?): List<String> {
        if (subtitle == null) return emptyList()
        val runs = subtitle.arr("runs") ?: return subtitle.str("simpleText")
            ?.takeIf { it.isNotBlank() }?.let { listOf(it) } ?: emptyList()

        return runs.mapNotNull { runEl ->
            val text = runEl.obj()?.str("text")?.trim().orEmpty()
            if (text.isEmpty() || text == "•" || text == "·" || text == "|") return@mapNotNull null
            val lower = text.lowercase()
            if (lower in TYPE_WORDS) return@mapNotNull null
            if (text.contains(':') && parseDurationSecs(text) > 0.0) return@mapNotNull null
            val isStat = text.firstOrNull()?.isDigit() == true && STAT_WORDS.any { lower.contains(it) }
            if (isStat) return@mapNotNull null
            text
        }
    }

    private fun overlayWatchId(node: JsonObject): String? =
        node.obj("overlay")
            ?.obj("musicItemThumbnailOverlayRenderer")
            ?.obj("content")
            ?.obj("musicPlayButtonRenderer")
            ?.obj("playNavigationEndpoint")
            ?.let(::watchIdFrom)

    private fun overlayVideoType(node: JsonObject): String =
        node.obj("overlay")
            ?.obj("musicItemThumbnailOverlayRenderer")
            ?.obj("content")
            ?.obj("musicPlayButtonRenderer")
            ?.obj("playNavigationEndpoint")
            ?.obj("watchEndpoint")
            ?.str("videoType")
            .orEmpty()

    private fun watchIdFrom(node: JsonObject?): String? {
        if (node == null) return null
        val watch = node.obj("watchEndpoint")
            ?: node.obj("playNavigationEndpoint")?.obj("watchEndpoint")
            ?: node.obj("navigationEndpoint")?.obj("watchEndpoint")
            ?: return null
        val id = watch.str("videoId") ?: return null
        return id.takeIf(::isValidVideoId)
    }

    private fun rowBrowseId(node: JsonObject): String? {
        val ep = node.obj("navigationEndpoint")
            ?: node.obj("overlay")
                ?.obj("musicItemThumbnailOverlayRenderer")
                ?.obj("content")
                ?.obj("musicPlayButtonRenderer")
                ?.obj("playNavigationEndpoint")
            ?: return null
        return ep.str("browseId") ?: ep.obj("browseEndpoint")?.str("browseId")
    }

    private fun bestThumbnailUrl(node: JsonObject, preferWide: Boolean = false): String {
        val thumbs = node.obj("thumbnail")?.obj("musicThumbnailRenderer")?.obj("thumbnail")?.arr("thumbnails")
            ?: node.obj("thumbnail")?.obj("croppedSquareThumbnailRenderer")?.obj("thumbnail")?.arr("thumbnails")
            ?: node.obj("thumbnail")?.arr("thumbnails")
            ?: node.obj("foregroundThumbnail")?.obj("musicThumbnailRenderer")?.obj("thumbnail")?.arr("thumbnails")
            ?: return ""

        var bestUrl = ""
        var bestScore = -1L
        for (el in thumbs) {
            val t = el.obj() ?: continue
            val rawUrl = t.str("url").orEmpty().trim()
            if (rawUrl.isEmpty()) continue
            val url = when {
                rawUrl.startsWith("//") -> "https:$rawUrl"
                rawUrl.startsWith("http://") -> rawUrl.replaceFirst("http://", "https://")
                else -> rawUrl
            }
            val w = t.int("width") ?: 0
            val h = t.int("height") ?: 0
            val area = w.toLong() * h.toLong()
            val aspectBonus = when {
                preferWide && w > h -> 1_000_000_000L
                !preferWide && w > 0 && w == h -> 1_000_000_000L
                else -> 0L
            }
            val score = aspectBonus + area
            if (score > bestScore) {
                bestScore = score
                bestUrl = upgradeThumbnailUrl(url)
            }
        }
        return bestUrl
    }

    private fun upgradeThumbnailUrl(url: String): String {
        if (!url.contains("googleusercontent.com") && !url.contains("ggpht.com")) return url
        return url.replace(Regex("=w\\d+-h\\d+[^?]*"), "=w544-h544-l90-rj")
    }

    private fun parseDurationSecs(text: String): Double {
        val parts = text.trim().split(':').mapNotNull { it.trim().toLongOrNull() }
        if (parts.isEmpty() || parts.size > 3) return 0.0
        var total = 0L
        for (p in parts) total = total * 60L + p
        return total.toDouble()
    }

    private fun isRealVideo(kind: String, videoType: String): Boolean = when (kind) {
        "video" -> videoType != "MUSIC_VIDEO_TYPE_ATV" &&
            videoType != "MUSIC_VIDEO_TYPE_PODCAST_EPISODE" &&
            videoType != "MUSIC_VIDEO_TYPE_UGC"
        else -> false
    }

    private fun kindFromBrowseId(browseId: String): String? = when {
        browseId.startsWith("MPRE") -> "album"
        browseId.startsWith("MPLA") || browseId.startsWith("UC") -> "artist"
        browseId.startsWith("VL") || browseId.startsWith("VM") || browseId.startsWith("RD") -> "playlist"
        else -> null
    }

    private fun inferShelfKind(title: String): String {
        val lower = title.trim().lowercase()
        if (lower.isEmpty()) return "other"
        return when {
            SONG_WORDS.any { lower.contains(it) } -> "song"
            VIDEO_WORDS.any { lower.contains(it) } -> "video"
            ALBUM_WORDS.any { lower.contains(it) } -> "album"
            PLAYLIST_WORDS.any { lower.contains(it) } -> "playlist"
            ARTIST_WORDS.any { lower.contains(it) } -> "artist"
            else -> "other"
        }
    }

    private fun extractPlaylistId(raw: String): String? {
        val clean = raw.trim()
        if (clean.isEmpty()) return null
        if (clean.startsWith("http://") || clean.startsWith("https://")) {
            val uri = Uri.parse(clean)
            val listParam = uri.getQueryParameter("list")?.trim()
            if (!listParam.isNullOrBlank()) return listParam.removePrefix("VL")
            val match = PLAYLIST_PARAM_REGEX.matcher(clean)
            if (match.find()) return match.group(1)?.removePrefix("VL")
            return null
        }
        val withoutPrefix = clean.removePrefix("VL")
        return withoutPrefix.takeIf {
            it.length in 6..128 && it.all { ch -> ch.isLetterOrDigit() || ch == '_' || ch == '-' }
        }
    }

    private fun normalizeText(text: String): String =
        text.lowercase().filter { it.isLetterOrDigit() || it.isWhitespace() }
            .split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")

    private fun isValidVideoId(id: String): Boolean =
        id.length == 11 && id.all { it.isLetterOrDigit() || it == '-' || it == '_' }

    // ---- JsonElement extensions ----

    private fun JsonElement.obj(): JsonObject? = this as? JsonObject
    private fun JsonObject.obj(key: String): JsonObject? = this[key] as? JsonObject
    private fun JsonObject.arr(key: String): JsonArray? = this[key] as? JsonArray
    private fun JsonObject.str(key: String): String? = (this[key] as? JsonPrimitive)?.contentOrNull
    private fun JsonObject.int(key: String): Int? = (this[key] as? JsonPrimitive)?.intOrNull
    private fun JsonObject.long(key: String): Long? =
        (this[key] as? JsonPrimitive)?.let { it.longOrNull ?: it.contentOrNull?.toLongOrNull() }

    companion object {
        private const val TAG = "VeyYtm"
        private const val YT_REMIX_VERSION = "1.20260707.12.00"
        private const val YT_API_KEY_DEFAULT = "AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8"
        private const val ACCEPT_LANGUAGE = "uk-UA,uk;q=0.9,en-US;q=0.8,en;q=0.7"
        private const val WEB_UA =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0"
        private const val WEB_SCRAPE_UA =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36"
        private const val VISIONOS_UA =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15"
        private const val SEARCH_PARAMS_ARTISTS = "EgWKAQIgAWoMEA4QChADEAQQCRAF"

        private const val AUTH_TTL_MS = 6L * 60L * 60L * 1000L
        private const val SIGNATURE_TIMESTAMP_RETRY_MS = 60L * 1000L
        private const val STREAM_TTL_MS = 20L * 60L * 1000L
        private const val MAX_STREAM_CACHE = 48
        private const val PREF_YT_COOKIE = "yt_session_cookie"

        private val API_KEY_REGEX = Pattern.compile("\"INNERTUBE_API_KEY\"\\s*:\\s*\"([^\"]+)\"")
        private val VISITOR_REGEX = Pattern.compile("\"visitorData\"\\s*:\\s*\"([^\"]+)\"")
        private val PLAYER_JS_URL_REGEX = Pattern.compile(
            "\"jsUrl\"\\s*:\\s*\"(/s/player/[A-Za-z0-9_-]+/player_(?:es6|ias)\\.vflset/[A-Za-z0-9_-]+/base\\.js)\"",
        )
        private val SIGNATURE_TIMESTAMP_REGEX = Pattern.compile(
            "(?:signatureTimestamp|[\"']sts[\"'])\\s*:\\s*(\\d{1,9})",
        )
        private val PLAYLIST_PARAM_REGEX = Pattern.compile("[?&]list=([A-Za-z0-9_-]+)")

        private val AUDIO_PLAYER_CLIENTS = listOf(
            // PRIMARY: VISIONOS — JS-less, no cipher, no PO tokens. Cookieless default since 2026-08.
            // Works for most videos except "made for kids". ~200ms.
            PlayerClient("VISIONOS", "1.02", "101", "https://music.youtube.com", "https://music.youtube.com"),
            // FALLBACK: ANDROID_VR — for "made for kids" videos VISIONOS refuses.
            // May hit bot-check or truncated streams (403 after ~6MB).
            PlayerClient("ANDROID_VR", "1.65.10", "28", "https://music.youtube.com", "https://music.youtube.com"),
            // Match the official YouTube Music Android client installed on the USB device.
            PlayerClient("ANDROID_MUSIC", "9.50.51", "21", "https://www.youtube.com", "https://www.youtube.com"),
            // Web Remix accepts web BotGuard tokens.
            PlayerClient("WEB_REMIX", YT_REMIX_VERSION, "67", "https://music.youtube.com", "https://music.youtube.com"),
            // InnertubeX authenticated fallback for WEB_REMIX bot checks.
            PlayerClient("WEB_CREATOR", "1.20260708.06.00", "62", "https://studio.youtube.com", "https://studio.youtube.com"),
            // Tokenless TV profile (Samsung Tizen). Media may be forbidden until pre-roll ads end.
            PlayerClient("TVHTML5", "5.20260707", "7", "https://youtubei.googleapis.com", "https://www.youtube.com"),
            // Tokenless last resort: returns muxed progressive itag 18 only.
            PlayerClient("IOS_PRODUCER", "0.10", "92", "https://youtubei.googleapis.com", "https://www.youtube.com"),
            PlayerClient("IOS", "21.26.4", "5", "https://youtubei.googleapis.com", "https://youtubei.googleapis.com"),
            PlayerClient("ANDROID", "21.26.364", "3", "https://www.youtube.com", "https://www.youtube.com"),
            PlayerClient("WEB", "2.20260401.01.00", "1", "https://www.youtube.com", "https://www.youtube.com"),
        )

        private val TYPE_WORDS = setOf(
            "song", "video", "artist", "album", "playlist", "single", "ep", "radio",
            "пісня", "пісні", "відео", "трек", "треки", "альбом", "сингл", "радіо",
            "песня", "песни", "видео", "радио",
        )
        private val STAT_WORDS = listOf("view", "play", "listener", "subscriber", "перегляд", "просмотр")
        private val SONG_WORDS = listOf("songs", "song", "пісні", "пісня", "песни", "песня", "quick picks", "швидкий")
        private val VIDEO_WORDS = listOf("videos", "video", "відео", "видео", "clips", "клипи")
        private val ALBUM_WORDS = listOf("albums", "album", "альбоми", "альбом", "singles", "сингли")
        private val PLAYLIST_WORDS = listOf("playlists", "playlist", "плейлисти", "плейлист", "mixes", "мікси")
        private val ARTIST_WORDS = listOf("artists", "artist", "виконавці", "исполнители")
    }
}
