package su.vey.app.playback

import android.app.PendingIntent
import android.content.Intent
import android.net.Uri
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import su.vey.app.MainActivity
import su.vey.app.VeyApplication

@UnstableApi
class PlaybackService : MediaSessionService() {
    private var mediaSession: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        setMediaNotificationProvider(DefaultMediaNotificationProvider(this))

        val app = application as VeyApplication
        val ytmClient = app.ytm

        val httpFactory = DefaultHttpDataSource.Factory()
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(15_000)
            .setReadTimeoutMs(30_000)

        val baseFactory = DefaultDataSource.Factory(this, httpFactory)

        val retriedIds = java.util.Collections.synchronizedSet(HashSet<String>())
        val resolvingFactory = ResolvingDataSource.Factory(baseFactory) { dataSpec ->
            val uri = dataSpec.uri
            if (uri.scheme == "vey" && uri.host == "yt") {
                val videoId = uri.lastPathSegment.orEmpty().trim()
                val stream = ytmClient.resolveAudioStreamBlocking(videoId, forceRefresh = videoId in retriedIds)
                val resolvedUri = Uri.parse(stream.url)
                if (resolvedUri.scheme == "file") {
                    dataSpec.buildUpon()
                        .setUri(resolvedUri)
                        .build()
                } else {
                    val headers = if (stream.webOrigin != null) {
                        buildMap {
                            stream.userAgent.takeIf { it.isNotBlank() }?.let { put("User-Agent", it) }
                            put("Origin", stream.webOrigin)
                            put("Referer", "${stream.webOrigin}/")
                            ytmClient.sessionCookie?.takeIf { it.isNotBlank() }?.let {
                                put("Cookie", it)
                            }
                        }
                    } else {
                        stream.userAgent.takeIf { it.isNotBlank() }
                            ?.let { mapOf("User-Agent" to it) }
                            ?: emptyMap()
                    }
                    dataSpec.buildUpon()
                        .setUri(resolvedUri)
                        .setHttpRequestHeaders(headers)
                        .build()
                }
            } else {
                dataSpec
            }
        }

        val player = ExoPlayer.Builder(this)
            .setMediaSourceFactory(DefaultMediaSourceFactory(resolvingFactory))
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
                    .setUsage(C.USAGE_MEDIA)
                    .build(),
                true,
            )
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()

        player.addListener(object : Player.Listener {
            override fun onMediaItemTransition(mediaItem: androidx.media3.common.MediaItem?, reason: Int) {
                mediaItem?.mediaId?.let { retriedIds.remove(it) }
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_READY) {
                    player.currentMediaItem?.mediaId?.let { retriedIds.remove(it) }
                }
            }

            override fun onPlayerError(error: PlaybackException) {
                val mediaId = player.currentMediaItem?.mediaId
                if (!mediaId.isNullOrBlank() && !mediaId.startsWith("local:")) {
                    ytmClient.markForceSabr(mediaId)
                    ytmClient.invalidateStream(mediaId)
                    if (retriedIds.add(mediaId)) {
                        val pos = player.currentPosition.coerceAtLeast(0L)
                        player.prepare()
                        if (pos > 0L) player.seekTo(pos)
                        player.playWhenReady = true
                    }
                }
            }
        })

        val sessionActivity = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        mediaSession = MediaSession.Builder(this, player)
            .setSessionActivity(sessionActivity)
            .build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = mediaSession

    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = mediaSession?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        mediaSession?.run {
            player.release()
            release()
        }
        mediaSession = null
        super.onDestroy()
    }
}
