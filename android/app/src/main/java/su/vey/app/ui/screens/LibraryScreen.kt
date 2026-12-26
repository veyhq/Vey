package su.vey.app.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.automirrored.rounded.PlaylistPlay
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Album
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.LibraryMusic
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.SelectAll
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import su.vey.app.data.LibrarySort
import su.vey.app.data.LocalCollection
import su.vey.app.data.Playlist
import su.vey.app.data.Track
import su.vey.app.data.toTrack
import su.vey.app.playback.PlayerUiState
import su.vey.app.ui.VeyViewModel
import su.vey.app.ui.components.AlphabetIndexRail
import su.vey.app.ui.components.Artwork
import su.vey.app.ui.components.ConfirmDeleteDialog
import su.vey.app.ui.components.EmptyState
import su.vey.app.ui.components.ErrorBanner
import su.vey.app.ui.components.ExpressiveButton
import su.vey.app.ui.components.ExpressiveFilterChip
import su.vey.app.ui.components.ExpressiveScrollableTabs
import su.vey.app.ui.components.ExpressiveButtonStyle
import su.vey.app.ui.components.ExpressiveIconButton
import su.vey.app.ui.components.ImportPlaylistDialog
import su.vey.app.ui.components.LoadingCard
import su.vey.app.ui.components.PageTitle
import su.vey.app.ui.components.RenamePlaylistDialog
import su.vey.app.ui.components.SectionHeader
import su.vey.app.ui.components.TrackListItem
import su.vey.app.ui.components.formatTrackCount

private val LibraryTabs = listOf("Треки", "Альбоми", "Виконавці", "Плейлисти", "Обране", "Пристрій")

private fun sortTracks(list: List<Track>, sort: LibrarySort): List<Track> = when (sort) {
    LibrarySort.RECENT -> list
    LibrarySort.TITLE -> list.sortedBy { it.title.lowercase() }
    LibrarySort.ARTIST -> list.sortedBy { it.artist.lowercase() }
    LibrarySort.ALBUM -> list.sortedBy { it.album.lowercase() }
    LibrarySort.DURATION -> list.sortedByDescending { it.durationSecs }
}

private fun leadingIndexChar(text: String): Char {
    val first = text.trim().firstOrNull()?.uppercaseChar() ?: return '#'
    return if (first.isLetter()) first else '#'
}

