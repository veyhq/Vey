package su.vey.app

import android.app.Application
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import su.vey.app.data.AppPrefs
import su.vey.app.data.LibraryStore
import su.vey.app.data.LyricsClient
import su.vey.app.data.Track
import su.vey.app.data.YouTubeMusicClient
import su.vey.app.playback.PlayerManager

class VeyApplication : Application() {
    lateinit var appPrefs: AppPrefs
    lateinit var ytm: YouTubeMusicClient
    lateinit var lyricsClient: LyricsClient
    lateinit var library: LibraryStore
    lateinit var player: PlayerManager

    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    override fun onCreate() {
        super.onCreate()
        Log.e("VeySABRTest", "VeyApplication.onCreate")
        appPrefs = AppPrefs(this)
        ytm = YouTubeMusicClient().apply {
            prewarmEngine(this@VeyApplication)
        }
        lyricsClient = LyricsClient()
        library = LibraryStore(this, appPrefs, appScope)
        player = PlayerManager(
            context = this,
            prefs = appPrefs,
            onTrackStarted = { track ->
                library.recordPlayed(track)
            },
            onPrefetchUpcoming = { upcoming ->
                ytm.prewarmTracks(upcoming, limit = 2)
            },
            getLastErrorDetail = { ytm.lastStreamError },
            autoplayEnabled = { appPrefs.autoplay },
            fetchAutoplay = { track -> fetchRadioTracks(track) },
        )
    }

    /**
     * YouTube Music radio mix for autoplay. Uses the signed-in account when present,
     * falls back to a related search when the radio endpoint returns nothing.
     */
    suspend fun fetchRadioTracks(track: Track): List<Track> {
        if (track.isLocal || track.videoId.isBlank()) return emptyList()
        val radio = runCatching { ytm.radioTracks(track.videoId, 24) }.getOrDefault(emptyList())
        if (radio.isNotEmpty()) return radio
        val query = listOf(track.artist, track.title)
            .filter { it.isNotBlank() }
            .joinToString(" ")
            .ifBlank { track.title }
        return runCatching { ytm.search(query, 16) }.getOrDefault(emptyList())
    }
}
