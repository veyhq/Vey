package su.vey.app.ui

import android.app.Application
import android.graphics.drawable.BitmapDrawable
import androidx.compose.ui.graphics.Color
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import coil.Coil
import coil.request.ImageRequest
import coil.request.SuccessResult
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import su.vey.app.VeyApplication
import su.vey.app.data.ArtistPageModel
import su.vey.app.data.HomeShelf
import su.vey.app.data.LibraryStore
import su.vey.app.data.LocalAudioScanner
import su.vey.app.data.LyricsUiState
import su.vey.app.data.MiniPlayerStyle
import su.vey.app.data.MintEngineState
import su.vey.app.data.PlayerBgStyle
import su.vey.app.data.Playlist
import su.vey.app.data.SearchFilter
import su.vey.app.data.SliderStyle
import su.vey.app.data.ThemeMode
import su.vey.app.data.Track
import su.vey.app.data.toHomeItem
import su.vey.app.data.toTrack
import su.vey.app.playback.PlayerManager
import su.vey.app.ui.theme.extractSeedColor

data class HomeUiState(
    val loading: Boolean = false,
    val loaded: Boolean = false,
    val tracks: List<Track> = emptyList(),
    val shelves: List<HomeShelf> = emptyList(),
    val error: String? = null,
)

data class SearchUiState(
    val results: List<Track> = emptyList(),
    val localResults: List<Track> = emptyList(),
    val loading: Boolean = false,
    val performed: Boolean = false,
    val searchedQuery: String = "",
    val filter: SearchFilter = SearchFilter.ALL,
    val error: String? = null,
)

data class ArtistDetailState(
    val loading: Boolean = false,
    val query: String = "",
    val page: ArtistPageModel? = null,
    val fallbackTracks: List<Track> = emptyList(),
)

private data class LyricKey(
    val mediaId: String?,
    val title: String,
    val artist: String,
    val album: String,
    val durationMs: Long,
    val provider: String,
)

class VeyViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application as VeyApplication
    val library: LibraryStore = app.library
    val player: PlayerManager = app.player

    private val _themeMode = MutableStateFlow(app.appPrefs.themeMode)
    val themeMode: StateFlow<ThemeMode> = _themeMode.asStateFlow()

    private val _reducedMotion = MutableStateFlow(app.appPrefs.reducedMotion)
    val reducedMotion: StateFlow<Boolean> = _reducedMotion.asStateFlow()

    private val _dynamicArtSeed = MutableStateFlow<Color?>(null)
    val dynamicArtSeed: StateFlow<Color?> = _dynamicArtSeed.asStateFlow()

    private val _autoplay = MutableStateFlow(app.appPrefs.autoplay)
    val autoplay: StateFlow<Boolean> = _autoplay.asStateFlow()

    private val _lyricsTranslation = MutableStateFlow(app.appPrefs.lyricsTranslation)
    val lyricsTranslation: StateFlow<Boolean> = _lyricsTranslation.asStateFlow()

    private val _lyricsRomanization = MutableStateFlow(app.appPrefs.lyricsRomanization)
    val lyricsRomanization: StateFlow<Boolean> = _lyricsRomanization.asStateFlow()

    private val _lyricsProvider = MutableStateFlow(app.appPrefs.lyricsProvider)
    val lyricsProvider: StateFlow<String> = _lyricsProvider.asStateFlow()

    private val _lyricsOffsetMs = MutableStateFlow(app.appPrefs.lyricsOffsetMs)
    val lyricsOffsetMs: StateFlow<Long> = _lyricsOffsetMs.asStateFlow()

    private val _sliderStyle = MutableStateFlow(app.appPrefs.sliderStyle)
    val sliderStyle: StateFlow<SliderStyle> = _sliderStyle.asStateFlow()

    private val _playerBgStyle = MutableStateFlow(app.appPrefs.playerBgStyle)
    val playerBgStyle: StateFlow<PlayerBgStyle> = _playerBgStyle.asStateFlow()

    private val _miniPlayerStyle = MutableStateFlow(app.appPrefs.miniPlayerStyle)
    val miniPlayerStyle: StateFlow<MiniPlayerStyle> = _miniPlayerStyle.asStateFlow()

    private val _braccatoThemeId = MutableStateFlow(app.appPrefs.braccatoThemeId)
    val braccatoThemeId: StateFlow<String> = _braccatoThemeId.asStateFlow()

    private val _recentSearches = MutableStateFlow(app.appPrefs.recentSearches)
    val recentSearches: StateFlow<List<String>> = _recentSearches.asStateFlow()

    private val _hasAudioPermission = MutableStateFlow(LocalAudioScanner.hasAudioPermission(app))
    val hasAudioPermission: StateFlow<Boolean> = _hasAudioPermission.asStateFlow()

    private val _hasNotificationPermission = MutableStateFlow(LocalAudioScanner.hasNotificationPermission(app))
    val hasNotificationPermission: StateFlow<Boolean> = _hasNotificationPermission.asStateFlow()

    private val _home = MutableStateFlow(HomeUiState())
    val home: StateFlow<HomeUiState> = _home.asStateFlow()

    private val _search = MutableStateFlow(SearchUiState())
    val search: StateFlow<SearchUiState> = _search.asStateFlow()

    private val _lyrics = MutableStateFlow<LyricsUiState>(LyricsUiState.Idle)
    val lyrics: StateFlow<LyricsUiState> = _lyrics.asStateFlow()

    private val _artistDetail = MutableStateFlow<ArtistDetailState?>(null)
    val artistDetail: StateFlow<ArtistDetailState?> = _artistDetail.asStateFlow()

    private val _mintStatus = MutableStateFlow(MintEngineState.COLD)
    val mintStatus: StateFlow<MintEngineState> = _mintStatus.asStateFlow()

    val isFastTubeNativeReady: Boolean
        get() = su.vey.app.data.FastTubeNative.isAvailable

    val isYtSignedIn: Boolean
        get() = app.ytm.isSignedIn

    fun setYtSessionCookie(raw: String?) {
        app.ytm.setSessionCookie(raw)
        if (app.ytm.isSignedIn) {
            app.ytm.prewarmEngine(app, force = true)
            toast("YouTube Music сесію збережено")
        } else if (raw.isNullOrBlank()) {
            toast("Сесію YouTube Music видалено")
        } else {
            toast("Cookie не містить SAPISID")
        }
    }

    private val _messages = MutableSharedFlow<String>(extraBufferCapacity = 8)
    val messages = _messages.asSharedFlow()

    private var searchJob: Job? = null
    private var lyricsJob: Job? = null
    private var artColorJob: Job? = null
    private var lastSearchQuery: String = ""
    private val trackCache = HashMap<String, Track>()

    private fun cacheTracks(tracks: List<Track>) {
        tracks.forEach { trackCache[it.videoId] = it }
    }

    fun resolveTrack(id: String): Track? =
        trackCache[id] ?: library.resolveTrack(id)

    init {
        loadHome()
        library.refresh()
        app.ytm.mintState?.let { flow ->
            viewModelScope.launch {
                flow.collect { _mintStatus.value = it }
            }
        }
        viewModelScope.launch {
            app.player.errors.collect { _messages.emit(it) }
        }
        viewModelScope.launch {
            app.player.state
                .map { it.artworkUrl }
                .distinctUntilChanged()
                .collect { url ->
                    updateDynamicSeed(url)
                }
        }
        viewModelScope.launch {
            app.player.state
                .map {
                    Triple(it.mediaId, it.title, it.artist)
                }
                .distinctUntilChanged()
                .collect { (mediaId, title, artist) ->
                    val current = lyricsJob
                    if (current != null && current.isActive) current.cancel()
                    if (mediaId == null || title.isBlank()) {
                        _lyrics.value = LyricsUiState.Idle
                    } else {
                        val s = app.player.state.value
                        val cleanArtist = artist
                            .replace(" - Topic", "", ignoreCase = true)
                            .substringBefore(" · ")
                            .substringBefore(" • ")
                            .trim()
                        val key = LyricKey(
                            mediaId = mediaId,
                            title = title.trim(),
                            artist = cleanArtist,
                            album = s.album.trim(),
                            durationMs = s.durationMs,
                            provider = _lyricsProvider.value,
                        )
                        lyricsJob = viewModelScope.launch { fetchLyricsFor(key) }
                    }
                }
        }
    }

    private fun updateDynamicSeed(artworkUrl: String?) {
        artColorJob?.cancel()
        if (artworkUrl.isNullOrBlank()) {
            _dynamicArtSeed.value = null
            return
        }
        artColorJob = viewModelScope.launch {
            val seed = withContext(Dispatchers.IO) {
                try {
                    val loader = Coil.imageLoader(app)
                    val request = ImageRequest.Builder(app)
                        .data(artworkUrl)
                        .size(96)
                        .allowHardware(false)
                        .build()
                    val result = loader.execute(request)
                    val bmp = (result as? SuccessResult)?.drawable.let { it as? BitmapDrawable }?.bitmap
                    if (bmp != null) extractSeedColor(bmp) else null
                } catch (_: Exception) {
                    null
                }
            }
            if (seed != null) {
                _dynamicArtSeed.value = seed
            }
        }
    }

    private fun toast(message: String) {
        _messages.tryEmit(message)
    }

    // ---- Permissions & Device Audio ----

    fun refreshPermissions() {
        val hadAudio = _hasAudioPermission.value
        val hasAudio = LocalAudioScanner.hasAudioPermission(app)
        _hasAudioPermission.value = hasAudio
        _hasNotificationPermission.value = LocalAudioScanner.hasNotificationPermission(app)
        if (!hadAudio && hasAudio) {
            scanDeviceAudio(showToast = true)
        }
    }

    fun scanDeviceAudio(showToast: Boolean = true) {
        if (!LocalAudioScanner.hasAudioPermission(app)) {
            if (showToast) toast("Надайте доступ до аудіофайлів пристрою")
            return
        }
        library.scanLocalAudio { count ->
            if (showToast) {
                toast(if (count > 0) "Знайдено $count локальних треків" else "Локальні аудіофайли не знайдено")
            }
        }
    }

    // ---- Appearance & Preferences ----

    fun setThemeMode(mode: ThemeMode) {
        app.appPrefs.themeMode = mode
        _themeMode.value = mode
    }

    fun setReducedMotion(enabled: Boolean) {
        app.appPrefs.reducedMotion = enabled
        _reducedMotion.value = enabled
    }

    fun setAutoplay(enabled: Boolean) {
        app.appPrefs.autoplay = enabled
        _autoplay.value = enabled
        toast(if (enabled) "Автовідтворення увімкнено" else "Автовідтворення вимкнено")
    }

    fun startRadio() {
        val state = player.state.value
        val current = state.queue.getOrNull(state.currentIndex)?.toTrack() ?: return
        if (current.isLocal) {
            toast("Радіо недоступне для локального файлу")
            return
        }
        viewModelScope.launch {
            val tracks = app.fetchRadioTracks(current)
            if (tracks.isEmpty()) {
                toast("Не вдалося завантажити радіо YouTube Music")
                return@launch
            }
            cacheTracks(tracks)
            player.appendTracks(tracks)
            toast("Додано схожих треків: ${tracks.size}")
        }
    }

    fun setLyricsTranslation(enabled: Boolean) {
        app.appPrefs.lyricsTranslation = enabled
        _lyricsTranslation.value = enabled
    }

    fun setLyricsRomanization(enabled: Boolean) {
        app.appPrefs.lyricsRomanization = enabled
        _lyricsRomanization.value = enabled
    }

    fun setLyricsProvider(provider: String) {
        val clean = provider.ifBlank { "Auto" }
        app.appPrefs.lyricsProvider = clean
        _lyricsProvider.value = clean
        retryLyrics()
    }

    fun adjustLyricsOffset(deltaMs: Long) {
        val next = (_lyricsOffsetMs.value + deltaMs).coerceIn(-10_000L, 10_000L)
        app.appPrefs.lyricsOffsetMs = next
        _lyricsOffsetMs.value = next
    }

    fun resetLyricsOffset() {
        app.appPrefs.lyricsOffsetMs = 0L
        _lyricsOffsetMs.value = 0L
    }

    fun setSliderStyle(style: SliderStyle) {
        app.appPrefs.sliderStyle = style
        _sliderStyle.value = style
    }

    fun setPlayerBgStyle(style: PlayerBgStyle) {
        app.appPrefs.playerBgStyle = style
        _playerBgStyle.value = style
    }

    fun setMiniPlayerStyle(style: MiniPlayerStyle) {
        app.appPrefs.miniPlayerStyle = style
        _miniPlayerStyle.value = style
    }

    fun setBraccatoThemeId(id: String) {
        val clean = id.ifBlank { "sustain" }
        app.appPrefs.braccatoThemeId = clean
        _braccatoThemeId.value = clean
    }

    // ---- Home Catalog ----

    fun loadHome() {
        if (_home.value.loading) return
        _home.value = _home.value.copy(loading = true, error = null)
        viewModelScope.launch {
            try {
                val catalog = app.ytm.home()
                val tracks = catalog.sections
                    .flatMap { it.items }
                    .map { it.toTrack() }
                    .filter { it.videoId.isNotBlank() }
                    .distinctBy { it.videoId }
                cacheTracks(tracks)
                _home.value = HomeUiState(
                    loading = false,
                    loaded = true,
                    tracks = tracks,
                    shelves = catalog.sections,
                )
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _home.value = _home.value.copy(
                    loading = false,
                    error = e.message ?: "Не вдалося завантажити збірку.",
                )
            }
        }
    }

    // ---- Search ----

    fun setSearchFilter(filter: SearchFilter) {
        _search.value = _search.value.copy(filter = filter)
    }

    fun search(raw: String, force: Boolean = false) {
        val q = raw.trim()
        if (q.isEmpty()) return
        val localMatches = filterLocalTracks(q)
        if (!force && q == lastSearchQuery && !_search.value.loading && _search.value.error == null) {
            _search.value = _search.value.copy(localResults = localMatches)
            return
        }
        lastSearchQuery = q
        _recentSearches.value = app.appPrefs.addRecentSearch(q)
        searchJob?.cancel()
        _search.value = _search.value.copy(
            loading = true,
            performed = true,
            searchedQuery = q,
            localResults = localMatches,
            error = null,
        )
        searchJob = viewModelScope.launch {
            try {
                val results = app.ytm.search(q, 30)
                cacheTracks(results)
                _search.value = _search.value.copy(
                    results = results,
                    localResults = filterLocalTracks(q),
                    loading = false,
                    performed = true,
                    searchedQuery = q,
                    error = null,
                )
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _search.value = _search.value.copy(
                    results = emptyList(),
                    localResults = filterLocalTracks(q),
                    loading = false,
                    performed = true,
                    searchedQuery = q,
                    error = e.message ?: "Пошук не вдався.",
                )
            }
        }
    }

    private fun filterLocalTracks(q: String): List<Track> {
        val needle = q.lowercase()
        return library.allCombinedTracks.value.filter { t ->
            t.title.lowercase().contains(needle) ||
                t.artist.lowercase().contains(needle) ||
                t.album.lowercase().contains(needle)
        }
    }

    fun removeRecentSearch(query: String) {
        _recentSearches.value = app.appPrefs.removeRecentSearch(query)
    }

    fun clearRecentSearches() {
        _recentSearches.value = app.appPrefs.clearRecentSearches()
    }

    fun retrySearch() {
        val q = _search.value.searchedQuery
        if (q.isNotBlank()) search(q, force = true)
    }

    fun clearSearch() {
        searchJob?.cancel()
        lastSearchQuery = ""
        _search.value = SearchUiState(filter = _search.value.filter)
    }

    // ---- Artist Detail ----

    fun openArtist(nameOrId: String, isId: Boolean = false) {
        val clean = nameOrId.trim()
        if (clean.isEmpty()) return
        val localMatches = library.allCombinedTracks.value.filter {
            it.artist.equals(clean, ignoreCase = true) ||
                it.artist.contains(clean, ignoreCase = true)
        }
        _artistDetail.value = ArtistDetailState(
            loading = true,
            query = clean,
            fallbackTracks = localMatches,
        )
        viewModelScope.launch {
            val page = app.ytm.artist(clean, isId)
            val resolvedTracks = if (page != null && page.tracks.isNotEmpty()) {
                cacheTracks(page.tracks)
                page.tracks
            } else if (page == null) {
                try {
                    app.ytm.search(clean, 20).also(::cacheTracks)
                } catch (_: Exception) {
                    emptyList()
                }
            } else {
                emptyList()
            }
            val current = _artistDetail.value
            if (current?.query == clean) {
                val combinedFallback = (localMatches + resolvedTracks).distinctBy { it.videoId }
                _artistDetail.value = current.copy(
                    loading = false,
                    page = page ?: if (combinedFallback.isNotEmpty()) {
                        ArtistPageModel(
                            name = clean,
                            thumbnailUrl = combinedFallback.firstOrNull { it.thumbnailUrl.isNotBlank() }?.thumbnailUrl.orEmpty(),
                            tracks = combinedFallback,
                            sections = listOf(
                                HomeShelf(
                                    key = "artist-tracks",
                                    title = "Популярні треки",
                                    items = combinedFallback.mapIndexed { i, t -> t.toHomeItem(i) },
                                ),
                            ),
                        )
                    } else null,
                    fallbackTracks = combinedFallback,
                )
            }
        }
    }

    fun closeArtist() {
        _artistDetail.value = null
    }

    fun openCollection(browseId: String, title: String = "") {
        val clean = browseId.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            try {
                val tracks = app.ytm.collectionTracks(clean)
                if (tracks.isEmpty()) {
                    toast("Не вдалося відкрити колекцію")
                    return@launch
                }
                cacheTracks(tracks)
                player.playList(tracks, 0)
                if (title.isNotBlank()) toast("Грає «$title» (${tracks.size})")
            } catch (_: Exception) {
                toast("Не вдалося завантажити колекцію")
            }
        }
    }

    // ---- Lyrics ----

    private suspend fun fetchLyricsFor(key: LyricKey) {
        _lyrics.value = LyricsUiState.Loading
        try {
            val choice = app.lyricsClient.fetch(
                title = key.title,
                artist = key.artist,
                album = key.album.takeIf { it.isNotBlank() },
                durationMs = key.durationMs.takeIf { it > 0 },
                videoId = key.mediaId?.takeUnless { it.startsWith("local:") },
                preferredProvider = key.provider.takeUnless { it.equals("auto", ignoreCase = true) },
            )
            _lyrics.value = if (choice != null) LyricsUiState.Ready(choice) else LyricsUiState.Empty
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _lyrics.value = LyricsUiState.Error(e.message ?: "Не вдалося завантажити текст пісні.")
        }
    }

    fun retryLyrics() {
        val s = app.player.state.value
        val key = LyricKey(s.mediaId, s.title, s.artist, s.album, s.durationMs, _lyricsProvider.value)
        if (key.mediaId == null || key.title.isBlank()) return
        lyricsJob?.cancel()
        lyricsJob = viewModelScope.launch { fetchLyricsFor(key) }
    }

    // ---- Playback wrappers ----

    fun playList(tracks: List<Track>, startIndex: Int) {
        if (tracks.isEmpty()) return
        cacheTracks(tracks)
        player.playList(tracks, startIndex)
    }

    fun playShuffled(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        cacheTracks(tracks)
        player.playShuffled(tracks)
    }

    fun queueAll(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        cacheTracks(tracks)
        tracks.forEach { player.addToQueue(it) }
        toast("Додано до черги: ${tracks.size}")
    }

    fun prewarmEngineNow() {
        app.ytm.prewarmEngine(app, force = true)
        toast("Оновлюємо Fast-Tube та токени потоку…")
    }

    fun refreshCurrentStream() {
        val state = player.state.value
        val id = state.mediaId ?: return
        if (!id.startsWith("local:")) {
            app.ytm.invalidateStream(id)
            app.ytm.markForceSabr(id)
        }
        val idx = state.currentIndex
        val pos = state.positionMs
        if (idx >= 0) {
            player.jumpTo(idx)
            if (pos > 0L) player.seekTo(pos, true)
            toast("Оновлюємо потік…")
        }
    }

    fun togglePlayPause() = player.togglePlayPause()

    fun next() = player.next()

    fun previous() = player.previous()

    fun seekTo(ms: Long, playIfPaused: Boolean = false) = player.seekTo(ms, playIfPaused)

    fun seekBy(deltaMs: Long) = player.seekBy(deltaMs)

    fun toggleShuffle() = player.toggleShuffle()

    fun cycleRepeat() = player.cycleRepeat()

    fun setPlaybackSpeed(speed: Float) {
        player.setSpeed(speed)
        toast("Швидкість: ${"%.2f".format(speed).trimEnd('0').trimEnd('.')}×")
    }

    fun jumpToQueue(index: Int) = player.jumpTo(index)

    fun moveQueueItem(from: Int, to: Int) = player.moveQueueItem(from, to)

    fun removeQueueItem(index: Int) = player.removeQueueItem(index)

    fun clearQueue() {
        player.clearQueue()
        toast("Чергу очищено")
    }

    fun addToQueue(track: Track) {
        cacheTracks(listOf(track))
        player.addToQueue(track)
        toast("Додано в чергу")
    }

    fun addMultipleToQueue(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        cacheTracks(tracks)
        tracks.forEach { player.addToQueue(it) }
        toast("Додано ${tracks.size} треків у чергу")
    }

    fun playNext(track: Track) {
        cacheTracks(listOf(track))
        player.playNext(track)
        toast("Наступний трек у черзі")
    }

    fun playMultipleNext(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        cacheTracks(tracks)
        tracks.asReversed().forEach { player.playNext(it) }
        toast("Додано наступними: ${tracks.size}")
    }

    // ---- Library / Playlists ----

    fun refreshLibrary() = library.refresh()

    fun toggleFavorite(track: Track) {
        viewModelScope.launch {
            try {
                val favorite = library.toggleFavorite(track)
                toast(if (favorite) "Додано до обраного" else "Прибрано з обраного")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                toast(e.message ?: "Не вдалося оновити обране")
            }
        }
    }

    fun favoriteMultiple(tracks: List<Track>) {
        viewModelScope.launch {
            tracks.forEach { t ->
                if (!library.isFavorite(t.videoId)) {
                    try {
                        library.toggleFavorite(t)
                    } catch (_: Exception) {
                    }
                }
            }
            toast("Оновлено обране (${tracks.size})")
        }
    }

    fun addToPlaylist(playlistId: String, track: Track) {
        val playlist = library.playlists.value.firstOrNull { it.id == playlistId }
        if (playlist == null) {
            toast("Плейлист не знайдено")
            return
        }
        if (playlist.trackIds.contains(track.videoId)) {
            toast("«${playlist.title}» вже містить цей трек")
            return
        }
        viewModelScope.launch {
            try {
                library.addToPlaylist(playlistId, track)
                toast("Додано до плейлиста «${playlist.title}»")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                toast(e.message ?: "Не вдалося додати трек до плейлиста")
            }
        }
    }

    fun addMultipleToPlaylist(playlistId: String, tracks: List<Track>) {
        val playlist = library.playlists.value.firstOrNull { it.id == playlistId } ?: return
        viewModelScope.launch {
            library.addMultipleToPlaylist(playlistId, tracks)
            toast("Додано до «${playlist.title}»: ${tracks.size}")
        }
    }

    fun removeFromPlaylist(playlistId: String, trackId: String) {
        viewModelScope.launch {
            try {
                library.removeFromPlaylist(playlistId, trackId)
                toast("Трек прибрано з плейлиста")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                toast(e.message ?: "Не вдалося прибрати трек")
            }
        }
    }

    fun movePlaylistTrack(playlistId: String, from: Int, to: Int) {
        viewModelScope.launch {
            library.movePlaylistTrack(playlistId, from, to)
        }
    }

    fun createPlaylist(title: String, initialTracks: List<Track> = emptyList(), onResult: (Playlist?) -> Unit) {
        val clean = title.trim()
        if (clean.isEmpty()) {
            toast("Введіть назву плейлиста")
            onResult(null)
            return
        }
        viewModelScope.launch {
            try {
                val playlist = library.createPlaylist(clean, initialTracks)
                toast("Плейлист «${clean}» створено")
                onResult(playlist)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                toast(e.message ?: "Не вдалося створити плейлист")
                onResult(null)
            }
        }
    }

    fun renamePlaylist(playlistId: String, newTitle: String, onDone: (Boolean) -> Unit = {}) {
        val clean = newTitle.trim()
        if (clean.isEmpty()) {
            toast("Введіть назву плейлиста")
            onDone(false)
            return
        }
        viewModelScope.launch {
            library.renamePlaylist(playlistId, clean)
            toast("Плейлист перейменовано")
            onDone(true)
        }
    }

    fun deletePlaylist(playlistId: String, onDone: () -> Unit = {}) {
        viewModelScope.launch {
            library.deletePlaylist(playlistId)
            toast("Плейлист видалено")
            onDone()
        }
    }

    fun importPlaylistByQuery(title: String, queryOrUrl: String, onDone: (Boolean) -> Unit) {
        val raw = queryOrUrl.trim()
        if (raw.isEmpty()) {
            toast("Введіть назву або посилання")
            onDone(false)
            return
        }
        viewModelScope.launch {
            try {
                val isPlaylistUrl = raw.contains("list=", ignoreCase = true) ||
                    raw.startsWith("PL") || raw.startsWith("VL") || raw.startsWith("OLAK")
                val (resolvedTitle, found) = if (isPlaylistUrl) {
                    app.ytm.importPlaylist(raw)
                } else {
                    raw to app.ytm.search(raw, 25)
                }
                if (found.isEmpty()) {
                    toast("Не знайдено треків для імпорту")
                    onDone(false)
                    return@launch
                }
                cacheTracks(found)
                val finalTitle = title.trim().ifEmpty { resolvedTitle.ifBlank { "Імпортований плейлист" } }
                library.importPlaylistFromTracks(finalTitle, found)
                toast("Імпортовано «$finalTitle» (${found.size} треків)")
                onDone(true)
            } catch (e: Exception) {
                toast(e.message ?: "Імпорт не вдався. Перевірте інтернет.")
                onDone(false)
            }
        }
    }
}
