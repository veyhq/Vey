package su.vey.app.playback

import android.content.ComponentName
import android.content.Context
import android.net.Uri
import android.os.Bundle
import androidx.core.content.ContextCompat
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import su.vey.app.data.AppPrefs
import su.vey.app.data.SavedQueueSnapshot
import su.vey.app.data.Track

data class QueueItem(
    val mediaId: String,
    val title: String,
    val artist: String,
    val album: String,
    val artworkUrl: String?,
    val durationMs: Long,
    val localUri: String? = null,
    val isLocal: Boolean = false,
    val hasVideo: Boolean = false,
    val clipVideoId: String? = null,
) {
    fun toTrack(): Track = Track(
        videoId = mediaId,
        title = title,
        artist = artist,
        album = album,
        thumbnailUrl = artworkUrl.orEmpty(),
        durationSecs = durationMs / 1000.0,
        localUri = localUri,
        isLocal = isLocal,
        hasVideo = hasVideo,
        clipVideoId = clipVideoId,
    )
}

data class PlayerUiState(
    val connected: Boolean = false,
    val isPlaying: Boolean = false,
    val isBuffering: Boolean = false,
    val audioSessionId: Int = C.AUDIO_SESSION_ID_UNSET,
    val mediaId: String? = null,
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val artworkUrl: String? = null,
    val durationMs: Long = 0L,
    val positionMs: Long = 0L,
    val positionAnchorElapsedMs: Long = android.os.SystemClock.elapsedRealtime(),
    val queue: List<QueueItem> = emptyList(),
    val currentIndex: Int = -1,
    val shuffle: Boolean = false,
    val repeatMode: Int = Player.REPEAT_MODE_OFF,
    val playbackSpeed: Float = 1.0f,
    val currentIsLocal: Boolean = false,
    val currentHasVideo: Boolean = false,
    val currentClipVideoId: String? = null,
)

