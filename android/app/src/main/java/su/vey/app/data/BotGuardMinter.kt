package su.vey.app.data

import android.annotation.SuppressLint
import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Base64
import android.util.Log
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.io.File
import java.util.LinkedHashMap
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.regex.Pattern

enum class MintEngineState(val label: String) {
    COLD("Очікування"),
    WARMING("Прогрів токенів…"),
    READY("Fast-Tube · Mint OK"),
    DEGRADED("Прямий потік"),
}

data class MintedTokens(
    val visitorData: String,
    val playerToken: String,
    val streamingToken: String,
)

/**
 * On-device BotGuard PO-token minter mirroring `fast-tube` (`botguard.c`) and `yt-rust` (`sabr.rs`):
 * 1. Fetches YouTube embed/watch attestation context (`bgChallenge` + `EVENT_ID` + `visitorData`)
 * 2. Downloads & caches the BotGuard interpreter JS from Google/gstatic
 * 3. Runs BotGuard inside an offscreen WebView on `https://www.youtube.com/robots.txt`
 * 4. Exchanges the snapshot at `https://www.youtube.com/api/jnn/v1/GenerateIT`
 * 5. Keeps the initialized `poTokenMinter` resident in WebView so per-track streaming tokens
 *    mint in ~15–35ms for zero-delay YouTube Music playback.
 */