@Composable
fun LibraryScreen(
    vm: VeyViewModel,
    player: PlayerUiState,
    favoriteIds: Set<String>,
    initialTab: Int = 0,
    onInitialTabConsumed: () -> Unit = {},
    onOpenLyrics: (List<Track>, Int) -> Unit,
    onAddToPlaylist: (Track) -> Unit,
    onAddMultipleToPlaylist: (List<Track>) -> Unit,
    onCreatePlaylist: () -> Unit,
    onOpenArtist: (String) -> Unit,
    onRequestAudioPermission: () -> Unit,
    bottomInset: Dp = 0.dp,
) {
    val cs = MaterialTheme.colorScheme
    val tracks by vm.library.tracks.collectAsState()
    val favorites by vm.library.favorites.collectAsState()
    val playlists by vm.library.playlists.collectAsState()
    val localTracks by vm.library.localTracks.collectAsState()
    val localScanning by vm.library.localScanning.collectAsState()
    val albums by vm.library.albums.collectAsState()
    val artists by vm.library.artists.collectAsState()
    val loading by vm.library.loading.collectAsState()
    val loaded by vm.library.loaded.collectAsState()
    val error by vm.library.error.collectAsState()
    val hasAudioPerm by vm.hasAudioPermission.collectAsState()

    var tab by rememberSaveable { mutableStateOf(initialTab) }
    var sort by rememberSaveable { mutableStateOf(LibrarySort.RECENT) }
    var sortMenuOpen by remember { mutableStateOf(false) }
    var openPlaylistId by rememberSaveable { mutableStateOf<String?>(null) }
    var openCollection by remember { mutableStateOf<LocalCollection?>(null) }
    var showRenameDialog by remember { mutableStateOf(false) }
    var showDeleteDialog by remember { mutableStateOf(false) }
    var showImportDialog by remember { mutableStateOf(false) }

    var selectedIds by remember { mutableStateOf<Set<String>>(emptySet()) }
    val selectionMode = selectedIds.isNotEmpty()

    LaunchedEffect(initialTab) {
        if (initialTab != 0) {
            tab = initialTab
            onInitialTabConsumed()
        }
    }

    val trackItems = remember(tracks, sort) { sortTracks(tracks.map { it.toTrack() }, sort) }
    val favoriteItems = remember(favorites, sort) { sortTracks(favorites.map { it.toTrack() }, sort) }
    val deviceItems = remember(localTracks, sort) { sortTracks(localTracks, sort) }

    val openPlaylist = openPlaylistId?.let { id -> playlists.firstOrNull { it.id == id } }

    LaunchedEffect(openPlaylistId, openPlaylist, loaded) {
        if (openPlaylistId != null && openPlaylist == null && loaded) {
            openPlaylistId = null
        }
    }

    // Collection (Album / Artist) Detail View
    openCollection?.let { col ->
        BackHandler { openCollection = null }
        CollectionDetailView(
            collection = col,
            player = player,
            favoriteIds = favoriteIds,
            onBack = { openCollection = null },
            onPlayAll = { if (col.tracks.isNotEmpty()) vm.playList(col.tracks, 0) },
            onShuffle = { if (col.tracks.isNotEmpty()) vm.playShuffled(col.tracks) },
            onQueueAll = { vm.addMultipleToQueue(col.tracks) },
            onTrackClick = { idx -> vm.playList(col.tracks, idx) },
            onToggleFavorite = { vm.toggleFavorite(it) },
            onPlayNext = { vm.playNext(it) },
            onAddToQueue = { vm.addToQueue(it) },
            onAddToPlaylist = onAddToPlaylist,
            onOpenLyrics = { idx -> onOpenLyrics(col.tracks, idx) },
            onOpenArtist = onOpenArtist,
            bottomInset = bottomInset,
        )
        return
    }

    // Playlist Detail View
    if (openPlaylist != null) {
        BackHandler { openPlaylistId = null }
        val resolved = remember(openPlaylist.trackIds, tracks, favorites, localTracks) {
            openPlaylist.trackIds.mapNotNull { id ->
                localTracks.firstOrNull { it.videoId == id }
                    ?: tracks.firstOrNull { it.id == id }?.toTrack()
                    ?: favorites.firstOrNull { it.id == id }?.toTrack()
                    ?: vm.resolveTrack(id)
            }
        }
        PlaylistDetailView(
            playlist = openPlaylist,
            tracks = resolved,
            player = player,
            favoriteIds = favoriteIds,
            onBack = { openPlaylistId = null },
            onPlayAll = { if (resolved.isNotEmpty()) vm.playList(resolved, 0) },
            onShuffle = { if (resolved.isNotEmpty()) vm.playShuffled(resolved) },
            onRename = { showRenameDialog = true },
            onDelete = { showDeleteDialog = true },
            onMoveUp = { idx -> if (idx > 0) vm.movePlaylistTrack(openPlaylist.id, idx, idx - 1) },
            onMoveDown = { idx -> if (idx < resolved.lastIndex) vm.movePlaylistTrack(openPlaylist.id, idx, idx + 1) },
            onTrackClick = { idx -> vm.playList(resolved, idx) },
            onToggleFavorite = { vm.toggleFavorite(it) },
            onPlayNext = { vm.playNext(it) },
            onAddToQueue = { vm.addToQueue(it) },
            onAddToPlaylist = onAddToPlaylist,
            onOpenLyrics = { idx -> onOpenLyrics(resolved, idx) },
            onOpenArtist = onOpenArtist,
            onRemoveTrack = { t -> vm.removeFromPlaylist(openPlaylist.id, t.videoId) },
            bottomInset = bottomInset,
        )

        if (showRenameDialog) {
            RenamePlaylistDialog(
                currentTitle = openPlaylist.title,
                onDismiss = { showRenameDialog = false },
                onConfirm = { newTitle ->
                    vm.renamePlaylist(openPlaylist.id, newTitle)
                    showRenameDialog = false
                },
            )
        }
        if (showDeleteDialog) {
            ConfirmDeleteDialog(
                title = "Видалити плейлист?",
                message = "Плейлист «${openPlaylist.title}» буде видалено назавжди.",
                onDismiss = { showDeleteDialog = false },
                onConfirm = {
                    showDeleteDialog = false
                    val id = openPlaylist.id
                    openPlaylistId = null
                    vm.deletePlaylist(id)
                },
            )
        }
        return
    }

    if (selectionMode) {
        BackHandler { selectedIds = emptySet() }
    }

    val activeTrackList = when (tab) {
        0 -> trackItems
        4 -> favoriteItems
        5 -> deviceItems
        else -> emptyList()
    }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()

    val indexLetters = remember(activeTrackList, sort) {
        if (activeTrackList.size < 12) emptyList()
        else activeTrackList.map { t ->
            val key = if (sort == LibrarySort.ARTIST) t.artist else t.title
            leadingIndexChar(key)
        }.distinct()
    }

    val toggleSelect: (String) -> Unit = { id ->
        selectedIds = if (id in selectedIds) selectedIds - id else selectedIds + id
    }

    Box(modifier = Modifier.fillMaxSize()) {
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                top = 16.dp,
                bottom = (if (selectionMode) 96.dp else 28.dp) + bottomInset,
            ),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            item {
                PageTitle(
                    eyebrow = "Колекція",
                    title = "Медіатека",
                    subtitle = "Збережені треки, альбоми, плейлисти та пристрій",
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
                Spacer(Modifier.height(12.dp))
                ExpressiveScrollableTabs(
                    tabs = LibraryTabs,
                    selectedIndex = tab,
                    onSelect = { index ->
                        tab = index
                        selectedIds = emptySet()
                    },
                )
                Spacer(Modifier.height(8.dp))

                // Context action row
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (tab == 3) {
                        ExpressiveButton(
                            text = "Створити",
                            icon = Icons.Rounded.Add,
                            style = ExpressiveButtonStyle.FILLED,
                            height = 40.dp,
                            onClick = onCreatePlaylist,
                        )
                        ExpressiveButton(
                            text = "Імпорт",
                            icon = Icons.Rounded.Download,
                            style = ExpressiveButtonStyle.TONAL,
                            height = 40.dp,
                            onClick = { showImportDialog = true },
                        )
                    } else if (tab == 5) {
                        if (deviceItems.isNotEmpty()) {
                            ExpressiveButton(
                                text = "Слухати",
                                icon = Icons.Rounded.PlayArrow,
                                style = ExpressiveButtonStyle.FILLED,
                                height = 40.dp,
                                onClick = { vm.playList(deviceItems, 0) },
                            )
                            ExpressiveIconButton(
                                icon = Icons.Rounded.Shuffle,
                                contentDescription = "Перемішати",
                                onClick = { vm.playShuffled(deviceItems) },
                                size = 40.dp,
                            )
                        }
                        ExpressiveButton(
                            text = if (localScanning) "Сканування…" else "Сканувати",
                            icon = Icons.Rounded.Refresh,
                            style = if (deviceItems.isEmpty() && hasAudioPerm) ExpressiveButtonStyle.FILLED else ExpressiveButtonStyle.TONAL,
                            height = 40.dp,
                            enabled = !localScanning,
                            onClick = {
                                if (hasAudioPerm) vm.scanDeviceAudio()
                                else onRequestAudioPermission()
                            },
                        )
                    } else if (tab == 0 || tab == 4) {
                        val listToPlay = if (tab == 0) trackItems else favoriteItems
                        if (listToPlay.isNotEmpty()) {
                            ExpressiveButton(
                                text = "Слухати",
                                icon = Icons.Rounded.PlayArrow,
                                style = ExpressiveButtonStyle.FILLED,
                                height = 40.dp,
                                onClick = { vm.playList(listToPlay, 0) },
                            )
                            ExpressiveIconButton(
                                icon = Icons.Rounded.Shuffle,
                                contentDescription = "Перемішати",
                                onClick = { vm.playShuffled(listToPlay) },
                                size = 40.dp,
                            )
                        }
                        ExpressiveIconButton(
                            icon = Icons.Rounded.Refresh,
                            contentDescription = "Оновити",
                            enabled = !loading,
                            onClick = { vm.refreshLibrary() },
                            size = 40.dp,
                        )
                    } else {
                        ExpressiveButton(
                            text = "Оновити",
                            icon = Icons.Rounded.Refresh,
                            style = ExpressiveButtonStyle.TONAL,
                            height = 40.dp,
                            enabled = !loading,
                            onClick = { vm.refreshLibrary() },
                        )
                    }

                    if (tab in listOf(0, 4, 5)) {
                        Box {
                            ExpressiveButton(
                                text = sort.label,
                                style = ExpressiveButtonStyle.OUTLINED,
                                height = 40.dp,
                                onClick = { sortMenuOpen = true },
                            )
                            DropdownMenu(
                                expanded = sortMenuOpen,
                                onDismissRequest = { sortMenuOpen = false },
                                containerColor = cs.surfaceContainerHigh,
                            ) {
                                LibrarySort.entries.forEach { option ->
                                    DropdownMenuItem(
                                        text = { Text(option.label) },
                                        onClick = {
                                            sort = option
                                            sortMenuOpen = false
                                        },
                                    )
                                }
                            }
                        }
                    }
                }
                Spacer(Modifier.height(6.dp))
            }

            if (error != null && tab != 5) {
                item {
                    Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                        ErrorBanner(message = error.orEmpty(), onRetry = { vm.refreshLibrary() })
                    }
                }
            }

            if (loading && !loaded && tab !in listOf(1, 2, 5)) {
                item {
                    Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                        LoadingCard("Завантажуємо медіатеку…")
                    }
                }
                return@LazyColumn
            }

            when (tab) {
                0 -> {
                    if (trackItems.isEmpty()) {
                        item {
                            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                                EmptyState(
                                    icon = Icons.Rounded.LibraryMusic,
                                    title = "Треки з’являться тут",
                                    message = "Увімкніть будь-який трек або збережіть у плейлист.",
                                    actionLabel = "Оновити",
                                    onAction = { vm.refreshLibrary() },
                                )
                            }
                        }
                    } else {
                        item {
                            SectionHeader(
                                title = "Збережені треки",
                                trailing = formatTrackCount(trackItems.size),
                                modifier = Modifier.padding(horizontal = 20.dp, vertical = 2.dp),
                            )
                        }
                        itemsIndexed(trackItems, key = { _, t -> "tr:${t.videoId}" }) { index, track ->
                            TrackListItem(
                                track = track,
                                isActive = player.mediaId == track.videoId,
                                isPlaying = player.isPlaying,
                                isFavorite = track.videoId in favoriteIds,
                                isSelected = track.videoId in selectedIds,
                                selectionMode = selectionMode,
                                onClick = {
                                    if (selectionMode) toggleSelect(track.videoId)
                                    else vm.playList(trackItems, index)
                                },
                                onLongClick = { toggleSelect(track.videoId) },
                                onToggleFavorite = { vm.toggleFavorite(track) },
                                onPlayNext = { vm.playNext(track) },
                                onAddToQueue = { vm.addToQueue(track) },
                                onAddToPlaylist = { onAddToPlaylist(track) },
                                onOpenLyrics = { onOpenLyrics(trackItems, index) },
                                onOpenArtist = onOpenArtist,
                                modifier = Modifier.padding(start = 12.dp, end = if (indexLetters.isNotEmpty()) 26.dp else 12.dp),
                            )
                        }
                    }
                }

                1 -> {
                    if (albums.isEmpty()) {
                        item {
                            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                                EmptyState(
                                    icon = Icons.Rounded.Album,
                                    title = "Альбомів ще немає",
                                    message = "Проскануйте пристрій або прослухайте треки, щоб згрупувати їх за альбомами.",
                                )
                            }
                        }
                    } else {
                        items(albums, key = { "alb:${it.key}" }) { col ->
                            CollectionRowCard(
                                col = col,
                                icon = Icons.Rounded.Album,
                                onPlay = if (col.tracks.isNotEmpty()) ({ vm.playList(col.tracks, 0) }) else null,
                                onClick = { openCollection = col },
                            )
                        }
                    }
                }

                2 -> {
                    if (artists.isEmpty()) {
                        item {
                            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                                EmptyState(
                                    icon = Icons.Rounded.Person,
                                    title = "Виконавців ще немає",
                                    message = "Додайте або проскануйте музику, щоб побачити список виконавців.",
                                )
                            }
                        }
                    } else {
                        items(artists, key = { "art:${it.key}" }) { col ->
                            CollectionRowCard(
                                col = col,
                                icon = Icons.Rounded.Person,
                                circular = true,
                                onPlay = if (col.tracks.isNotEmpty()) ({ vm.playList(col.tracks, 0) }) else null,
                                onClick = { openCollection = col },
                            )
                        }
                    }
                }

                3 -> {
                    if (playlists.isEmpty()) {
                        item {
                            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                                EmptyState(
                                    icon = Icons.AutoMirrored.Rounded.PlaylistPlay,
                                    title = "Плейлистів ще немає",
                                    message = "Створіть власну добірку або імпортуйте треки.",
                                    actionLabel = "Створити плейлист",
                                    onAction = onCreatePlaylist,
                                )
                            }
                        }
                    } else {
                        item {
                            SectionHeader(
                                title = "Плейлисти",
                                trailing = "${playlists.size}",
                                modifier = Modifier.padding(horizontal = 20.dp, vertical = 2.dp),
                            )
                        }
                        items(playlists, key = { it.id }) { playlist ->
                            val resolvedPlaylistTracks = remember(playlist.trackIds, tracks, favorites, localTracks) {
                                playlist.trackIds.mapNotNull { id ->
                                    localTracks.firstOrNull { it.videoId == id }
                                        ?: tracks.firstOrNull { it.id == id }?.toTrack()
                                        ?: favorites.firstOrNull { it.id == id }?.toTrack()
                                        ?: vm.resolveTrack(id)
                                }
                            }
                            PlaylistCard(
                                playlist = playlist,
                                onPlay = if (resolvedPlaylistTracks.isNotEmpty()) ({ vm.playList(resolvedPlaylistTracks, 0) }) else null,
                                onClick = { openPlaylistId = playlist.id },
                            )
                        }
                    }
                }

                4 -> {
                    if (favoriteItems.isEmpty()) {
                        item {
                            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                                EmptyState(
                                    icon = Icons.Rounded.Favorite,
                                    title = "Обране порожнє",
                                    message = "Натискайте на сердечко біля треку, щоб додати його сюди.",
                                )
                            }
                        }
                    } else {
                        item {
                            SectionHeader(
                                title = "Обране",
                                trailing = formatTrackCount(favoriteItems.size),
                                modifier = Modifier.padding(horizontal = 20.dp, vertical = 2.dp),
                            )
                        }
                        itemsIndexed(favoriteItems, key = { _, t -> "fav:${t.videoId}" }) { index, track ->
                            TrackListItem(
                                track = track,
                                isActive = player.mediaId == track.videoId,
                                isPlaying = player.isPlaying,
                                isFavorite = track.videoId in favoriteIds,
                                isSelected = track.videoId in selectedIds,
                                selectionMode = selectionMode,
                                onClick = {
                                    if (selectionMode) toggleSelect(track.videoId)
                                    else vm.playList(favoriteItems, index)
                                },
                                onLongClick = { toggleSelect(track.videoId) },
                                onToggleFavorite = { vm.toggleFavorite(track) },
                                onPlayNext = { vm.playNext(track) },
                                onAddToQueue = { vm.addToQueue(track) },
                                onAddToPlaylist = { onAddToPlaylist(track) },
                                onOpenLyrics = { onOpenLyrics(favoriteItems, index) },
                                onOpenArtist = onOpenArtist,
                                modifier = Modifier.padding(start = 12.dp, end = if (indexLetters.isNotEmpty()) 26.dp else 12.dp),
                            )
                        }
                    }
                }

                5 -> {
                    if (!hasAudioPerm) {
                        item {
                            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                                EmptyState(
                                    icon = Icons.Rounded.Smartphone,
                                    title = "Доступ до аудіофайлів",
                                    message = "Надайте дозвіл на читання музики на пристрої, щоб слухати локальні файли офлайн.",
                                    actionLabel = "Надати доступ",
                                    onAction = onRequestAudioPermission,
                                )
                            }
                        }
                    } else if (localScanning && deviceItems.isEmpty()) {
                        item {
                            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                                LoadingCard("Скануємо аудіофайли на пристрої…")
                            }
                        }
                    } else if (deviceItems.isEmpty()) {
                        item {
                            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                                EmptyState(
                                    icon = Icons.Rounded.Smartphone,
                                    title = "Файлів не знайдено",
                                    message = "Додайте музику в пам’ять пристрою та натисніть «Сканувати».",
                                    actionLabel = "Сканувати знову",
                                    onAction = { vm.scanDeviceAudio() },
                                )
                            }
                        }
                    } else {
                        item {
                            SectionHeader(
                                title = "Музика на пристрої",
                                trailing = formatTrackCount(deviceItems.size),
                                modifier = Modifier.padding(horizontal = 20.dp, vertical = 2.dp),
                            )
                        }
                        itemsIndexed(deviceItems, key = { _, t -> "dev:${t.videoId}" }) { index, track ->
                            TrackListItem(
                                track = track,
                                isActive = player.mediaId == track.videoId,
                                isPlaying = player.isPlaying,
                                isFavorite = track.videoId in favoriteIds,
                                isSelected = track.videoId in selectedIds,
                                selectionMode = selectionMode,
                                onClick = {
                                    if (selectionMode) toggleSelect(track.videoId)
                                    else vm.playList(deviceItems, index)
                                },
                                onLongClick = { toggleSelect(track.videoId) },
                                onToggleFavorite = { vm.toggleFavorite(track) },
                                onPlayNext = { vm.playNext(track) },
                                onAddToQueue = { vm.addToQueue(track) },
                                onAddToPlaylist = { onAddToPlaylist(track) },
                                onOpenLyrics = { onOpenLyrics(deviceItems, index) },
                                onOpenArtist = onOpenArtist,
                                modifier = Modifier.padding(start = 12.dp, end = if (indexLetters.isNotEmpty()) 26.dp else 12.dp),
                            )
                        }
                    }
                }
            }
        }

        // A-Z / А-Я Fast Scroll Rail
        if (indexLetters.isNotEmpty() && !selectionMode) {
            AlphabetIndexRail(
                letters = indexLetters,
                onSelectLetter = { ch ->
                    val targetIdx = activeTrackList.indexOfFirst { t ->
                        val key = if (sort == LibrarySort.ARTIST) t.artist else t.title
                        leadingIndexChar(key) == ch
                    }
                    if (targetIdx >= 0) {
                        scope.launch { listState.animateScrollToItem((targetIdx + 2).coerceAtLeast(0)) }
                    }
                },
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .padding(end = 4.dp),
            )
        }

        // Floating Multi-Select Action Toolbar
        AnimatedVisibility(
            visible = selectionMode,
            enter = slideInVertically { it } + fadeIn(),
            exit = slideOutVertically { it } + fadeOut(),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .padding(start = 12.dp, end = 12.dp, top = 12.dp, bottom = 12.dp + bottomInset),
        ) {
            val selectedTracks = activeTrackList.filter { it.videoId in selectedIds }
            Surface(
                color = cs.primaryContainer,
                contentColor = cs.onPrimaryContainer,
                shape = RoundedCornerShape(24.dp),
                tonalElevation = 6.dp,
                shadowElevation = 8.dp,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = { selectedIds = emptySet() }) {
                        Icon(Icons.Rounded.Close, contentDescription = "Закрити")
                    }
                    Text(
                        text = "${selectedTracks.size}",
                        style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(onClick = {
                        selectedIds = if (selectedIds.size == activeTrackList.size) emptySet()
                        else activeTrackList.map { it.videoId }.toSet()
                    }) {
                        Icon(Icons.Rounded.SelectAll, contentDescription = "Вибрати все")
                    }
                    IconButton(onClick = {
                        vm.playList(selectedTracks, 0)
                        selectedIds = emptySet()
                    }) {
                        Icon(Icons.Rounded.PlayArrow, contentDescription = "Відтворити")
                    }
                    IconButton(onClick = {
                        vm.playMultipleNext(selectedTracks)
                        selectedIds = emptySet()
                    }) {
                        Icon(Icons.AutoMirrored.Rounded.PlaylistPlay, contentDescription = "Наступними")
                    }
                    IconButton(onClick = {
                        vm.addMultipleToQueue(selectedTracks)
                        selectedIds = emptySet()
                    }) {
                        Icon(Icons.AutoMirrored.Rounded.QueueMusic, contentDescription = "У чергу")
                    }
                    IconButton(onClick = {
                        vm.favoriteMultiple(selectedTracks)
                        selectedIds = emptySet()
                    }) {
                        Icon(Icons.Rounded.Favorite, contentDescription = "В обране")
                    }
                    IconButton(onClick = {
                        onAddMultipleToPlaylist(selectedTracks)
                        selectedIds = emptySet()
                    }) {
                        Icon(Icons.AutoMirrored.Rounded.PlaylistAdd, contentDescription = "У плейлист")
                    }
                }
            }
        }
    }

    if (showImportDialog) {
        ImportPlaylistDialog(
            onDismiss = { showImportDialog = false },
            onImport = { title, query, done ->
                vm.importPlaylistByQuery(title, query, done)
            },
        )
    }
}

