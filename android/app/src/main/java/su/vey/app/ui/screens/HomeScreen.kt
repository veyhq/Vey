package su.vey.app.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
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
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowForwardIos
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material.icons.rounded.WifiOff
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import coil.request.ImageRequest
import su.vey.app.data.HomeItem
import su.vey.app.data.HomeShelf
import su.vey.app.data.Track
import su.vey.app.data.toTrack
import su.vey.app.playback.PlayerUiState
import su.vey.app.ui.VeyViewModel
import su.vey.app.ui.components.Artwork
import su.vey.app.ui.components.EmptyState
import su.vey.app.ui.components.ErrorBanner
import su.vey.app.ui.components.ExpressiveButton
import su.vey.app.ui.components.ExpressiveButtonStyle
import su.vey.app.ui.components.ExpressiveCard
import su.vey.app.ui.components.ExpressiveCardStyle
import su.vey.app.ui.components.ExpressiveCarousel
import su.vey.app.ui.components.ExpressiveFilterChip
import su.vey.app.ui.components.ExpressiveIconButton
import su.vey.app.ui.components.LoadingCard
import su.vey.app.ui.components.SectionHeader
import su.vey.app.ui.components.TrackListItem
import su.vey.app.ui.components.formatTrackCount
import su.vey.app.ui.theme.VeyMotion
import su.vey.app.ui.theme.isReducedMotion