class BotGuardMinter(
    private val context: Context,
    private val http: OkHttpClient,
) {
    private val webViewUserAgent by lazy { WebSettings.getDefaultUserAgent(context.applicationContext) }
    val userAgent: String get() = webViewUserAgent
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    private val mainHandler = Handler(Looper.getMainLooper())
    private val mintLock = Any()

    private val _status = MutableStateFlow(MintEngineState.COLD)
    val status: StateFlow<MintEngineState> = _status.asStateFlow()

    @Volatile
    private var webView: WebView? = null

    @Volatile
    private var pageReady = false

    @Volatile
    private var minterVisitor: String? = null

    @Volatile
    private var cachedPlayerToken: String? = null

    @Volatile
    private var minterExpiresAtMs: Long = 0L

    private val pendingCallbacks = java.util.concurrent.ConcurrentHashMap<String, CompletableFuture<String>>()
    private val callbackSeq = java.util.concurrent.atomic.AtomicLong(0L)

    private val streamTokenCache = object : LinkedHashMap<String, Pair<String, Long>>(48, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Pair<String, Long>>?): Boolean =
            size > 48
    }

    private val interpMemCache = object : LinkedHashMap<String, String>(4, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, String>?): Boolean =
            size > 4
    }

    val isReady: Boolean
        get() {
            val now = System.currentTimeMillis()
            return !cachedPlayerToken.isNullOrBlank() && now < minterExpiresAtMs
        }

    fun getCachedPlayerToken(visitorData: String?): String? {
        if (visitorData.isNullOrBlank()) return null
        val now = System.currentTimeMillis()
        if (visitorData == minterVisitor && now < minterExpiresAtMs) {
            return cachedPlayerToken
        }
        return null
    }

    fun mintPlayerTokenBlocking(visitorData: String): String? {
        if (visitorData.isBlank()) return null
        val now = System.currentTimeMillis()
        if (visitorData == minterVisitor && now < minterExpiresAtMs) return cachedPlayerToken
        synchronized(mintLock) {
            val innerNow = System.currentTimeMillis()
            if (visitorData == minterVisitor && innerNow < minterExpiresAtMs) return cachedPlayerToken
            val minted = try {
                fullBootstrapMint("dQw4w9WgXcQ", visitorData)
            } catch (t: Throwable) {
                Log.w(TAG, "player-token bootstrap failed: ${t.message}")
                null
            } ?: return null
            _status.value = MintEngineState.READY
            return minted.playerToken
        }
    }

    fun getCachedStreamingToken(videoId: String): String? {
        val now = System.currentTimeMillis()
        synchronized(streamTokenCache) {
            val hit = streamTokenCache[videoId]
            if (hit != null && now < hit.second) return hit.first
            if (hit != null) streamTokenCache.remove(videoId)
        }
        return null
    }

    /**
     * Ensures visitor player token + video streaming token exist. Uses the warm resident
     * WebView minter (~15-35ms) whenever available; performs full BotGuard bootstrap if cold.
     */
    fun mintTokensBlocking(videoId: String, knownVisitor: String? = null): MintedTokens? {
        val now = System.currentTimeMillis()
        val cachedStream = getCachedStreamingToken(videoId)
        val cachedVisitor = minterVisitor
        val cachedPlayer = cachedPlayerToken
        if (cachedStream != null && cachedPlayer != null && !cachedVisitor.isNullOrBlank() &&
            now < minterExpiresAtMs && (knownVisitor.isNullOrBlank() || knownVisitor == cachedVisitor)
        ) {
            return MintedTokens(cachedVisitor, cachedPlayer, cachedStream)
        }

        synchronized(mintLock) {
            val innerNow = System.currentTimeMillis()
            val innerStream = getCachedStreamingToken(videoId)
            val innerVisitor = minterVisitor
            val innerPlayer = cachedPlayerToken
            if (innerStream != null && innerPlayer != null && !innerVisitor.isNullOrBlank() &&
                innerNow < minterExpiresAtMs && (knownVisitor.isNullOrBlank() || knownVisitor == innerVisitor)
            ) {
                return MintedTokens(innerVisitor, innerPlayer, innerStream)
            }

            if (_status.value == MintEngineState.COLD) {
                _status.value = MintEngineState.WARMING
            }

            // Fast path: reuse warm WebView minter for this visitor (only mint the streaming token)
            if (innerPlayer != null && !innerVisitor.isNullOrBlank() && innerNow < minterExpiresAtMs && pageReady &&
                (knownVisitor.isNullOrBlank() || knownVisitor == innerVisitor)
            ) {
                val fastStream = runCatching { mintSingleInWebView(videoId) }.getOrNull()
                if (!fastStream.isNullOrBlank()) {
                    synchronized(streamTokenCache) {
                        streamTokenCache[videoId] = fastStream to (innerNow + STREAM_TOKEN_TTL_MS)
                    }
                    _status.value = MintEngineState.READY
                    return MintedTokens(innerVisitor, innerPlayer, fastStream)
                }
            }

            // Full bootstrap: embed/watch HTML -> challenge -> WebView BotGuard -> GenerateIT -> mint both
            val minted = try {
                fullBootstrapMint(videoId, knownVisitor)
            } catch (t: Throwable) {
                Log.w(TAG, "fullBootstrapMint($videoId) failed: ${t.message}")
                null
            }
            if (minted != null) {
                _status.value = MintEngineState.READY
            } else if (_status.value != MintEngineState.READY) {
                _status.value = MintEngineState.DEGRADED
            }
            return minted
        }
    }

    fun prewarmBlocking(fallbackVisitor: String? = null) {
        mintTokensBlocking("dQw4w9WgXcQ", fallbackVisitor)
    }

    private fun fullBootstrapMint(videoId: String, knownVisitor: String?): MintedTokens? {
        if (!webViewSupported || webViewBadImpl) return null
        val html = fetchBootstrapHtml(videoId, knownVisitor)
        val ctx = html?.let(::extractAttestationContext)
        // Bind the player PO token to the same visitorData sent by the player request.
        val visitor = knownVisitor?.takeIf { it.isNotBlank() }
            ?: html?.let(::extractVisitorData)?.takeIf { it.isNotBlank() }.orEmpty()
        if (visitor.isBlank()) {
            Log.w(TAG, "fullBootstrapMint($videoId): missing visitorData")
            return null
        }

        val (challengeData, eventId) = if (ctx != null) {
            val (challengeJson, evId) = ctx
            val rootChallenge = json.parseToJsonElement(challengeJson).jsonObject
            val bgChallenge = rootChallenge["bgChallenge"]?.jsonObject ?: return null
            val rawInterpUrl = bgChallenge["interpreterUrl"]?.jsonObject
                ?.get("privateDoNotAccessOrElseTrustedResourceUrlWrappedValue")
                ?.jsonPrimitive?.contentOrNull ?: return null
            val interpUrl = validateInterpreterUrl(rawInterpUrl) ?: return null
            val interpJs = fetchInterpreterJs(interpUrl) ?: return null
            val interpHash = bgChallenge["interpreterHash"] ?: return null
            val program = bgChallenge["program"] ?: return null
            val globalName = bgChallenge["globalName"] ?: return null
            buildJsonObject {
                putJsonObject("interpreterJavascript") {
                    put("privateDoNotAccessOrElseSafeScriptWrappedValue", interpJs)
                    put("privateDoNotAccessOrElseTrustedResourceUrlWrappedValue", interpUrl)
                }
                put("interpreterHash", interpHash)
                put("program", program)
                put("globalName", globalName)
            }.toString() to evId
        } else {
            val created = callCreateChallenge() ?: return null
            created to ""
        }

        return fullBootstrapWithChallenge(videoId, visitor, challengeData, eventId)
    }

    private fun fullBootstrapWithChallenge(
        videoId: String,
        visitor: String,
        challengeData: String,
        eventId: String,
    ): MintedTokens? {
        val savedCookies = clearYouTubeCookiesForBotGuard()
        try {
            if (!ensureWebViewReady()) return null

            // Metrolist: evaluate interpreter in global scope (indirect eval), not Function body.
            val interp = run {
                val obj = json.parseToJsonElement(challengeData).jsonObject
                obj["interpreterJavascript"]?.jsonObject
                    ?.get("privateDoNotAccessOrElseSafeScriptWrappedValue")
                    ?.jsonPrimitive?.contentOrNull.orEmpty()
            }
            if (interp.isBlank()) return null
            val snapshotJs = """
                (function() {
                  try {
                    globalThis.yt = { config_: { EVENT_ID: ${JSONObject.quote(eventId)} } };
                    window.yt = globalThis.yt;
                    function loadBotGuard(cd) {
                      var bgVm = window[cd.globalName];
                      var fns = null;
                      if (!bgVm || !bgVm.a) throw new Error('BotGuard VM missing');
                      var p = bgVm.a(cd.program, function(a, s, pa, ch) {
                        fns = { asyncSnapshotFunction: a, shutdownFunction: s, passEventFunction: pa, checkCameraFunction: ch };
                      }, true, undefined, function(){}, [[],[]], undefined, false, [function(){},function(){},function(){},function(){},function(){}]);
                      return Promise.resolve(p).then(function() {
                        return new Promise(function(resolve, reject) {
                          var n = 0;
                          var t = setInterval(function() {
                            if (fns && fns.asyncSnapshotFunction) { clearInterval(t); resolve(fns); }
                            else if (++n >= 6000) { clearInterval(t); reject(new Error('BotGuard timeout')); }
                          }, 2);
                        });
                      });
                    }
                    var cd = $challengeData;
                    var interp = cd.interpreterJavascript.privateDoNotAccessOrElseSafeScriptWrappedValue;
                    (0, eval)(interp);
                    var sig = [];
                    globalThis.__veySignal = sig;
                    loadBotGuard(cd).then(function(fns) {
                      return new Promise(function(resolve, reject) {
                        try {
                          fns.asyncSnapshotFunction(function(resp) { resolve(resp); }, [undefined, undefined, sig, undefined]);
                        } catch (e) { reject(e); }
                      });
                    }).then(function(resp) {
                      VeyBgBridge.onResult(JSON.stringify({ ok: true, snapshot: resp }));
                    }).catch(function(e) {
                      VeyBgBridge.onResult(JSON.stringify({ ok: false, error: String(e) }));
                    });
                  } catch (e) {
                    VeyBgBridge.onResult(JSON.stringify({ ok: false, error: String(e) }));
                  }
                })();
            """.trimIndent()

        val snapJson = evalWebViewAsync(snapshotJs, 18_000L) ?: return null
        val snapObj = json.parseToJsonElement(snapJson).jsonObject
        if (snapObj["ok"]?.jsonPrimitive?.contentOrNull != "true") {
            Log.w(TAG, "snapshot failed: ${snapObj["error"]?.jsonPrimitive?.contentOrNull}")
            return null
        }
        val snapshot = snapObj["snapshot"]?.jsonPrimitive?.contentOrNull ?: return null

        // 2. Exchange snapshot at GenerateIT
        val (integrityTokenB64, lifetimeSecs) = callGenerateIT(snapshot) ?: return null
        val tokenBytes = decodeBase64Tolerant(integrityTokenB64)
        if (tokenBytes.isEmpty()) return null
        val tokenJsArray = tokenBytes.joinToString(",", prefix = "new Uint8Array([", postfix = "])") {
            (it.toInt() and 0xFF).toString()
        }

        // 3. Create minter & mint playerToken (visitor-bound) + streamingToken (videoId-bound)
        val visitorBytes = visitor.toByteArray(Charsets.UTF_8).joinToString(",", prefix = "new Uint8Array([", postfix = "])") {
            (it.toInt() and 0xFF).toString()
        }
        val videoBytes = videoId.toByteArray(Charsets.UTF_8).joinToString(",", prefix = "new Uint8Array([", postfix = "])") {
            (it.toInt() and 0xFF).toString()
        }

        val mintJs = """
            (function() {
              try {
                var sig = globalThis.__veySignal || [];
                function waitFactory(attempt) {
                  if (typeof sig[0] === 'function') return Promise.resolve(sig[0]);
                  if (attempt > 300) return Promise.reject(new Error('minter factory timeout'));
                  return new Promise(function(r) { setTimeout(function() { r(waitFactory(attempt + 1)); }, 10); });
                }
                waitFactory(0).then(function(getMinter) {
                  return getMinter($tokenJsArray);
                }).then(function(minter) {
                  globalThis.__veyMinter = minter;
                  return Promise.all([minter($visitorBytes), minter($videoBytes)]);
                }).then(function(pair) {
                  function toCsv(u8) { return Array.from(u8).join(','); }
                  VeyBgBridge.onResult(JSON.stringify({ ok: true, p: toCsv(pair[0]), s: toCsv(pair[1]) }));
                }).catch(function(e) {
                  VeyBgBridge.onResult(JSON.stringify({ ok: false, error: String(e) }));
                });
              } catch (e) {
                VeyBgBridge.onResult(JSON.stringify({ ok: false, error: String(e) }));
              }
            })();
        """.trimIndent()

        val mintJson = evalWebViewAsync(mintJs, 12_000L) ?: return null
        val mintObj = json.parseToJsonElement(mintJson).jsonObject
        if (mintObj["ok"]?.jsonPrimitive?.contentOrNull != "true") {
            Log.w(TAG, "mint failed: ${mintObj["error"]?.jsonPrimitive?.contentOrNull}")
            return null
        }
        val pB64 = csvToBase64Url(mintObj["p"]?.jsonPrimitive?.contentOrNull) ?: return null
        val sB64 = csvToBase64Url(mintObj["s"]?.jsonPrimitive?.contentOrNull) ?: return null

        val now = System.currentTimeMillis()
        val ttlMs = lifetimeSecs.coerceIn(60L, 600L) * 1000L
        minterVisitor = visitor
        cachedPlayerToken = pB64
        minterExpiresAtMs = now + ttlMs
        synchronized(streamTokenCache) {
            streamTokenCache[videoId] = sB64 to (now + STREAM_TOKEN_TTL_MS)
        }
        return MintedTokens(visitor, pB64, sB64)
        } finally {
            // Metrolist fix (8e126fe): restore YouTube/Google cookies after BotGuard finishes
            restoreYouTubeCookies(savedCookies)
        }
    }

    private fun clearYouTubeCookiesForBotGuard(): Map<String, String> {
        val saved = mutableMapOf<String, String>()
        val done = CompletableFuture<Boolean>()
        val action = {
            try {
                val cm = CookieManager.getInstance()
                for (domain in YOUTUBE_COOKIE_DOMAINS) {
                    val cookies = cm.getCookie(domain)
                    if (!cookies.isNullOrEmpty()) {
                        saved[domain] = cookies
                        for (pair in cookies.split(';')) {
                            val name = pair.substringBefore('=').trim()
                            if (name.isNotEmpty()) cm.setCookie(domain, "$name=; Max-Age=0; Path=/")
                        }
                    }
                }
                cm.flush()
            } catch (_: Throwable) {
            } finally {
                done.complete(true)
            }
        }
        if (Looper.myLooper() == Looper.getMainLooper()) action() else {
            mainHandler.post { action() }
            runCatching { done.get(3, TimeUnit.SECONDS) }
        }
        return saved
    }

    private fun restoreYouTubeCookies(saved: Map<String, String>) {
        if (saved.isEmpty()) return
        val done = CompletableFuture<Boolean>()
        val action = {
            try {
                val cm = CookieManager.getInstance()
                for ((domain, cookies) in saved) {
                    for (pair in cookies.split(';')) {
                        val trimmed = pair.trim()
                        if (trimmed.contains('=')) cm.setCookie(domain, "$trimmed; Path=/")
                    }
                }
                cm.flush()
            } catch (_: Throwable) {
            } finally {
                done.complete(true)
            }
        }
        if (Looper.myLooper() == Looper.getMainLooper()) action() else {
            mainHandler.post { action() }
            runCatching { done.get(3, TimeUnit.SECONDS) }
        }
    }

    /**
     * Metrolist / BgUtils fallback: fetches a fresh BotGuard challenge directly from
     * `https://www.youtube.com/api/jnn/v1/Create` and descrambles `d[1]` (`(b + 97) & 0xFF`).
     */
    private fun callCreateChallenge(): String? {
        return try {
            val req = Request.Builder()
                .url("https://www.youtube.com/api/jnn/v1/Create")
                .header("Content-Type", "application/json+protobuf")
                .header("Accept", "application/json")
                .header("User-Agent", webViewUserAgent)
                .header("x-goog-api-key", GENERATE_IT_KEY)
                .header("x-user-agent", "grpc-web-javascript/0.1")
                .post("[\"O43z0dpjhgX20SCx4KAo\"]".toRequestBody("application/json+protobuf".toMediaType()))
                .build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return null
                val text = res.body?.string().orEmpty()
                if (text.isBlank()) return null
                val arr = json.parseToJsonElement(text).jsonArray
                val scrambled = arr.getOrNull(1)?.jsonPrimitive?.contentOrNull ?: return null
                val rawBytes = decodeBase64Tolerant(scrambled)
                if (rawBytes.isEmpty()) return null
                val descrambled = ByteArray(rawBytes.size) { i -> ((rawBytes[i].toInt() and 0xFF) + 97).toByte() }
                    .toString(Charsets.UTF_8)
                val challengeArr = json.parseToJsonElement(descrambled).jsonArray
                val interpArr = challengeArr.getOrNull(1)?.jsonArray ?: return null
                val interpJs = interpArr.firstOrNull { el ->
                    (el as? kotlinx.serialization.json.JsonPrimitive)?.isString == true
                }?.jsonPrimitive?.contentOrNull ?: return null
                val interpHash = challengeArr.getOrNull(3) ?: return null
                val program = challengeArr.getOrNull(4) ?: return null
                val globalName = challengeArr.getOrNull(5) ?: return null
                buildJsonObject {
                    putJsonObject("interpreterJavascript") {
                        put("privateDoNotAccessOrElseSafeScriptWrappedValue", interpJs)
                    }
                    put("interpreterHash", interpHash)
                    put("program", program)
                    put("globalName", globalName)
                }.toString()
            }
        } catch (t: Throwable) {
            Log.w(TAG, "callCreateChallenge failed: ${t.message}")
            null
        }
    }

    private fun mintSingleInWebView(identifier: String): String? {
        val bytes = identifier.toByteArray(Charsets.UTF_8).joinToString(",", prefix = "new Uint8Array([", postfix = "])") {
            (it.toInt() and 0xFF).toString()
        }
        val js = """
            (function() {
              try {
                if (typeof globalThis.__veyMinter !== 'function') {
                  VeyBgBridge.onResult(JSON.stringify({ ok: false }));
                  return;
                }
                globalThis.__veyMinter($bytes).then(function(u8) {
                  VeyBgBridge.onResult(JSON.stringify({ ok: true, t: Array.from(u8).join(',') }));
                }).catch(function(e) {
                  VeyBgBridge.onResult(JSON.stringify({ ok: false, error: String(e) }));
                });
              } catch (e) {
                VeyBgBridge.onResult(JSON.stringify({ ok: false }));
              }
            })();
        """.trimIndent()
        val raw = evalWebViewAsync(js, 4_000L) ?: return null
        val obj = json.parseToJsonElement(raw).jsonObject
        if (obj["ok"]?.jsonPrimitive?.contentOrNull != "true") return null
        return csvToBase64Url(obj["t"]?.jsonPrimitive?.contentOrNull)
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun ensureWebViewReady(): Boolean {
        if (pageReady && webView != null) return true
        val readyFuture = CompletableFuture<Boolean>()
        mainHandler.post {
            try {
                val wv = webView ?: WebView(context.applicationContext).also { view ->
                    view.settings.apply {
                        javaScriptEnabled = true
                        domStorageEnabled = true
                        cacheMode = WebSettings.LOAD_DEFAULT
                    }
                    view.addJavascriptInterface(
                        object {
                            @JavascriptInterface
                            fun onResult(payload: String) {
                                // Legacy fallback if called without key
                                pendingCallbacks.values.firstOrNull()?.complete(payload)
                            }

                            @JavascriptInterface
                            fun onKeyedResult(key: String, payload: String) {
                                pendingCallbacks.remove(key)?.complete(payload)
                            }
                        },
                        "VeyBgBridge",
                    )
                    webView = view
                }
                wv.webViewClient = object : WebViewClient() {
                    override fun onPageFinished(view: WebView?, url: String?) {
                        if (url?.startsWith("https://www.youtube.com") == true) {
                            pageReady = true
                            readyFuture.complete(true)
                        }
                    }

                    override fun onRenderProcessGone(
                        view: WebView?,
                        detail: android.webkit.RenderProcessGoneDetail?,
                    ): Boolean {
                        Log.w(TAG, "BotGuard WebView render process gone")
                        pageReady = false
                        webView = null
                        pendingCallbacks.values.forEach { it.cancel(true) }
                        pendingCallbacks.clear()
                        runCatching { view?.destroy() }
                        return true
                    }

                    override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean = false
                }
                val current = wv.url.orEmpty()
                if (current.startsWith("https://www.youtube.com") && pageReady) {
                    readyFuture.complete(true)
                } else {
                    // Metrolist pattern: instant youtube.com origin without network wait for robots.txt.
                    wv.loadDataWithBaseURL("https://www.youtube.com", "<!DOCTYPE html><html><head></head><body></body></html>", "text/html", "utf-8", null)
                }
            } catch (t: Throwable) {
                Log.w(TAG, "WebView init failed: ${t.message}")
                readyFuture.complete(false)
            }
        }
        return runCatching { readyFuture.get(10, TimeUnit.SECONDS) }.getOrDefault(false)
    }

    private fun evalWebViewAsync(script: String, timeoutMs: Long): String? {
        val wv = webView ?: return null
        val key = "r${callbackSeq.incrementAndGet()}"
        val future = CompletableFuture<String>()
        pendingCallbacks[key] = future
        val wrapped = """
            (function(){
              var __k = "$key";
              var __bridge = window.VeyBgBridge;
              var VeyBgBridge = {
                onResult: function(p) { __bridge.onKeyedResult(__k, p); }
              };
              $script
            })();
        """.trimIndent()
        mainHandler.post {
            try {
                wv.evaluateJavascript(wrapped, null)
            } catch (t: Throwable) {
                pendingCallbacks.remove(key)
                future.completeExceptionally(t)
            }
        }
        return try {
            future.get(timeoutMs, TimeUnit.MILLISECONDS)
        } catch (_: Exception) {
            null
        } finally {
            pendingCallbacks.remove(key)
        }
    }

    private val webViewSupported by lazy { runCatching { CookieManager.getInstance() }.isSuccess }
    private var webViewBadImpl = false

    @Volatile
    private var sessionCookie: String? = null

    fun setSessionCookie(cookie: String?) {
        sessionCookie = cookie?.takeIf { it.isNotBlank() }
    }

    private fun fetchBootstrapHtml(videoId: String, visitorData: String?): String? {
        return try {
            val cookieHeader = listOfNotNull(
                sessionCookie?.takeIf { it.isNotBlank() },
                "SOCS=CAI",
            ).joinToString("; ")
            val reqBuilder = Request.Builder()
                .url("https://www.youtube.com/watch?v=${Uri.encode(videoId)}&app=desktop&hl=en")
                .header("User-Agent", webViewUserAgent)
                .header("Accept", "text/html")
                .header("Cookie", cookieHeader)
            visitorData?.takeIf { it.isNotBlank() }?.let {
                reqBuilder.header("X-Goog-Visitor-Id", it)
            }
            http.newCall(reqBuilder.get().build()).execute().use { res ->
                if (!res.isSuccessful) return null
                val html = res.body?.string().orEmpty()
                html.takeIf { it.contains("ytAtN") || it.contains("ytAtR") }
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun fetchInterpreterJs(url: String): String? {
        synchronized(interpMemCache) {
            interpMemCache[url]?.let { return it }
        }
        val cacheFile = File(context.cacheDir, "vey_bg_${url.hashCode().toUInt()}.js")
        if (cacheFile.isFile && cacheFile.length() > 1024L) {
            val cached = runCatching { cacheFile.readText(Charsets.UTF_8) }.getOrNull()
            if (!cached.isNullOrBlank()) {
                synchronized(interpMemCache) { interpMemCache[url] = cached }
                return cached
            }
        }
        return try {
            val req = Request.Builder().url(url).header("User-Agent", webViewUserAgent).get().build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return null
                val body = res.body?.string().orEmpty()
                if (body.length < 512) return null
                runCatching { cacheFile.writeText(body, Charsets.UTF_8) }
                synchronized(interpMemCache) { interpMemCache[url] = body }
                body
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun callGenerateIT(snapshot: String): Pair<String, Long>? {
        val bodyJson = JsonArray(
            listOf(
                kotlinx.serialization.json.JsonPrimitive("O43z0dpjhgX20SCx4KAo"),
                kotlinx.serialization.json.JsonPrimitive(snapshot),
            ),
        ).toString()
        return try {
            val req = Request.Builder()
                .url("https://www.youtube.com/api/jnn/v1/GenerateIT")
                .header("Content-Type", "application/json+protobuf")
                .header("Accept", "application/json")
                .header("User-Agent", webViewUserAgent)
                .header("x-goog-api-key", GENERATE_IT_KEY)
                .header("x-user-agent", "grpc-web-javascript/0.1")
                .post(bodyJson.toRequestBody("application/json+protobuf".toMediaType()))
                .build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return null
                val text = res.body?.string().orEmpty()
                val arr = json.parseToJsonElement(text).jsonArray
                val tok = arr.firstNotNullOfOrNull { el ->
                    (el as? kotlinx.serialization.json.JsonPrimitive)
                        ?.takeIf { it.isString }
                        ?.contentOrNull
                        ?.takeIf { it.length > 20 }
                } ?: return null
                val life = arr.firstNotNullOfOrNull { el ->
                    (el as? kotlinx.serialization.json.JsonPrimitive)
                        ?.takeIf { !it.isString }
                        ?.longOrNull
                } ?: 3600L
                tok to life
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun extractAttestationContext(html: String): Pair<String, String>? {
        val eventId = matchFirst(EVENT_ID_REGEX, html) ?: return null
        // Modern YouTube embeds deliver: window.ytAtN({'R': '\x7b\x22...\x22bgChallenge\x22:...\x7d'})
        // after an earlier `window.ytAtN = res` declaration in <head>. Loop every occurrence.
        var searchFrom = 0
        while (true) {
            val pos = findWindowMember(html, "ytAtN", searchFrom) ?: break
            var idx = pos
            while (idx < html.length && html[idx].isWhitespace()) idx++
            if (idx < html.length && html[idx] == '(') {
                idx++
                while (idx < html.length && html[idx].isWhitespace()) idx++
                if (idx < html.length && html[idx] == '{') {
                    val endIdx = findBalancedJsObjectEnd(html, idx)
                    if (endIdx != null) {
                        val wrapper = html.substring(idx, endIdx)
                        val rValue = extractRValue(wrapper)
                        if (rValue != null && rValue.contains("bgChallenge")) {
                            val validated = extractValidatedBgChallengeJson(rValue)
                            if (validated != null) return validated to eventId
                        }
                        searchFrom = endIdx
                        continue
                    }
                }
            }
            searchFrom = pos + 1
        }
        // Fallback: window.ytAtR = '...'
        var rFrom = 0
        while (true) {
            val pos = findWindowMember(html, "ytAtR", rFrom) ?: break
            var idx = pos
            while (idx < html.length && html[idx].isWhitespace()) idx++
            if (idx < html.length && html[idx] == '=') {
                idx++
                while (idx < html.length && html[idx].isWhitespace()) idx++
                if (idx < html.length && (html[idx] == '\'' || html[idx] == '"')) {
                    val decoded = decodeJsString(html, idx)
                    if (decoded != null && decoded.contains("bgChallenge")) {
                        val validated = extractValidatedBgChallengeJson(decoded)
                        if (validated != null) return validated to eventId
                    }
                }
            }
            rFrom = pos + 1
        }
        return null
    }

    private fun extractValidatedBgChallengeJson(rawJson: String): String? {
        return try {
            val root = json.parseToJsonElement(rawJson).jsonObject
            val bg = root["bgChallenge"] as? JsonObject ?: return null
            buildJsonObject { put("bgChallenge", bg) }.toString()
        } catch (_: Exception) {
            null
        }
    }

    private fun findWindowMember(html: String, member: String, start: Int): Int? {
        var idx = start
        while (true) {
            val w = html.indexOf("window", idx)
            if (w < 0) return null
            var cur = w + 6
            while (cur < html.length && html[cur].isWhitespace()) cur++
            if (cur < html.length && html[cur] == '.') {
                cur++
                while (cur < html.length && html[cur].isWhitespace()) cur++
                if (html.startsWith(member, cur)) {
                    val after = cur + member.length
                    val okBoundary = after >= html.length ||
                        (!html[after].isLetterOrDigit() && html[after] != '_')
                    if (okBoundary) return after
                }
            }
            idx = w + 6
        }
    }

    private fun findBalancedJsObjectEnd(text: String, start: Int): Int? {
        if (start < 0 || start >= text.length || text[start] != '{') return null
        var depth = 0
        var quote = '\u0000'
        var escape = false
        for (i in start until text.length) {
            val c = text[i]
            if (quote != '\u0000') {
                if (escape) escape = false
                else if (c == '\\') escape = true
                else if (c == quote) quote = '\u0000'
                continue
            }
            when (c) {
                '"', '\'' -> quote = c
                '{' -> depth++
                '}' -> {
                    depth--
                    if (depth == 0) return i + 1
                }
            }
        }
        return null
    }

    private fun extractRValue(wrapper: String): String? {
        var idx = 0
        while (idx < wrapper.length) {
            val qDouble = wrapper.indexOf("\"R\"", idx)
            val qSingle = wrapper.indexOf("'R'", idx)
            val bare = wrapper.indexOf('R', idx)
            val cand = listOf(qDouble, qSingle, bare).filter { it >= 0 }.minOrNull() ?: return null
            val isQuoted = cand == qDouble || cand == qSingle
            if (!isQuoted && cand > 0 && (wrapper[cand - 1].isLetterOrDigit() || wrapper[cand - 1] == '_')) {
                idx = cand + 1
                continue
            }
            var cur = cand + if (isQuoted) 3 else 1
            while (cur < wrapper.length && wrapper[cur].isWhitespace()) cur++
            if (cur < wrapper.length && wrapper[cur] == ':') {
                cur++
                while (cur < wrapper.length && wrapper[cur].isWhitespace()) cur++
                if (cur < wrapper.length && (wrapper[cur] == '\'' || wrapper[cur] == '"')) {
                    return decodeJsString(wrapper, cur)
                }
                if (cur < wrapper.length && wrapper[cur] == '{') {
                    val end = findBalancedJsObjectEnd(wrapper, cur) ?: return null
                    return wrapper.substring(cur, end)
                }
            }
            idx = cand + 1
        }
        return null
    }

    private fun decodeJsString(src: String, start: Int): String? {
        if (start < 0 || start >= src.length) return null
        val quote = src[start]
        if (quote != '\'' && quote != '"') return null
        val out = StringBuilder(minOf(2048, src.length - start))
        var i = start + 1
        while (i < src.length) {
            val c = src[i++]
            if (c == quote) return out.toString()
            if (c != '\\') {
                out.append(c)
                continue
            }
            if (i >= src.length) return null
            when (val e = src[i++]) {
                '\'', '"', '\\', '/' -> out.append(e)
                'b' -> out.append('\b')
                'f' -> out.append('\u000C')
                'n' -> out.append('\n')
                'r' -> out.append('\r')
                't' -> out.append('\t')
                'x' -> {
                    if (i + 2 > src.length) return null
                    val code = src.substring(i, i + 2).toIntOrNull(16) ?: return null
                    out.append(code.toChar())
                    i += 2
                }
                'u' -> {
                    if (i + 4 > src.length) return null
                    val code = src.substring(i, i + 4).toIntOrNull(16) ?: return null
                    out.append(code.toChar())
                    i += 4
                }
                else -> out.append(e)
            }
        }
        return null
    }

    private fun extractVisitorData(html: String): String =
        matchFirst(VISITOR_DATA_REGEX, html)
            ?: matchFirst(VISITOR_DATA_LOWER_REGEX, html)
            ?: ""

    private fun validateInterpreterUrl(raw: String): String? {
        val url = if (raw.startsWith("//")) "https:$raw" else raw
        if (!url.startsWith("https://")) return null
        val okHost = url.startsWith("https://www.google.com/js/th/") ||
            url.startsWith("https://www.gstatic.com/") ||
            url.startsWith("https://www.youtube.com/botguard.js")
        return if (okHost && url.length <= 2048) url else null
    }

    private fun decodeBase64Tolerant(raw: String): ByteArray {
        val clean = buildString {
            for (c in raw) {
                when {
                    c in 'A'..'Z' || c in 'a'..'z' || c in '0'..'9' -> append(c)
                    c == '-' -> append('+')
                    c == '_' -> append('/')
                    c == '.' -> append('=')
                }
            }
            while (length % 4 != 0) append('=')
        }
        return runCatching { Base64.decode(clean, Base64.DEFAULT) }.getOrDefault(ByteArray(0))
    }

    private fun csvToBase64Url(csv: String?): String? {
        if (csv.isNullOrBlank()) return null
        val parts = csv.split(',').mapNotNull { it.trim().toIntOrNull()?.toByte() }
        if (parts.isEmpty()) return null
        return Base64.encodeToString(parts.toByteArray(), Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
    }

    private fun matchFirst(pattern: Pattern, input: String): String? {
        val m = pattern.matcher(input)
        return if (m.find()) m.group(1) else null
    }

    companion object {
        private const val TAG = "BotGuardMinter"
        private const val STREAM_TOKEN_TTL_MS = 15L * 60L * 1000L
        private const val GENERATE_IT_KEY = "AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw"
        private val EVENT_ID_REGEX = Pattern.compile("\"EVENT_ID\"\\s*:\\s*\"([^\"]+)\"")
        private val VISITOR_DATA_REGEX = Pattern.compile("\"VISITOR_DATA\"\\s*:\\s*\"([^\"]+)\"")
        private val VISITOR_DATA_LOWER_REGEX = Pattern.compile("\"visitorData\"\\s*:\\s*\"([^\"]+)\"")
        private val YOUTUBE_COOKIE_DOMAINS = listOf(
            ".youtube.com", "youtube.com",
            ".google.com", "google.com",
            ".youtube-nocookie.com", "youtube-nocookie.com",
        )
    }
}