@Composable
private fun PlaylistCard(
    playlist: Playlist,
    onPlay: (() -> Unit)? = null,
    onClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 2.dp)
            .clip(RoundedCornerShape(20.dp))
            .background(cs.surfaceContainer)
            .clickable(onClick = onClick)
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(54.dp)
                .clip(RoundedCornerShape(14.dp))
                .background(
                    Brush.linearGradient(listOf(cs.primaryContainer, cs.secondaryContainer)),
                ),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.PlaylistPlay,
                contentDescription = null,
                tint = cs.onPrimaryContainer,
                modifier = Modifier.size(28.dp),
            )
        }
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = playlist.title,
                color = cs.onSurface,
                style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.SemiBold),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = formatTrackCount(playlist.trackIds.size),
                color = cs.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
            )
        }
        if (onPlay != null) {
            ExpressiveIconButton(
                icon = Icons.Rounded.PlayArrow,
                contentDescription = "Відтворити ${playlist.title}",
                onClick = onPlay,
                size = 38.dp,
                containerColor = cs.primaryContainer,
                tint = cs.onPrimaryContainer,
            )
            Spacer(Modifier.width(6.dp))
        }
        Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = cs.onSurfaceVariant)
    }
}

@Composable
private fun CollectionRowCard(
    col: LocalCollection,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    circular: Boolean = false,
    onPlay: (() -> Unit)? = null,
    onClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 2.dp)
            .clip(RoundedCornerShape(20.dp))
            .background(cs.surfaceContainer)
            .clickable(onClick = onClick)
            .padding(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(url = col.artworkUrl, size = 54.dp, corner = 14.dp, circular = circular)
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = col.title,
                color = cs.onSurface,
                style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.SemiBold),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = col.subtitle,
                color = cs.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (onPlay != null) {
            ExpressiveIconButton(
                icon = Icons.Rounded.PlayArrow,
                contentDescription = "Відтворити ${col.title}",
                onClick = onPlay,
                size = 38.dp,
                containerColor = cs.primaryContainer,
                tint = cs.onPrimaryContainer,
            )
            Spacer(Modifier.width(6.dp))
        } else {
            Icon(icon, contentDescription = null, tint = cs.onSurfaceVariant.copy(alpha = 0.6f), modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(4.dp))
        }
        Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = cs.onSurfaceVariant)
    }
}