private val MoodChips = listOf("Усі", "Для вас", "Зосередження", "Відпочинок", "Енергія", "Вечірка", "Пристрій")

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun HomeScreen(
    vm: VeyViewModel,
    player: PlayerUiState,
    favoriteIds: Set<String>,
    onOpenLyrics: (List<Track>, Int) -> Unit,
    onAddToPlaylist: (Track) -> Unit,
    onOpenSearch: () -> Unit,
    onOpenSettings: () -> Unit,
    onOpenDeviceLibrary: () -> Unit,
    onOpenFavorites: () -> Unit,
    onOpenArtist: (String) -> Unit,
    onRequestAudioPermission: () -> Unit,
    bottomInset: Dp = 0.dp,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val state by vm.home.collectAsState()
    val localTracks by vm.library.localTracks.collectAsState()
    val history by vm.library.history.collectAsState()
    val favorites by vm.library.favorites.collectAsState()
    val hasAudioPerm by vm.hasAudioPermission.collectAsState()
    var selectedChip by rememberSaveable { mutableStateOf("Усі") }

    val filteredShelves = remember(state.shelves, selectedChip) {
        when (selectedChip) {
            "Усі", "Для вас" -> state.shelves
            "Пристрій" -> emptyList()
            else -> state.shelves.filter {
                it.title.contains(selectedChip, ignoreCase = true) ||
                    it.subtitle.contains(selectedChip, ignoreCase = true)
            }.ifEmpty { state.shelves }
        }
    }

    // Speed dial candidate pool matching Metrolist home layout
    val speedDialPool = remember(history, favorites, state.tracks, localTracks) {
        val pool = ArrayList<Track>()
        // Favorited tracks
        favorites.map { it.toTrack() }.forEach { if (it !in pool) pool.add(it) }
        // Recent history
        history.forEach { if (it !in pool) pool.add(it) }
        // Recommended tracks
        state.tracks.forEach { if (it !in pool) pool.add(it) }
        // Local tracks
        localTracks.forEach { if (it !in pool) pool.add(it) }
        pool.distinctBy { it.videoId }
    }

    val speedDialPages = remember(speedDialPool) {
        // Up to 3 pages of 9 items (3x3 grid) like Metrolist
        speedDialPool.chunked(9).take(3)
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 16.dp, bottom = 28.dp + bottomInset),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        // Metrolist-style Top Header Bar: Title + History + Settings + Avatar
        item {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Головна",
                    color = cs.onBackground,
                    style = MaterialTheme.typography.headlineLarge.copy(fontWeight = FontWeight.Bold),
                    modifier = Modifier.weight(1f),
                )
                if (history.isNotEmpty()) {
                    ExpressiveIconButton(
                        icon = Icons.Rounded.History,
                        contentDescription = "Історія",
                        onClick = {
                            if (history.isNotEmpty()) vm.playList(history, 0)
                        },
                        size = 40.dp,
                    )
                    Spacer(Modifier.width(8.dp))
                }
                ExpressiveIconButton(
                    icon = Icons.Rounded.Settings,
                    contentDescription = "Налаштування",
                    onClick = onOpenSettings,
                    size = 40.dp,
                )
                Spacer(Modifier.width(8.dp))
                Box(
                    modifier = Modifier
                        .size(38.dp)
                        .clip(CircleShape)
                        .background(Color.White)
                        .border(1.dp, cs.outlineVariant.copy(alpha = 0.7f), CircleShape)
                        .clickable(onClick = onOpenSettings)
                        .padding(3.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    androidx.compose.foundation.Image(
                        painter = androidx.compose.ui.res.painterResource(su.vey.app.R.drawable.vey_logo),
                        contentDescription = "Vey",
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
        }

        // Mood / Filter Chips
        item {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 20.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(MoodChips) { chip ->
                    val selected = chip == selectedChip
                    ExpressiveFilterChip(
                        selected = selected,
                        onClick = {
                            if (chip == "Пристрій") {
                                onOpenDeviceLibrary()
                            } else {
                                selectedChip = chip
                            }
                        },
                        label = chip,
                    )
                }
            }
        }

        // Metrolist "Speed dial" 3x3 Tile Grid with Page Indicator Dots
        if (speedDialPool.isNotEmpty()) {
            item {
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 20.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = "Швидкий набір",
                            style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                            color = cs.onBackground,
                        )
                        Box(
                            modifier = Modifier
                                .size(34.dp)
                                .clip(CircleShape)
                                .background(cs.primaryContainer)
                                .clickable {
                                    if (speedDialPool.isNotEmpty()) vm.playShuffled(speedDialPool)
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.ArrowForwardIos,
                                contentDescription = "Відтворити все",
                                tint = cs.onPrimaryContainer,
                                modifier = Modifier.size(14.dp),
                            )
                        }
                    }

                    val pagerState = rememberPagerState(pageCount = { speedDialPages.size })
                    HorizontalPager(
                        state = pagerState,
                        contentPadding = PaddingValues(horizontal = 20.dp),
                        pageSpacing = 12.dp,
                        modifier = Modifier.fillMaxWidth(),
                    ) { pageIdx ->
                        val pageTracks = speedDialPages[pageIdx]
                        Column(
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            pageTracks.chunked(3).forEach { rowTracks ->
                                Row(
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    modifier = Modifier.fillMaxWidth(),
                                ) {
                                    rowTracks.forEach { track ->
                                        SpeedDialTile(
                                            track = track,
                                            isLikedSongs = (pageIdx == 0 && track == pageTracks.firstOrNull() && favorites.isNotEmpty()),
                                            onClick = {
                                                if (pageIdx == 0 && track == pageTracks.firstOrNull() && favorites.isNotEmpty()) {
                                                    onOpenFavorites()
                                                } else {
                                                    val idx = speedDialPool.indexOf(track).coerceAtLeast(0)
                                                    vm.playList(speedDialPool, idx)
                                                }
                                            },
                                            modifier = Modifier.weight(1f),
                                        )
                                    }
                                    // Fill empty slots in row if less than 3
                                    repeat(3 - rowTracks.size) {
                                        Spacer(Modifier.weight(1f))
                                    }
                                }
                            }
                        }
                    }

                    // 3 Page Dots indicator (Metrolist style) with spring size & color morph
                    if (speedDialPages.size > 1) {
                        Row(
                            horizontalArrangement = Arrangement.Center,
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(top = 4.dp),
                        ) {
                            repeat(speedDialPages.size) { page ->
                                val active = pagerState.currentPage == page
                                val dotSize by animateDpAsState(
                                    targetValue = if (active) 7.dp else 4.dp,
                                    animationSpec = VeyMotion.fastSpatial(reduced),
                                    label = "speedDialDotSize$page",
                                )
                                val dotColor by animateColorAsState(
                                    targetValue = if (active) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.35f),
                                    animationSpec = VeyMotion.fastEffects(reduced),
                                    label = "speedDialDotColor$page",
                                )
                                Box(
                                    modifier = Modifier
                                        .padding(horizontal = 3.dp)
                                        .size(dotSize)
                                        .clip(CircleShape)
                                        .background(dotColor),
                                )
                            }
                        }
                    }
                }
            }
        }

        // Offline error banner (never hides local music!)
        if (state.error != null) {
            item {
                Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                    ErrorBanner(
                        message = if (localTracks.isNotEmpty()) {
                            "Немає інтернету — доступна музика з пристрою."
                        } else {
                            state.error.orEmpty()
                        },
                        onRetry = { vm.loadHome() },
                    )
                }
            }
        }

        // Local Device Music quick shelf or CTA
        if (localTracks.isNotEmpty()) {
            item {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    SectionHeader(
                        title = "На пристрої",
                        trailing = "Усі (${localTracks.size})",
                        onAction = onOpenDeviceLibrary,
                        modifier = Modifier.padding(horizontal = 20.dp),
                    )
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 20.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        itemsIndexed(localTracks.take(12), key = { _, t -> t.videoId }) { index, track ->
                            SquareMediaCard(
                                title = track.title,
                                subtitle = track.artist,
                                artworkUrl = track.thumbnailUrl,
                                isLocal = true,
                                onClick = { vm.playList(localTracks, index) },
                            )
                        }
                    }
                }
            }
        } else if (!hasAudioPerm) {
            item {
                ExpressiveCard(
                    onClick = onRequestAudioPermission,
                    style = ExpressiveCardStyle.FILLED,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(44.dp)
                                .clip(RoundedCornerShape(12.dp))
                                .background(cs.primary),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(Icons.Rounded.Smartphone, contentDescription = null, tint = cs.onPrimary)
                        }
                        Spacer(Modifier.width(12.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Слухайте музику з пристрою",
                                color = cs.onSurface,
                                style = MaterialTheme.typography.titleMedium,
                            )
                            Text(
                                text = "Працює повністю офлайн без інтернету",
                                color = cs.onSurfaceVariant,
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        ExpressiveButton(
                            text = "Доступ",
                            onClick = onRequestAudioPermission,
                            style = ExpressiveButtonStyle.FILLED,
                            height = 40.dp,
                        )
                    }
                }
            }
        }

        // Remote Home Catalog Shelves (Quick picks, albums, carousels)
        when {
            state.loading && state.tracks.isEmpty() -> item {
                Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                    LoadingCard("Завантажуємо рекомендації…")
                }
            }

            state.error != null && state.tracks.isEmpty() && localTracks.isEmpty() && history.isEmpty() -> item {
                Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                    EmptyState(
                        icon = Icons.Rounded.WifiOff,
                        title = "Немає інтернету",
                        message = state.error.orEmpty(),
                        actionLabel = "Спробувати ще",
                        onAction = { vm.loadHome() },
                    )
                }
            }

            filteredShelves.isNotEmpty() -> {
                filteredShelves.forEach { shelf ->
                    if (shelf.items.isEmpty()) return@forEach
                    val shelfTracks = shelf.items.map { it.toTrack() }.filter { it.videoId.isNotBlank() }

                    val isVerticalSongShelf =
                        shelfTracks.isNotEmpty() && (
                            shelf.kind.equals("quick_picks", ignoreCase = true) ||
                                shelf.kind.equals("songs", ignoreCase = true) ||
                                (shelf.kind.equals("song", ignoreCase = true) &&
                                    (shelf.key.contains("quick", ignoreCase = true) || shelfTracks.size <= 6))
                            )

                    if (isVerticalSongShelf) {
                        item(key = "hdr:${shelf.key}") {
                            SectionHeader(
                                title = shelf.title,
                                trailing = "Слухати все",
                                onAction = { vm.playList(shelfTracks, 0) },
                                modifier = Modifier.padding(horizontal = 20.dp),
                            )
                        }
                        itemsIndexed(
                            items = shelfTracks.take(10),
                            key = { idx, track -> "${shelf.key}:$idx:${track.videoId}" },
                        ) { index, track ->
                            TrackListItem(
                                track = track,
                                isActive = player.mediaId == track.videoId,
                                isPlaying = player.isPlaying,
                                isFavorite = track.videoId in favoriteIds,
                                onClick = { vm.playList(shelfTracks, index) },
                                onToggleFavorite = { vm.toggleFavorite(track) },
                                onPlayNext = { vm.playNext(track) },
                                onAddToQueue = { vm.addToQueue(track) },
                                onAddToPlaylist = { onAddToPlaylist(track) },
                                onOpenLyrics = { onOpenLyrics(shelfTracks, index) },
                                onOpenArtist = onOpenArtist,
                                modifier = Modifier
                                    .animateItem()
                                    .padding(horizontal = 12.dp),
                            )
                        }
                    } else {
                        val isSongCarousel = shelfTracks.isNotEmpty() && (
                            shelf.kind.equals("song", ignoreCase = true) ||
                                shelf.items.any { it.kind.equals("song", ignoreCase = true) }
                            )
                        item(key = "row:${shelf.key}") {
                            ShelfCarousel(
                                shelf = shelf,
                                onPlayItem = { idx ->
                                    val clicked = shelf.items[idx]
                                    if (clicked.videoId.isBlank() && clicked.browseId.isNotBlank()) {
                                        if (clicked.browseId.startsWith("UC")) {
                                            onOpenArtist(clicked.browseId)
                                        } else {
                                            vm.openCollection(clicked.browseId, clicked.title)
                                        }
                                    } else {
                                        val trackIdx = shelfTracks.indexOfFirst { it.videoId == clicked.videoId }
                                        if (trackIdx >= 0) vm.playList(shelfTracks, trackIdx)
                                    }
                                },
                                onPlayAll = if (isSongCarousel) ({ vm.playList(shelfTracks, 0) }) else null,
                                onOpenArtist = onOpenArtist,
                            )
                        }
                    }
                }
            }

            state.loaded && state.tracks.isEmpty() && localTracks.isEmpty() -> item {
                Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                    EmptyState(
                        icon = Icons.Rounded.MusicNote,
                        title = "Добірка порожня",
                        message = "Спробуйте оновити або знайдіть треки через пошук.",
                        actionLabel = "Оновити",
                        onAction = { vm.loadHome() },
                    )
                }
            }
        }
    }
}