class PlayerManager(
    private val context: Context,
    private val prefs: AppPrefs,
    private val onTrackStarted: (Track) -> Unit = {},
    private val onPrefetchUpcoming: (List<Track>) -> Unit = {},
    private val getLastErrorDetail: () -> String? = { null },
    private val autoplayEnabled: () -> Boolean = { false },
    private val fetchAutoplay: suspend (Track) -> List<Track> = { emptyList() },
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val _state = MutableStateFlow(PlayerUiState(playbackSpeed = prefs.playbackSpeed))
    val state: StateFlow<PlayerUiState> = _state.asStateFlow()

    private val _errors = MutableSharedFlow<String>(extraBufferCapacity = 4)
    val errors: MutableSharedFlow<String> = _errors

    private var controller: MediaController? = null
    private val durations = HashMap<String, Long>()
    private var pendingPlay: Pair<List<Track>, Int>? = null
    private var lastStartedMediaId: String? = null
    private var lastSaveAtMs: Long = 0L
    private var pendingRestored: Boolean = false
    private val autoplayRequested = HashSet<String>()
    private var autoplayJob: Job? = null
    private var autoplayBatches = 0
    private var autoplayTracksAdded = 0

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            sync(player)
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            val idx = controller?.currentMediaItemIndex ?: -1
            val queue = _state.value.queue
            val current = queue.getOrNull(idx)
            if (current != null && current.mediaId != lastStartedMediaId) {
                lastStartedMediaId = current.mediaId
                onTrackStarted(current.toTrack())
            }
            prefetchNextFrom(queue, idx)
            maybePrefetchAutoplay(queue, idx)
            saveSnapshot(force = true)
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            if (playbackState == Player.STATE_ENDED) {
                requestAutoplay(playNow = true)
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            val isLocal = _state.value.currentIsLocal
            val msg = if (isLocal) {
                "Не вдалося відтворити локальний аудіофайл."
            } else {
                getLastErrorDetail()?.takeIf { it.isNotBlank() }
                    ?: "Не вдалося відтворити трек. Перевірте інтернет або спробуйте ще раз."
            }
            _errors.tryEmit(msg)
        }
    }

    init {
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        future.addListener(
            {
                try {
                    val c = future.get()
                    controller = c
                    c.addListener(listener)
                    if (c.mediaItemCount == 0) {
                        val queued = pendingPlay
                        pendingPlay = null
                        if (queued != null) {
                            playList(queued.first, queued.second)
                        } else {
                            restoreQueueIfAvailable(c)
                        }
                    }
                    c.setPlaybackSpeed(prefs.playbackSpeed.coerceIn(0.5f, 2.0f))
                    sync(c)
                    startTicker()
                } catch (_: Throwable) {
                    _state.value = _state.value.copy(connected = false)
                }
            },
            ContextCompat.getMainExecutor(context),
        )
    }

    private fun restoreQueueIfAvailable(c: MediaController) {
        if (pendingRestored) return
        pendingRestored = true
        val snapshot = prefs.loadSavedQueue() ?: return
        if (snapshot.tracks.isEmpty()) return
        val index = snapshot.currentIndex.coerceIn(0, snapshot.tracks.lastIndex)
        snapshot.tracks.forEach(::rememberDuration)
        c.setMediaItems(snapshot.tracks.map(::buildMediaItem), index, snapshot.positionMs.coerceAtLeast(0L))
        c.shuffleModeEnabled = snapshot.shuffle
        c.repeatMode = snapshot.repeatMode
        c.playWhenReady = false
        c.prepare()
    }

    private fun startTicker() {
        scope.launch {
            while (isActive) {
                val c = controller
                delay(if (c?.isPlaying == true) 150L else 400L)
                if (c != null) tick(c)
            }
        }
    }

    private fun tick(c: Player) {
        val duration = c.duration.takeIf { it > 0 && it != C.TIME_UNSET } ?: 0L
        val current = _state.value
        val pos = c.currentPosition.coerceAtLeast(0L)
        _state.value = current.copy(
            isPlaying = c.isPlaying,
            isBuffering = c.playbackState == Player.STATE_BUFFERING,
            positionMs = pos,
            positionAnchorElapsedMs = android.os.SystemClock.elapsedRealtime(),
            durationMs = if (duration > 0) duration else current.durationMs,
            playbackSpeed = c.playbackParameters.speed,
        )
        val now = System.currentTimeMillis()
        if (c.isPlaying && now - lastSaveAtMs > 5_000L) {
            saveSnapshot(force = false)
        }
    }

    private fun sync(player: Player) {
        val count = player.mediaItemCount
        val items = ArrayList<QueueItem>(count)
        for (i in 0 until count) {
            val mi = player.getMediaItemAt(i)
            val md = mi.mediaMetadata
            val extras = md.extras
            val mediaId = mi.mediaId
            val artwork = md.artworkUri?.toString()?.takeIf { it.isNotBlank() }
                ?: extras?.getString(EXTRA_ARTWORK_URL)?.takeIf { it.isNotBlank() }
            val localUri = extras?.getString(EXTRA_LOCAL_URI)
            val isLocal = extras?.getBoolean(EXTRA_IS_LOCAL, false) ?: mediaId.startsWith("local:")
            val hasVideo = extras?.getBoolean(EXTRA_HAS_VIDEO, false) ?: false
            val clipId = extras?.getString(EXTRA_CLIP_VIDEO_ID)
            val storedDur = extras?.getLong(EXTRA_DURATION_MS, 0L) ?: 0L
            items.add(
                QueueItem(
                    mediaId = mediaId,
                    title = md.title?.toString().orEmpty().ifBlank { "Без назви" },
                    artist = md.artist?.toString().orEmpty(),
                    album = md.albumTitle?.toString().orEmpty(),
                    artworkUrl = artwork,
                    durationMs = durations[mediaId] ?: storedDur,
                    localUri = localUri,
                    isLocal = isLocal,
                    hasVideo = hasVideo,
                    clipVideoId = clipId,
                ),
            )
        }
        val index = if (count == 0) -1 else player.currentMediaItemIndex.coerceIn(0, count - 1)
        val current = items.getOrNull(index)
        val duration = player.duration.takeIf { it > 0 && it != C.TIME_UNSET }
            ?: current?.durationMs
            ?: 0L
        _state.value = PlayerUiState(
            connected = true,
            isPlaying = player.isPlaying,
            isBuffering = player.playbackState == Player.STATE_BUFFERING,
            mediaId = current?.mediaId?.takeIf { it.isNotBlank() },
            title = current?.title.orEmpty(),
            artist = current?.artist.orEmpty(),
            album = current?.album.orEmpty(),
            artworkUrl = current?.artworkUrl,
            durationMs = duration,
            positionMs = player.currentPosition.coerceAtLeast(0L),
            positionAnchorElapsedMs = android.os.SystemClock.elapsedRealtime(),
            queue = items,
            currentIndex = index,
            shuffle = player.shuffleModeEnabled,
            repeatMode = player.repeatMode,
            playbackSpeed = player.playbackParameters.speed,
            currentIsLocal = current?.isLocal ?: false,
            currentHasVideo = current?.hasVideo ?: false,
            currentClipVideoId = current?.clipVideoId,
        )
    }

    private fun saveSnapshot(force: Boolean) {
        val s = _state.value
        if (s.queue.isEmpty()) return
        val now = System.currentTimeMillis()
        if (!force && now - lastSaveAtMs < 4_000L) return
        lastSaveAtMs = now
        val snapshot = SavedQueueSnapshot(
            tracks = s.queue.map { it.toTrack() },
            currentIndex = s.currentIndex,
            positionMs = s.positionMs,
            shuffle = s.shuffle,
            repeatMode = s.repeatMode,
            speed = s.playbackSpeed,
        )
        scope.launch(Dispatchers.IO) { prefs.saveQueue(snapshot) }
    }

    private fun buildMediaItem(track: Track): MediaItem {
        val durationMs = (track.durationSecs * 1000.0).toLong().coerceAtLeast(0L)
        val extras = Bundle().apply {
            putString(EXTRA_ARTWORK_URL, track.thumbnailUrl)
            putBoolean(EXTRA_IS_LOCAL, track.isLocal)
            putBoolean(EXTRA_HAS_VIDEO, track.hasVideo)
            putLong(EXTRA_DURATION_MS, durationMs)
            track.localUri?.let { putString(EXTRA_LOCAL_URI, it) }
            track.clipVideoId?.let { putString(EXTRA_CLIP_VIDEO_ID, it) }
        }
        val metadata = MediaMetadata.Builder()
            .setTitle(track.title.ifBlank { "Без назви" })
            .setArtist(track.artist)
            .setAlbumTitle(track.album)
            .setExtras(extras)
            .apply {
                if (track.thumbnailUrl.isNotBlank()) setArtworkUri(Uri.parse(track.thumbnailUrl))
            }
            .build()

        val uri = if (track.isLocal && !track.localUri.isNullOrBlank()) {
            Uri.parse(track.localUri)
        } else {
            Uri.parse("vey://yt/${track.videoId}")
        }

        return MediaItem.Builder()
            .setMediaId(track.videoId)
            .setUri(uri)
            .setMediaMetadata(metadata)
            .build()
    }

    private fun rememberDuration(track: Track) {
        durations[track.videoId] = (track.durationSecs * 1000.0).toLong().coerceAtLeast(0L)
    }

    // ---- YouTube Music radio autoplay ----

    private fun maybePrefetchAutoplay(queue: List<QueueItem>, currentIndex: Int) {
        if (!autoplayEnabled()) return
        val c = controller ?: return
        if (c.repeatMode != Player.REPEAT_MODE_OFF) return
        if (currentIndex < 0 || currentIndex < queue.size - 2) return
        val current = queue.getOrNull(currentIndex) ?: return
        if (current.isLocal || current.mediaId.isBlank()) return
        requestAutoplay(playNow = false, seed = current.toTrack())
    }

    private fun autoplayCapReached(): Boolean =
        autoplayBatches >= MAX_AUTOPLAY_BATCHES || autoplayTracksAdded >= MAX_AUTOPLAY_TRACKS

    private fun requestAutoplay(playNow: Boolean, seed: Track? = null) {
        if (!autoplayEnabled()) return
        if (autoplayCapReached()) {
            android.util.Log.d(
                TAG_AUTOPLAY,
                "skip autoplay: cap reached batches=$autoplayBatches added=$autoplayTracksAdded",
            )
            return
        }
        val state = _state.value
        val track = seed
            ?: state.queue.getOrNull(state.currentIndex)?.toTrack()
            ?: state.queue.lastOrNull()?.toTrack()
            ?: return
        if (track.isLocal || track.videoId.isBlank()) return
        val inserted = autoplayRequested.add(track.videoId)
        if (!inserted && !playNow) return
        val batchNumber = autoplayBatches + 1
        android.util.Log.d(TAG_AUTOPLAY, "request batch=$batchNumber seed=${track.videoId}")
        autoplayJob?.cancel()
        autoplayJob = scope.launch {
            val fetched = try {
                fetchAutoplay(track)
            } catch (_: Throwable) {
                emptyList()
            }
            if (fetched.isEmpty()) return@launch
            val c = controller ?: return@launch
            val existing = HashSet<String>()
            for (i in 0 until c.mediaItemCount) existing.add(c.getMediaItemAt(i).mediaId)
            val remaining = (MAX_AUTOPLAY_TRACKS - autoplayTracksAdded).coerceAtLeast(0)
            val fresh = fetched.filter {
                !it.isLocal && it.videoId.length == 11 && existing.add(it.videoId)
            }.take(remaining)
            if (fresh.isEmpty()) return@launch
            autoplayBatches = batchNumber
            autoplayTracksAdded += fresh.size
            android.util.Log.d(
                TAG_AUTOPLAY,
                "appended n=${fresh.size} totalAdded=$autoplayTracksAdded batches=$autoplayBatches",
            )
            fresh.forEach(::rememberDuration)
            val startIndex = c.mediaItemCount
            c.addMediaItems(fresh.map(::buildMediaItem))
            sync(c)
            saveSnapshot(force = true)
            if (playNow && c.currentMediaItemIndex < startIndex && c.mediaItemCount > startIndex) {
                c.seekTo(startIndex, 0L)
                if (c.playbackState == Player.STATE_IDLE) c.prepare()
                c.play()
                sync(c)
            }
            prefetchNextFrom(_state.value.queue, startIndex)
        }
    }

    fun appendTracks(tracks: List<Track>) {
        val c = controller ?: return
        if (tracks.isEmpty()) return
        val existing = HashSet<String>()
        for (i in 0 until c.mediaItemCount) existing.add(c.getMediaItemAt(i).mediaId)
        val fresh = tracks.filter { it.videoId.isNotBlank() && existing.add(it.videoId) }
        if (fresh.isEmpty()) return
        fresh.forEach(::rememberDuration)
        c.addMediaItems(fresh.map(::buildMediaItem))
        if (c.playbackState == Player.STATE_IDLE && c.mediaItemCount > 0) c.prepare()
        sync(c)
        saveSnapshot(force = true)
    }

    private fun prefetchNextFrom(queue: List<QueueItem>, currentIndex: Int) {
        if (queue.size <= 1 || currentIndex < 0) return
        val upcoming = listOfNotNull(
            queue.getOrNull((currentIndex + 1) % queue.size)?.takeIf { currentIndex + 1 < queue.size || queue.size > 1 },
            queue.getOrNull((currentIndex + 2) % queue.size)?.takeIf { queue.size > 2 },
        ).distinctBy { it.mediaId }.map { it.toTrack() }
        if (upcoming.isNotEmpty()) onPrefetchUpcoming(upcoming)
    }

    fun playList(tracks: List<Track>, startIndex: Int = 0) {
        if (tracks.isEmpty()) return
        val c = controller ?: run {
            pendingPlay = tracks to startIndex
            return
        }
        val index = startIndex.coerceIn(0, tracks.lastIndex)
        autoplayRequested.clear()
        autoplayJob?.cancel()
        autoplayBatches = 0
        autoplayTracksAdded = 0
        tracks.forEach(::rememberDuration)
        c.setMediaItems(tracks.map(::buildMediaItem), index, 0L)
        c.prepare()
        c.playWhenReady = true
        sync(c)
        val started = tracks[index]
        lastStartedMediaId = started.videoId
        onTrackStarted(started)
        maybePrefetchAutoplay(_state.value.queue, index)
        val upcoming = buildList {
            if (tracks.size > 1) add(tracks[(index + 1) % tracks.size])
            if (tracks.size > 2) add(tracks[(index + 2) % tracks.size])
        }
        if (upcoming.isNotEmpty()) onPrefetchUpcoming(upcoming)
        saveSnapshot(force = true)
    }

    fun playShuffled(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        val shuffled = tracks.shuffled()
        playList(shuffled, 0)
        controller?.shuffleModeEnabled = true
        controller?.let(::sync)
        saveSnapshot(force = true)
    }

    fun togglePlayPause() {
        val c = controller ?: return
        if (c.isPlaying) {
            c.pause()
        } else {
            if (c.playbackState == Player.STATE_IDLE) c.prepare()
            c.play()
        }
        sync(c)
        saveSnapshot(force = true)
    }

    fun play() {
        val c = controller ?: return
        if (c.mediaItemCount == 0) return
        if (c.playbackState == Player.STATE_IDLE) c.prepare()
        c.play()
        sync(c)
    }

    fun pause() {
        val c = controller ?: return
        c.pause()
        sync(c)
        saveSnapshot(force = true)
    }

    fun next() {
        val c = controller ?: return
        if (c.mediaItemCount == 0) return
        c.seekToNext()
        c.play()
        sync(c)
    }

    fun previous() {
        val c = controller ?: return
        if (c.mediaItemCount == 0) return
        if (c.currentPosition > 3_500L) {
            c.seekTo(0L)
        } else {
            c.seekToPrevious()
        }
        c.play()
        sync(c)
    }

    fun seekTo(ms: Long, playIfPaused: Boolean = false) {
        val c = controller ?: return
        val clamped = ms.coerceAtLeast(0L)
        c.seekTo(clamped)
        if (playIfPaused && !c.isPlaying) {
            if (c.playbackState == Player.STATE_IDLE) c.prepare()
            c.play()
        }
        _state.value = _state.value.copy(positionMs = clamped)
        saveSnapshot(force = false)
    }

    fun seekBy(deltaMs: Long) {
        val c = controller ?: return
        val duration = c.duration.takeIf { it > 0 && it != C.TIME_UNSET } ?: Long.MAX_VALUE
        val target = (c.currentPosition + deltaMs).coerceIn(0L, duration)
        seekTo(target, false)
    }

    fun toggleShuffle() {
        val c = controller ?: return
        c.shuffleModeEnabled = !c.shuffleModeEnabled
        sync(c)
        saveSnapshot(force = true)
    }

    fun cycleRepeat() {
        val c = controller ?: return
        c.repeatMode = when (c.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
        sync(c)
        saveSnapshot(force = true)
    }

    fun setSpeed(speed: Float) {
        val clamped = speed.coerceIn(0.5f, 2.0f)
        prefs.playbackSpeed = clamped
        controller?.setPlaybackSpeed(clamped)
        _state.value = _state.value.copy(playbackSpeed = clamped)
        saveSnapshot(force = true)
    }

    fun jumpTo(index: Int) {
        val c = controller ?: return
        if (index !in 0 until c.mediaItemCount) return
        c.seekTo(index, 0L)
        if (c.playbackState == Player.STATE_IDLE) c.prepare()
        c.play()
        sync(c)
    }

    fun addToQueue(track: Track) {
        val c = controller ?: return
        if (c.mediaItemCount == 0) {
            playList(listOf(track), 0)
            return
        }
        rememberDuration(track)
        c.addMediaItem(buildMediaItem(track))
        sync(c)
        saveSnapshot(force = true)
    }

    fun playNext(track: Track) {
        val c = controller ?: return
        if (c.mediaItemCount == 0) {
            playList(listOf(track), 0)
            return
        }
        rememberDuration(track)
        val insertAt = (c.currentMediaItemIndex + 1).coerceIn(0, c.mediaItemCount)
        c.addMediaItem(insertAt, buildMediaItem(track))
        sync(c)
        saveSnapshot(force = true)
    }

    fun moveQueueItem(from: Int, to: Int) {
        val c = controller ?: return
        if (from !in 0 until c.mediaItemCount || to !in 0 until c.mediaItemCount || from == to) return
        c.moveMediaItem(from, to)
        sync(c)
        saveSnapshot(force = true)
    }

    fun removeQueueItem(index: Int) {
        val c = controller ?: return
        if (index !in 0 until c.mediaItemCount) return
        c.removeMediaItem(index)
        if (c.mediaItemCount == 0) {
            c.stop()
            c.clearMediaItems()
            prefs.clearSavedQueue()
        }
        sync(c)
        saveSnapshot(force = true)
    }

    fun clearQueue() {
        val c = controller ?: return
        c.stop()
        c.clearMediaItems()
        prefs.clearSavedQueue()
        sync(c)
    }

    companion object {
        private const val TAG_AUTOPLAY = "VeyAutoplay"
        private const val MAX_AUTOPLAY_BATCHES = 2
        private const val MAX_AUTOPLAY_TRACKS = 30
        private const val EXTRA_ARTWORK_URL = "su.vey.app.ARTWORK_URL"
        private const val EXTRA_LOCAL_URI = "su.vey.app.LOCAL_URI"
        private const val EXTRA_IS_LOCAL = "su.vey.app.IS_LOCAL"
        private const val EXTRA_HAS_VIDEO = "su.vey.app.HAS_VIDEO"
        private const val EXTRA_CLIP_VIDEO_ID = "su.vey.app.CLIP_VIDEO_ID"
        private const val EXTRA_DURATION_MS = "su.vey.app.DURATION_MS"
    }
}