@Composable
private fun PlaylistDetailView(
    playlist: Playlist,
    tracks: List<Track>,
    player: PlayerUiState,
    favoriteIds: Set<String>,
    onBack: () -> Unit,
    onPlayAll: () -> Unit,
    onShuffle: () -> Unit,
    onRename: () -> Unit,
    onDelete: () -> Unit,
    onMoveUp: (Int) -> Unit,
    onMoveDown: (Int) -> Unit,
    onTrackClick: (Int) -> Unit,
    onToggleFavorite: (Track) -> Unit,
    onPlayNext: (Track) -> Unit,
    onAddToQueue: (Track) -> Unit,
    onAddToPlaylist: (Track) -> Unit,
    onOpenLyrics: (Int) -> Unit,
    onOpenArtist: (String) -> Unit,
    onRemoveTrack: (Track) -> Unit,
    bottomInset: Dp = 0.dp,
) {
    val cs = MaterialTheme.colorScheme
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(cs.background)
            .padding(top = 12.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ExpressiveIconButton(
                icon = Icons.AutoMirrored.Rounded.ArrowBack,
                contentDescription = "Назад",
                onClick = onBack,
            )
            Spacer(Modifier.weight(1f))
            ExpressiveIconButton(
                icon = Icons.Rounded.Edit,
                contentDescription = "Перейменувати",
                onClick = onRename,
            )
            Spacer(Modifier.width(8.dp))
            ExpressiveIconButton(
                icon = Icons.Rounded.Delete,
                contentDescription = "Видалити",
                tint = cs.error,
                onClick = onDelete,
            )
        }
        Spacer(Modifier.height(10.dp))
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Artwork(
                url = tracks.firstOrNull { it.thumbnailUrl.isNotBlank() }?.thumbnailUrl,
                size = 80.dp,
                corner = 20.dp,
            )
            Spacer(Modifier.width(14.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text("ПЛЕЙЛИСТ", style = MaterialTheme.typography.labelSmall, color = cs.primary)
                Text(
                    text = playlist.title,
                    style = MaterialTheme.typography.headlineSmall,
                    color = cs.onBackground,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = formatTrackCount(playlist.trackIds.size),
                    style = MaterialTheme.typography.bodySmall,
                    color = cs.onSurfaceVariant,
                )
            }
        }
        Spacer(Modifier.height(14.dp))
        Row(
            modifier = Modifier.padding(horizontal = 20.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ExpressiveButton(
                text = "Увімкнути все",
                icon = Icons.Rounded.PlayArrow,
                style = ExpressiveButtonStyle.FILLED,
                enabled = tracks.isNotEmpty(),
                onClick = onPlayAll,
            )
            ExpressiveButton(
                text = "Перемішати",
                icon = Icons.Rounded.Shuffle,
                style = ExpressiveButtonStyle.TONAL,
                enabled = tracks.isNotEmpty(),
                onClick = onShuffle,
            )
        }
        Spacer(Modifier.height(12.dp))

        if (tracks.isEmpty()) {
            Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                EmptyState(
                    icon = Icons.AutoMirrored.Rounded.PlaylistPlay,
                    title = "Плейлист порожній",
                    message = "Додавайте треки через меню треку → «Додати до плейлиста».",
                )
            }
        } else {
            LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f),
                contentPadding = PaddingValues(
                    start = 12.dp,
                    end = 12.dp,
                    top = 4.dp,
                    bottom = 4.dp + bottomInset,
                ),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                itemsIndexed(tracks, key = { idx, t -> "$idx:${t.videoId}" }) { index, track ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        TrackListItem(
                            track = track,
                            isActive = player.mediaId == track.videoId,
                            isPlaying = player.isPlaying,
                            isFavorite = track.videoId in favoriteIds,
                            onClick = { onTrackClick(index) },
                            onToggleFavorite = { onToggleFavorite(track) },
                            onPlayNext = { onPlayNext(track) },
                            onAddToQueue = { onAddToQueue(track) },
                            onAddToPlaylist = { onAddToPlaylist(track) },
                            onOpenLyrics = { onOpenLyrics(index) },
                            onOpenArtist = onOpenArtist,
                            onRemove = { onRemoveTrack(track) },
                            removeLabel = "Прибрати з плейлиста",
                            modifier = Modifier.weight(1f),
                        )
                        if (tracks.size > 1) {
                            Column {
                                IconButton(
                                    onClick = { onMoveUp(index) },
                                    enabled = index > 0,
                                    modifier = Modifier.size(28.dp),
                                ) {
                                    Icon(Icons.Rounded.ArrowUpward, null, modifier = Modifier.size(16.dp))
                                }
                                IconButton(
                                    onClick = { onMoveDown(index) },
                                    enabled = index < tracks.lastIndex,
                                    modifier = Modifier.size(28.dp),
                                ) {
                                    Icon(Icons.Rounded.ArrowDownward, null, modifier = Modifier.size(16.dp))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun CollectionDetailView(
    collection: LocalCollection,
    player: PlayerUiState,
    favoriteIds: Set<String>,
    onBack: () -> Unit,
    onPlayAll: () -> Unit,
    onShuffle: () -> Unit,
    onQueueAll: () -> Unit,
    onTrackClick: (Int) -> Unit,
    onToggleFavorite: (Track) -> Unit,
    onPlayNext: (Track) -> Unit,
    onAddToQueue: (Track) -> Unit,
    onAddToPlaylist: (Track) -> Unit,
    onOpenLyrics: (Int) -> Unit,
    onOpenArtist: (String) -> Unit,
    bottomInset: Dp = 0.dp,
) {
    val cs = MaterialTheme.colorScheme
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(cs.background)
            .padding(top = 12.dp),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .clip(RoundedCornerShape(28.dp))
                .background(
                    Brush.verticalGradient(listOf(cs.primaryContainer.copy(alpha = 0.7f), cs.surfaceContainer)),
                )
                .padding(16.dp),
        ) {
            Column {
                ExpressiveIconButton(
                    icon = Icons.AutoMirrored.Rounded.ArrowBack,
                    contentDescription = "Назад",
                    onClick = onBack,
                )
                Spacer(Modifier.height(12.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Artwork(
                        url = collection.artworkUrl,
                        size = 86.dp,
                        corner = 20.dp,
                        circular = collection.kind == "artist",
                    )
                    Spacer(Modifier.width(14.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = if (collection.kind == "album") "АЛЬБОМ" else "ВИКОНАВЕЦЬ",
                            style = MaterialTheme.typography.labelSmall,
                            color = cs.primary,
                        )
                        Text(
                            text = collection.title,
                            style = MaterialTheme.typography.headlineSmall,
                            color = cs.onSurface,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = "${collection.subtitle} · ${formatTrackCount(collection.tracks.size)}",
                            style = MaterialTheme.typography.bodySmall,
                            color = cs.onSurfaceVariant,
                        )
                    }
                }
                Spacer(Modifier.height(14.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ExpressiveButton(
                        text = "Слухати",
                        icon = Icons.Rounded.PlayArrow,
                        style = ExpressiveButtonStyle.FILLED,
                        height = 40.dp,
                        onClick = onPlayAll,
                    )
                    ExpressiveButton(
                        text = "Перемішати",
                        icon = Icons.Rounded.Shuffle,
                        style = ExpressiveButtonStyle.TONAL,
                        height = 40.dp,
                        onClick = onShuffle,
                    )
                    ExpressiveIconButton(
                        icon = Icons.AutoMirrored.Rounded.QueueMusic,
                        contentDescription = "У чергу",
                        onClick = onQueueAll,
                        size = 40.dp,
                    )
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f),
            contentPadding = PaddingValues(
                start = 12.dp,
                end = 12.dp,
                top = 4.dp,
                bottom = 4.dp + bottomInset,
            ),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            itemsIndexed(collection.tracks, key = { idx, t -> "$idx:${t.videoId}" }) { index, track ->
                TrackListItem(
                    track = track,
                    isActive = player.mediaId == track.videoId,
                    isPlaying = player.isPlaying,
                    isFavorite = track.videoId in favoriteIds,
                    onClick = { onTrackClick(index) },
                    onToggleFavorite = { onToggleFavorite(track) },
                    onPlayNext = { onPlayNext(track) },
                    onAddToQueue = { onAddToQueue(track) },
                    onAddToPlaylist = { onAddToPlaylist(track) },
                    onOpenLyrics = { onOpenLyrics(index) },
                    onOpenArtist = onOpenArtist,
                )
            }
        }
    }
}