/**
 * Metrolist 3x3 Speed Dial card:
 * - Rounded square artwork (16dp)
 * - Bottom gradient scrim with title + favorite icon overlay
 */
@Composable
private fun rememberPressScale(
    interaction: MutableInteractionSource,
    pressedScale: Float = 0.96f,
): Float {
    val reduced = isReducedMotion
    val pressed by interaction.collectIsPressedAsState()
    return animateFloatAsState(
        targetValue = if (pressed) pressedScale else 1f,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "pressScale",
    ).value
}

@Composable
private fun SpeedDialTile(
    track: Track,
    isLikedSongs: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(28.dp)
    val interaction = remember { MutableInteractionSource() }
    val scale = rememberPressScale(interaction)

    if (isLikedSongs) {
        Box(
            modifier = modifier
                .aspectRatio(1f)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .clip(shape)
                .background(
                    Brush.verticalGradient(
                        listOf(Color(0xFFE91E63), Color(0xFF880E4F)),
                    ),
                )
                .clickable(
                    interactionSource = interaction,
                    indication = ripple(color = Color.White.copy(alpha = 0.24f)),
                    onClick = onClick,
                ),
        ) {
            Icon(
                imageVector = Icons.Rounded.Favorite,
                contentDescription = null,
                tint = Color.White,
                modifier = Modifier
                    .size(34.dp)
                    .align(Alignment.Center),
            )
            Text(
                text = "Улюблені",
                color = Color.White,
                style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Bold, fontSize = 11.sp),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(horizontal = 8.dp, vertical = 6.dp),
            )
        }
    } else {
        Box(
            modifier = modifier
                .aspectRatio(1f)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .clip(shape)
                .background(cs.surfaceContainerHigh)
                .clickable(
                    interactionSource = interaction,
                    indication = ripple(color = cs.primary.copy(alpha = 0.18f)),
                    onClick = onClick,
                ),
        ) {
            Artwork(
                url = track.thumbnailUrl,
                size = 140.dp,
                corner = 28.dp,
                modifier = Modifier.fillMaxSize(),
            )
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            0.4f to Color.Transparent,
                            1.0f to Color.Black.copy(alpha = 0.82f),
                        ),
                    ),
            )
            Text(
                text = track.title.ifBlank { "Без назви" },
                color = Color.White,
                style = MaterialTheme.typography.labelSmall.copy(
                    fontWeight = FontWeight.Bold,
                    fontSize = 11.sp,
                    lineHeight = 13.sp,
                ),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(horizontal = 7.dp, vertical = 6.dp),
            )
        }
    }
}

