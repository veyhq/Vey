package su.vey.app.data

import android.content.Context
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.util.UUID

class LibraryStore(
    private val context: Context,
    private val prefs: AppPrefs,
    private val scope: CoroutineScope,
) {
    private val _tracks = MutableStateFlow<List<LibraryTrack>>(emptyList())
    val tracks: StateFlow<List<LibraryTrack>> = _tracks.asStateFlow()

    private val _favorites = MutableStateFlow<List<LibraryTrack>>(emptyList())
    val favorites: StateFlow<List<LibraryTrack>> = _favorites.asStateFlow()

    private val _playlists = MutableStateFlow<List<Playlist>>(emptyList())
    val playlists: StateFlow<List<Playlist>> = _playlists.asStateFlow()

    private val _history = MutableStateFlow<List<Track>>(emptyList())
    val history: StateFlow<List<Track>> = _history.asStateFlow()

    private val _localTracks = MutableStateFlow<List<Track>>(emptyList())
    val localTracks: StateFlow<List<Track>> = _localTracks.asStateFlow()

    private val _localScanning = MutableStateFlow(false)
    val localScanning: StateFlow<Boolean> = _localScanning.asStateFlow()

    private val _loading = MutableStateFlow(false)
    val loading: StateFlow<Boolean> = _loading.asStateFlow()

    private val _loaded = MutableStateFlow(false)
    val loaded: StateFlow<Boolean> = _loaded.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    val allCombinedTracks: StateFlow<List<Track>> = combine(_tracks, _localTracks) { saved, local ->
        val seen = HashSet<String>()
        val merged = ArrayList<Track>(saved.size + local.size)
        for (t in saved) {
            if (seen.add(t.id)) merged.add(t.toTrack())
        }
        for (t in local) {
            if (seen.add(t.videoId)) merged.add(t)
        }
        merged
    }.stateIn(scope, SharingStarted.Eagerly, emptyList())

    val albums: StateFlow<List<LocalCollection>> = combine(_tracks, _localTracks) { saved, local ->
        val all = (saved.map { it.toTrack() } + local).distinctBy { it.videoId }
        LocalAudioScanner.groupAlbums(all)
    }.stateIn(scope, SharingStarted.Eagerly, emptyList())

    val artists: StateFlow<List<LocalCollection>> = combine(_tracks, _localTracks) { saved, local ->
        val all = (saved.map { it.toTrack() } + local).distinctBy { it.videoId }
        LocalAudioScanner.groupArtists(all)
    }.stateIn(scope, SharingStarted.Eagerly, emptyList())

    init {
        refresh()
        if (LocalAudioScanner.hasAudioPermission(context)) {
            scanLocalAudio()
        }
    }

    private fun persistTracks() {
        val snapshot = _tracks.value
        scope.launch(Dispatchers.IO) { prefs.saveTracks(snapshot) }
    }

    private fun persistFavorites() {
        val snapshot = _favorites.value
        scope.launch(Dispatchers.IO) { prefs.saveFavorites(snapshot) }
    }

    private fun persistPlaylists() {
        val snapshot = _playlists.value
        scope.launch(Dispatchers.IO) { prefs.savePlaylists(snapshot) }
    }

    private fun persistHistory() {
        val snapshot = _history.value
        scope.launch(Dispatchers.IO) { prefs.saveHistory(snapshot) }
    }

    fun scanLocalAudio(onDone: ((Int) -> Unit)? = null) {
        if (_localScanning.value) return
        _localScanning.value = true
        scope.launch {
            try {
                val found = LocalAudioScanner.scanDeviceAudio(context)
                _localTracks.value = found
                onDone?.invoke(found.size)
            } finally {
                _localScanning.value = false
            }
        }
    }

    fun refresh() {
        if (_loading.value) return
        _loading.value = true
        _error.value = null
        scope.launch(Dispatchers.IO) {
            try {
                val savedTracks = prefs.loadTracks()
                val savedFavs = prefs.loadFavorites()
                val savedPlaylists = prefs.loadPlaylists()
                val savedHistory = prefs.loadHistory()
                _tracks.value = savedTracks
                _favorites.value = savedFavs
                _playlists.value = savedPlaylists
                _history.value = savedHistory
                _loaded.value = true
            } catch (e: Exception) {
                _error.value = e.message ?: "Не вдалося прочитати локальну медіатеку"
            } finally {
                _loading.value = false
            }
        }
    }

    fun recordPlayed(track: Track) {
        if (track.videoId.isBlank()) return
        val updatedHistory = (listOf(track) + _history.value.filterNot { it.videoId == track.videoId })
            .take(AppPrefs.MAX_HISTORY)
        _history.value = updatedHistory
        persistHistory()

        val existing = _tracks.value.firstOrNull { it.id == track.videoId }
        val updatedTrack = (existing ?: track.toLibraryTrack(favorite = isFavorite(track.videoId)))
            .copy(playedAtMs = System.currentTimeMillis())
        _tracks.value = listOf(updatedTrack) + _tracks.value.filterNot { it.id == track.videoId }
        persistTracks()
    }

    fun findTrack(id: String): LibraryTrack? =
        _tracks.value.firstOrNull { it.id == id }
            ?: _favorites.value.firstOrNull { it.id == id }
            ?: _localTracks.value.firstOrNull { it.videoId == id }?.toLibraryTrack(favorite = isFavorite(id))

    fun resolveTrack(id: String): Track? =
        _localTracks.value.firstOrNull { it.videoId == id }
            ?: _tracks.value.firstOrNull { it.id == id }?.toTrack()
            ?: _favorites.value.firstOrNull { it.id == id }?.toTrack()
            ?: _history.value.firstOrNull { it.videoId == id }

    fun isFavorite(id: String): Boolean = _favorites.value.any { it.id == id }

    suspend fun ensureTrack(track: Track): LibraryTrack {
        _tracks.value.firstOrNull { it.id == track.videoId }?.let { return it }
        val saved = track.toLibraryTrack(
            favorite = isFavorite(track.videoId),
            playedAtMs = System.currentTimeMillis(),
        )
        _tracks.value = listOf(saved) + _tracks.value.filter { it.id != saved.id }
        persistTracks()
        return saved
    }

    suspend fun toggleFavorite(track: Track): Boolean {
        ensureTrack(track)
        val newFav = !isFavorite(track.videoId)
        applyFavoriteState(track, newFav)
        return newFav
    }

    private fun applyFavoriteState(track: Track, favorite: Boolean) {
        if (favorite) {
            val base = _tracks.value.firstOrNull { it.id == track.videoId }
                ?: track.toLibraryTrack(favorite = true)
            val fav = base.copy(favorite = true)
            _favorites.value = listOf(fav) + _favorites.value.filter { it.id != track.videoId }
            _tracks.value = _tracks.value.map { if (it.id == track.videoId) it.copy(favorite = true) else it }
        } else {
            _favorites.value = _favorites.value.filter { it.id != track.videoId }
            _tracks.value = _tracks.value.map { if (it.id == track.videoId) it.copy(favorite = false) else it }
        }
        persistFavorites()
        persistTracks()
    }

    suspend fun addToPlaylist(playlistId: String, track: Track) {
        ensureTrack(track)
        _playlists.value = _playlists.value.map {
            if (it.id == playlistId && !it.trackIds.contains(track.videoId)) {
                it.copy(trackIds = it.trackIds + track.videoId)
            } else {
                it
            }
        }
        persistPlaylists()
    }

    suspend fun addMultipleToPlaylist(playlistId: String, tracks: List<Track>) {
        if (tracks.isEmpty()) return
        tracks.forEach { ensureTrack(it) }
        val newIds = tracks.map { it.videoId }
        _playlists.value = _playlists.value.map { pl ->
            if (pl.id == playlistId) {
                pl.copy(trackIds = (pl.trackIds + newIds).distinct())
            } else {
                pl
            }
        }
        persistPlaylists()
    }

    suspend fun removeFromPlaylist(playlistId: String, trackId: String) {
        _playlists.value = _playlists.value.map {
            if (it.id == playlistId) it.copy(trackIds = it.trackIds.filter { id -> id != trackId }) else it
        }
        persistPlaylists()
    }

    suspend fun movePlaylistTrack(playlistId: String, fromIndex: Int, toIndex: Int) {
        _playlists.value = _playlists.value.map { pl ->
            if (pl.id != playlistId) pl
            else {
                val ids = pl.trackIds.toMutableList()
                if (fromIndex !in ids.indices || toIndex !in ids.indices || fromIndex == toIndex) return@map pl
                val item = ids.removeAt(fromIndex)
                ids.add(toIndex, item)
                pl.copy(trackIds = ids)
            }
        }
        persistPlaylists()
    }

    suspend fun createPlaylist(title: String, initialTracks: List<Track> = emptyList()): Playlist {
        val clean = title.trim()
        val id = "pl-${UUID.randomUUID()}"
        val trackIds = initialTracks.map { it.videoId }.distinct()
        initialTracks.forEach { ensureTrack(it) }
        val playlist = Playlist(id = id, title = clean, trackIds = trackIds)
        _playlists.value = listOf(playlist) + _playlists.value.filter { it.id != playlist.id }
        persistPlaylists()
        return playlist
    }

    suspend fun renamePlaylist(playlistId: String, newTitle: String) {
        val clean = newTitle.trim()
        if (clean.isEmpty()) return
        _playlists.value = _playlists.value.map { pl ->
            if (pl.id == playlistId) pl.copy(title = clean) else pl
        }
        persistPlaylists()
    }

    suspend fun deletePlaylist(playlistId: String) {
        _playlists.value = _playlists.value.filterNot { it.id == playlistId }
        persistPlaylists()
    }

    suspend fun importPlaylistFromTracks(title: String, tracks: List<Track>): Playlist =
        createPlaylist(title, tracks)
}
