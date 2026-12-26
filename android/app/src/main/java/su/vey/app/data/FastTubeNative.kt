package su.vey.app.data

import android.content.Context
import android.util.Log
import okhttp3.Headers
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.File
import java.io.IOException
import java.net.SocketTimeoutException
import java.util.concurrent.TimeUnit

internal class FastTubeHttpTransport(private val http: OkHttpClient) {
    companion object {
        private const val TAG = "FastTubeHttpTransport"
    }

    @Suppress("unused") // Invoked by JNI (fasttube_jni.c)
    fun execute(
        method: String?,
        url: String?,
        headerNames: Array<String?>?,
        headerValues: Array<String?>?,
        body: ByteArray?,
        timeoutMs: Int,
        outMeta: IntArray,
        outStr: Array<String?>,
    ): ByteArray? {
        if (url.isNullOrBlank()) {
            outMeta[0] = 0
            outMeta[1] = -1 // FW_ERR_INVALID
            outStr[1] = "missing URL"
            return null
        }

        Log.d(TAG, "HTTP transport: $method $url (timeout=${timeoutMs}ms)")

        val callClient = http.newBuilder()
            .callTimeout(timeoutMs.coerceAtLeast(1_000).toLong(), TimeUnit.MILLISECONDS)
            .readTimeout(timeoutMs.coerceAtLeast(1_000).toLong(), TimeUnit.MILLISECONDS)
            .build()

        val hdrBuilder = Headers.Builder()
        if (headerNames != null && headerValues != null) {
            val count = minOf(headerNames.size, headerValues.size)
            for (i in 0 until count) {
                val k = headerNames[i]?.trim().orEmpty()
                val v = headerValues[i].orEmpty()
                if (k.isNotEmpty()) hdrBuilder.addUnsafeNonAscii(k, v)
            }
        }

        val upper = method?.uppercase()?.trim().orEmpty().ifEmpty { "GET" }
        val reqBuilder = Request.Builder().url(url).headers(hdrBuilder.build())
        when (upper) {
            "GET" -> reqBuilder.get()
            "HEAD" -> reqBuilder.head()
            else -> {
                val reqBody = (body ?: ByteArray(0)).toRequestBody(null)
                reqBuilder.method(upper, reqBody)
            }
        }

        return try {
            callClient.newCall(reqBuilder.build()).execute().use { res ->
                outMeta[0] = res.code
                outMeta[1] = 0 // FW_OK
                outStr[0] = res.header("Content-Type")
                outStr[1] = null
                Log.d(TAG, "HTTP response: code=${res.code}, ct=${res.header("Content-Type")}")
                res.body?.bytes() ?: ByteArray(0)
            }
        } catch (e: SocketTimeoutException) {
            outMeta[0] = 0
            outMeta[1] = -6 // FW_ERR_TIMEOUT
            outStr[1] = e.message ?: "timeout"
            Log.e(TAG, "HTTP timeout: ${e.message}", e)
            null
        } catch (e: IOException) {
            outMeta[0] = 0
            outMeta[1] = -4 // FW_ERR_NET
            outStr[1] = e.message ?: "network error"
            Log.e(TAG, "HTTP IOException: ${e.message}", e)
            null
        } catch (e: Exception) {
            outMeta[0] = 0
            outMeta[1] = -4
            outStr[1] = e.message ?: "http error"
            Log.e(TAG, "HTTP exception: ${e.message}", e)
            null
        }
    }
}

object FastTubeNative {
    private const val TAG = "FastTubeNative"

    @Volatile
    private var libraryLoaded = false

    @Volatile
    private var initialized = false

    private val initLock = Any()

    init {
        libraryLoaded = try {
            System.loadLibrary("vey_fasttube")
            true
        } catch (t: Throwable) {
            Log.w(TAG, "Native fast-tube library unavailable", t)
            false
        }
    }

    val isAvailable: Boolean
        get() = libraryLoaded && initialized

    val isFastPathReady: Boolean
        get() = isAvailable && runCatching { nativeIsReady() }.getOrDefault(false)

    fun ensureInitialized(context: Context, http: OkHttpClient): Boolean {
        if (!libraryLoaded) return false
        if (initialized) return true
        synchronized(initLock) {
            if (initialized) return true
            val solverJs = runCatching {
                context.assets.open("yt_solver_lib.min.js").bufferedReader().use { it.readText() }
            }.getOrNull() ?: return false
            val transport = FastTubeHttpTransport(http)
            val rc = try {
                nativeInit(solverJs, transport)
            } catch (t: Throwable) {
                Log.e(TAG, "Native fast-tube initialization failed", t)
                -1
            }
            initialized = (rc == 0)
            if (initialized) {
                runCatching { nativePrewarm() }
            }
            return initialized
        }
    }

    fun extractAudioOgg(
        cacheDir: File,
        videoId: String,
        cookie: String? = null,
        visitorData: String?,
        playerToken: String?,
        streamingToken: String?,
    ): Pair<File, Long>? {
        if (!isAvailable) return null
        val sabrDir = File(cacheDir, "vey_sabr").apply { mkdirs() }
        val outFile = File(sabrDir, "$videoId.ogg")
        if (outFile.isFile && outFile.length() > 4096L) {
            return outFile to 0L
        }
        val prefixFile = File(sabrDir, "$videoId.stream.ogg")
        val status = runCatching {
            nativeExtractAudioOgg(
                videoId = videoId,
                cookie = cookie.orEmpty(),
                visitor = visitorData.orEmpty(),
                playerToken = playerToken.orEmpty(),
                streamingToken = streamingToken.orEmpty(),
                outOggPath = outFile.absolutePath,
                prefixOggPath = prefixFile.absolutePath,
            )
        }.getOrElse {
            Log.e(TAG, "fast-tube SABR extraction threw ($videoId)", it)
            return null
        }

        if (status.startsWith("OK:") && outFile.isFile && outFile.length() > 1024L) {
            val dur = status.removePrefix("OK:").toLongOrNull() ?: 0L
            return outFile to dur
        }
        Log.d(TAG, "fast-tube SABR extract ($videoId) -> $status")
        return null
    }

    fun solveCipher(videoId: String, sig: String?, n: String?): Pair<String?, String?>? {
        if (!isAvailable) return null
        if (sig.isNullOrBlank() && n.isNullOrBlank()) return null
        val raw = runCatching { nativeSolveCipher(videoId, sig.orEmpty(), n.orEmpty()) }.getOrElse {
            Log.e(TAG, "solveCipher threw ($videoId)", it)
            return null
        } ?: return null
        val solvedSig = raw.substringBefore('|').takeIf { it.isNotBlank() }
        val solvedN = raw.substringAfter('|', "").takeIf { it.isNotBlank() }
        return solvedSig to solvedN
    }

    private external fun nativeInit(solverLibJs: String, transport: FastTubeHttpTransport): Int
    private external fun nativePrewarm()
    private external fun nativeIsReady(): Boolean
    private external fun nativeSolveCipher(videoId: String, sig: String, n: String): String?
    private external fun nativeExtractAudioOgg(
        videoId: String,
        cookie: String,
        visitor: String,
        playerToken: String,
        streamingToken: String,
        outOggPath: String,
        prefixOggPath: String,
    ): String
}