@Composable
private fun ShelfCarousel(
    shelf: HomeShelf,
    onPlayItem: (Int) -> Unit,
    onPlayAll: (() -> Unit)? = null,
    onOpenArtist: (String) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        SectionHeader(
            title = shelf.title,
            trailing = if (onPlayAll != null) "Слухати все" else formatTrackCount(shelf.items.size),
            onAction = onPlayAll,
            modifier = Modifier.padding(horizontal = 20.dp),
        )
        ExpressiveCarousel(
            items = shelf.items,
            contentPadding = PaddingValues(horizontal = 20.dp),
            spacing = 8.dp,
            key = { idx, it -> "${shelf.key}:$idx:${it.key}" },
        ) { index, item ->
            when (item.kind.lowercase()) {
                "video" -> VideoMediaCard(item = item, onClick = { onPlayItem(index) })
                "artist" -> ArtistMediaCard(item = item, onClick = { onOpenArtist(item.browseId.ifBlank { item.title }) })
                else -> SquareMediaCard(
                    title = item.title,
                    subtitle = item.artist.ifBlank { item.subtitle },
                    artworkUrl = item.thumbnailUrl,
                    onClick = { onPlayItem(index) },
                )
            }
        }
    }
}

@Composable
private fun SquareMediaCard(
    title: String,
    subtitle: String,
    artworkUrl: String?,
    isLocal: Boolean = false,
    onClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val interaction = remember { MutableInteractionSource() }
    val scale = rememberPressScale(interaction)
    Column(
        modifier = Modifier
            .width(136.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(28.dp))
            .clickable(
                interactionSource = interaction,
                indication = ripple(color = cs.primary.copy(alpha = 0.18f)),
                onClick = onClick,
            ),
    ) {
        Box {
            Artwork(url = artworkUrl, size = 136.dp, corner = 28.dp)
            if (isLocal) {
                Box(
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(6.dp)
                        .clip(CircleShape)
                        .background(cs.scrim.copy(alpha = 0.6f))
                        .padding(5.dp),
                ) {
                    Icon(
                        Icons.Rounded.Smartphone,
                        contentDescription = null,
                        tint = cs.primary,
                        modifier = Modifier.size(12.dp),
                    )
                }
            }
        }
        Spacer(Modifier.height(7.dp))
        Text(
            text = title.ifBlank { "Без назви" },
            color = cs.onSurface,
            style = MaterialTheme.typography.labelLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = subtitle.ifBlank { "Невідомий виконавець" },
            color = cs.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun VideoMediaCard(item: HomeItem, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    val interaction = remember { MutableInteractionSource() }
    val scale = rememberPressScale(interaction)
    Column(
        modifier = Modifier
            .width(208.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(28.dp))
            .clickable(
                interactionSource = interaction,
                indication = ripple(color = cs.primary.copy(alpha = 0.18f)),
                onClick = onClick,
            ),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(117.dp)
                .clip(RoundedCornerShape(28.dp))
                .background(cs.surfaceContainerHigh),
        ) {
            AsyncImage(
                model = ImageRequest.Builder(LocalContext.current)
                    .data(item.thumbnailUrl)
                    .crossfade(true)
                    .build(),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        }
        Spacer(Modifier.height(7.dp))
        Text(
            text = item.title,
            color = cs.onSurface,
            style = MaterialTheme.typography.labelLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = item.subtitle,
            color = cs.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ArtistMediaCard(item: HomeItem, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    val interaction = remember { MutableInteractionSource() }
    val scale = rememberPressScale(interaction)
    Column(
        modifier = Modifier
            .width(116.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(16.dp))
            .clickable(
                interactionSource = interaction,
                indication = ripple(color = cs.primary.copy(alpha = 0.18f)),
                onClick = onClick,
            ),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Artwork(url = item.thumbnailUrl, size = 116.dp, corner = 58.dp, circular = true)
        Spacer(Modifier.height(7.dp))
        Text(
            text = item.title,
            color = cs.onSurface,
            style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = "Виконавець",
            color = cs.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}
