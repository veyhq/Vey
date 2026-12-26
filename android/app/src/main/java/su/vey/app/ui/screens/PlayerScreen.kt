package su.vey.app.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteSweep
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Radio
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.RepeatOne
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Videocam
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.Player
import coil.compose.AsyncImage
import coil.request.ImageRequest
import su.vey.app.data.LyricProviders
import su.vey.app.data.LyricsUiState
import su.vey.app.data.PlayerBgStyle
import su.vey.app.data.SliderStyle
import su.vey.app.lyrics.BraccatoLyric
import su.vey.app.lyrics.BraccatoLyricsView
import su.vey.app.lyrics.BraccatoPart
import su.vey.app.lyrics.BraccatoTheme
import su.vey.app.playback.PlayerUiState
import su.vey.app.playback.QueueItem
import su.vey.app.ui.components.Artwork
import su.vey.app.ui.components.Badge
import su.vey.app.ui.components.ConnectedButtonGroup
import su.vey.app.ui.components.EmptyState
import su.vey.app.ui.components.ExpressiveButton
import su.vey.app.ui.components.ExpressiveButtonStyle
import su.vey.app.ui.components.ExpressiveDropdownMenu
import su.vey.app.ui.components.ExpressiveDropdownMenuItem
import su.vey.app.ui.components.ExpressiveFilterChip
import su.vey.app.ui.components.ExpressiveIconButton
import su.vey.app.ui.components.ExpressiveSlider
import su.vey.app.ui.components.ExpressiveSplitButton
import su.vey.app.ui.components.ExpressiveToolbar
import su.vey.app.ui.components.ExpressiveToolbarItem
import su.vey.app.ui.components.MorphingLoadingIndicator
import su.vey.app.ui.components.MorphingPlayFab
import su.vey.app.ui.components.PlayingWaveformBadge
import su.vey.app.ui.components.SlimSlider
import su.vey.app.ui.components.SquigglySlider
import su.vey.app.ui.components.VeyIcons
import su.vey.app.ui.components.formatSpeed
import su.vey.app.ui.components.formatTimeMs
import su.vey.app.ui.components.formatTrackCount
import su.vey.app.ui.components.syncLabel
import su.vey.app.ui.theme.VeyMotion
import su.vey.app.ui.theme.isReducedMotion
import kotlin.math.roundToInt

private val PlayerModes = listOf("Трек", "Текст", "Черга")

@Composable
fun PlayerScreen(
    state: PlayerUiState,
    lyrics: LyricsUiState,
    isFavorite: Boolean,
    mode: Int,
    lyricsTranslation: Boolean,
    lyricsRomanization: Boolean,
    lyricsProvider: String,
    lyricsOffsetMs: Long,
    sliderStyle: SliderStyle = SliderStyle.SQUIGGLY,
    playerBgStyle: PlayerBgStyle = PlayerBgStyle.BLUR,
    braccatoThemeId: String = "sustain",
    onSelectBraccatoTheme: (String) -> Unit = {},
    onModeChange: (Int) -> Unit,
    onClose: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onToggleFavorite: () -> Unit,
    onAddToPlaylist: () -> Unit,
    onOpenArtist: (String) -> Unit,
    onOpenSpeed: () -> Unit,
    onNext: () -> Unit,
    onPrevious: () -> Unit,
    onSeek: (Long, Boolean) -> Unit,
    onToggleShuffle: () -> Unit,
    onCycleRepeat: () -> Unit,
    onJumpTo: (Int) -> Unit,
    onMoveQueueItem: (Int, Int) -> Unit,
    onRemoveQueueItem: (Int) -> Unit,
    onClearQueue: () -> Unit,
    onRetryLyrics: () -> Unit,
    onToggleTranslation: (Boolean) -> Unit,
    onToggleRomanization: (Boolean) -> Unit,
    onSelectLyricsProvider: (String) -> Unit,
    onAdjustLyricsOffset: (Long) -> Unit,
    onResetLyricsOffset: () -> Unit,
    onShare: () -> Unit = {},
    onRefreshStream: () -> Unit = {},
    onStartRadio: () -> Unit = {},
) {
    BackHandler {
        if (mode != 0) onModeChange(0) else onClose()
    }

    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion

    val isS = android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S
    val isLight = cs.background.luminance() > 0.5f
    val baseBgColor = if (playerBgStyle == PlayerBgStyle.AMOLED && !isLight) Color.Black else cs.background
    val scrimBrush = when {
        playerBgStyle == PlayerBgStyle.AMOLED && !isLight ->
            Brush.verticalGradient(listOf(Color.Black, Color.Black))
        playerBgStyle == PlayerBgStyle.AMOLED && isLight ->
            Brush.verticalGradient(listOf(cs.surface, cs.background))
        playerBgStyle == PlayerBgStyle.BLUR && isLight -> Brush.verticalGradient(
            colorStops = arrayOf(
                0.0f to cs.background.copy(alpha = if (isS) 0.68f else 0.80f),
                0.45f to cs.surfaceContainerLow.copy(alpha = if (isS) 0.86f else 0.92f),
                1.0f to cs.background.copy(alpha = 0.97f),
            ),
        )
        playerBgStyle == PlayerBgStyle.BLUR -> Brush.verticalGradient(
            colorStops = arrayOf(
                0.0f to cs.primaryContainer.copy(alpha = if (isS) 0.24f else 0.45f),
                0.45f to Color.Black.copy(alpha = if (isS) 0.48f else 0.62f),
                1.0f to Color.Black.copy(alpha = 0.88f),
            ),
        )
        isLight -> Brush.verticalGradient(
            colorStops = arrayOf(
                0.0f to cs.primaryContainer.copy(alpha = 0.52f),
                0.38f to cs.surfaceContainerLow.copy(alpha = 0.94f),
                0.78f to cs.background,
                1.0f to cs.background,
            ),
        )
        else -> Brush.verticalGradient(
            colorStops = arrayOf(
                0.0f to cs.primaryContainer.copy(alpha = 0.85f),
                0.35f to cs.surfaceContainerLow.copy(alpha = 0.96f),
                0.78f to cs.background,
                1.0f to cs.background,
            ),
        )
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(baseBgColor),
    ) {
        if (playerBgStyle == PlayerBgStyle.BLUR && !state.artworkUrl.isNullOrBlank()) {
            // Downsampled artwork + true radial soft-focus blur (smooth on ALL Android versions!)
            AsyncImage(
                model = ImageRequest.Builder(LocalContext.current)
                    .data(state.artworkUrl)
                    .size(if (isS) 180 else 48)
                    .crossfade(450)
                    .build(),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier
                    .fillMaxSize()
                    .let { if (isS) it.blur(78.dp) else it },
            )
            // Subtle warm/cool ambient glow orb behind artwork matching album tint
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.radialGradient(
                            colors = listOf(
                                cs.primary.copy(alpha = 0.20f),
                                Color.Transparent,
                            ),
                            radius = 900f,
                        ),
                    ),
            )
        }
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(scrimBrush),
        )
        Column(
            modifier = Modifier
                .fillMaxSize()
                .systemBarsPadding(),
        ) {
            // Top bar with dismiss, M3 Expressive ConnectedButtonGroup & Play Menu
            var playMenuOpen by remember { mutableStateOf(false) }
            val hasActiveTrack = state.mediaId != null
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ExpressiveIconButton(
                    icon = Icons.Rounded.KeyboardArrowDown,
                    contentDescription = "Згорнути",
                    onClick = onClose,
                    size = 42.dp,
                )
                Spacer(Modifier.width(10.dp))
                ConnectedButtonGroup(
                    options = PlayerModes,
                    selectedIndex = mode,
                    onSelect = onModeChange,
                    modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(10.dp))
                Box {
                    ExpressiveIconButton(
                        icon = Icons.Rounded.MoreVert,
                        contentDescription = "Меню треку",
                        enabled = hasActiveTrack,
                        onClick = { playMenuOpen = true },
                        size = 42.dp,
                    )
                    ExpressiveDropdownMenu(
                        expanded = playMenuOpen,
                        onDismissRequest = { playMenuOpen = false },
                    ) {
                        ExpressiveDropdownMenuItem(
                            text = if (isFavorite) "Прибрати з обраного" else "Додати в обране",
                            leadingIcon = if (isFavorite) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                            onClick = {
                                playMenuOpen = false
                                onToggleFavorite()
                            },
                        )
                        ExpressiveDropdownMenuItem(
                            text = "Додати до плейлиста",
                            leadingIcon = Icons.AutoMirrored.Rounded.PlaylistAdd,
                            onClick = {
                                playMenuOpen = false
                                onAddToPlaylist()
                            },
                        )
                        if (state.artist.isNotBlank()) {
                            ExpressiveDropdownMenuItem(
                                text = "Виконавець: ${state.artist}",
                                leadingIcon = Icons.Rounded.Person,
                                onClick = {
                                    playMenuOpen = false
                                    onOpenArtist(state.artist)
                                },
                            )
                        }
                        ExpressiveDropdownMenuItem(
                            text = "Швидкість · ${formatSpeed(state.playbackSpeed)}",
                            leadingIcon = Icons.Rounded.Speed,
                            onClick = {
                                playMenuOpen = false
                                onOpenSpeed()
                            },
                        )
                        ExpressiveDropdownMenuItem(
                            text = if (mode == 1) "Показати обкладинку" else "Текст пісні",
                            leadingIcon = Icons.Rounded.Lyrics,
                            onClick = {
                                playMenuOpen = false
                                onModeChange(if (mode == 1) 0 else 1)
                            },
                        )
                        if (!state.currentIsLocal) {
                            ExpressiveDropdownMenuItem(
                                text = "Схожі треки (радіо)",
                                leadingIcon = Icons.Rounded.Radio,
                                onClick = {
                                    playMenuOpen = false
                                    onStartRadio()
                                },
                            )
                            ExpressiveDropdownMenuItem(
                                text = "Оновити потік (SABR)",
                                leadingIcon = Icons.Rounded.Refresh,
                                onClick = {
                                    playMenuOpen = false
                                    onRefreshStream()
                                },
                            )
                        }
                        ExpressiveDropdownMenuItem(
                            text = "Поділитися",
                            leadingIcon = Icons.Rounded.Share,
                            onClick = {
                                playMenuOpen = false
                                onShare()
                            },
                        )
                    }
                }
            }

            AnimatedContent(
                targetState = mode,
                transitionSpec = {
                    val forward = targetState > initialState
                    val enter = slideInHorizontally(
                        animationSpec = VeyMotion.defaultSpatial(reduced),
                        initialOffsetX = { full -> if (forward) full / 5 else -full / 5 },
                    ) +
                        fadeIn(VeyMotion.defaultEffects(reduced)) +
                        scaleIn(initialScale = 0.97f, animationSpec = VeyMotion.defaultSpatial(reduced))
                    val exit = slideOutHorizontally(
                        animationSpec = VeyMotion.fastSpatial(reduced),
                        targetOffsetX = { full -> if (forward) -full / 8 else full / 8 },
                    ) + fadeOut(VeyMotion.fastEffects(reduced))
                    enter togetherWith exit
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f),
                label = "playerMode",
            ) { activeMode ->
                when (activeMode) {
                    1 -> LyricsPanel(
                        lyrics = lyrics,
                        positionMs = state.positionMs + lyricsOffsetMs,
                        positionAnchorElapsedMs = state.positionAnchorElapsedMs,
                        isPlaying = state.isPlaying,
                        playbackSpeed = state.playbackSpeed,
                        offsetMs = lyricsOffsetMs,
                        showTranslation = lyricsTranslation,
                        showRomanization = lyricsRomanization,
                        selectedProvider = lyricsProvider,
                        braccatoThemeId = braccatoThemeId,
                        onSelectBraccatoTheme = onSelectBraccatoTheme,
                        onSeek = { ms -> onSeek((ms - lyricsOffsetMs).coerceAtLeast(0L), false) },
                        onRetry = onRetryLyrics,
                        onToggleTranslation = onToggleTranslation,
                        onToggleRomanization = onToggleRomanization,
                        onSelectProvider = onSelectLyricsProvider,
                        onAdjustOffset = onAdjustLyricsOffset,
                        onResetOffset = onResetLyricsOffset,
                        modifier = Modifier.fillMaxSize(),
                    )

                    2 -> QueuePanel(
                        queue = state.queue,
                        currentIndex = state.currentIndex,
                        isPlaying = state.isPlaying,
                        onJumpTo = onJumpTo,
                        onMoveUp = { idx -> if (idx > 0) onMoveQueueItem(idx, idx - 1) },
                        onMoveDown = { idx -> if (idx < state.queue.lastIndex) onMoveQueueItem(idx, idx + 1) },
                        onRemove = onRemoveQueueItem,
                        onShuffle = onToggleShuffle,
                        onClear = onClearQueue,
                        modifier = Modifier.fillMaxSize(),
                    )

                    else -> PlayerCoverPanel(
                        state = state,
                        isFavorite = isFavorite,
                        sliderStyle = sliderStyle,
                        onDismiss = onClose,
                        onTogglePlayPause = onTogglePlayPause,
                        onToggleFavorite = onToggleFavorite,
                        onAddToPlaylist = onAddToPlaylist,
                        onOpenArtist = onOpenArtist,
                        onOpenSpeed = onOpenSpeed,
                        onNext = onNext,
                        onPrevious = onPrevious,
                        onSeek = { ms -> onSeek(ms, false) },
                        onToggleShuffle = onToggleShuffle,
                        onCycleRepeat = onCycleRepeat,
                        onShowLyrics = { onModeChange(1) },
                        onShowQueue = { onModeChange(2) },
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
        }
    }
}

@Composable
private fun PlayerCoverPanel(
    state: PlayerUiState,
    isFavorite: Boolean,
    sliderStyle: SliderStyle,
    onDismiss: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onToggleFavorite: () -> Unit,
    onAddToPlaylist: () -> Unit,
    onOpenArtist: (String) -> Unit,
    onOpenSpeed: () -> Unit,
    onNext: () -> Unit,
    onPrevious: () -> Unit,
    onSeek: (Long) -> Unit,
    onToggleShuffle: () -> Unit,
    onCycleRepeat: () -> Unit,
    onShowLyrics: () -> Unit,
    onShowQueue: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val hasTrack = state.mediaId != null
    val duration = state.durationMs.coerceAtLeast(1L)
    var dragValue by remember(state.mediaId) { mutableStateOf<Float?>(null) }
    val sliderValue = (dragValue ?: (state.positionMs.toFloat() / duration.toFloat())).coerceIn(0f, 1f)

    var artDragX by remember { mutableFloatStateOf(0f) }
    val animatedArtX by animateFloatAsState(
        targetValue = artDragX,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "artDragX",
    )

    Column(
        modifier = modifier
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Spacer(Modifier.height(10.dp))

        // Badges row (only show compact Local chip when playing an offline file)
        if (state.currentIsLocal) {
            Row(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(cs.secondaryContainer)
                    .padding(horizontal = 10.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Smartphone, null, tint = cs.onSecondaryContainer, modifier = Modifier.size(13.dp))
                Spacer(Modifier.width(4.dp))
                Text("На пристрої", style = MaterialTheme.typography.labelSmall, color = cs.onSecondaryContainer)
            }
            Spacer(Modifier.height(10.dp))
        }

        // Large Artwork with swipe-left/right skip, swipe-down dismiss & crossfade on track change
        BoxWithConstraints(
            modifier = Modifier.fillMaxWidth(),
            contentAlignment = Alignment.Center,
        ) {
            val artSize = minOf(maxWidth - 12.dp, 316.dp)
            AnimatedContent(
                targetState = state.mediaId ?: state.artworkUrl,
                transitionSpec = {
                    (fadeIn(VeyMotion.defaultEffects(reduced)) +
                        scaleIn(initialScale = 0.92f, animationSpec = VeyMotion.defaultSpatial(reduced))) togetherWith
                        (fadeOut(VeyMotion.fastEffects(reduced)) +
                            scaleOut(targetScale = 1.04f, animationSpec = VeyMotion.fastSpatial(reduced)))
                },
                modifier = Modifier
                    .offset { IntOffset(animatedArtX.roundToInt(), 0) }
                    .pointerInput(Unit) {
                        detectHorizontalDragGestures(
                            onHorizontalDrag = { change, amount ->
                                change.consume()
                                artDragX = (artDragX + amount).coerceIn(-220f, 220f)
                            },
                            onDragEnd = {
                                when {
                                    artDragX < -110f -> onNext()
                                    artDragX > 110f -> onPrevious()
                                }
                                artDragX = 0f
                            },
                            onDragCancel = { artDragX = 0f },
                        )
                    }
                    .pointerInput(Unit) {
                        detectVerticalDragGestures { change, amount ->
                            if (amount > 38f) {
                                change.consume()
                                onDismiss()
                            }
                        }
                    },
                label = "artworkSwitch",
            ) { _ ->
                Artwork(
                    url = state.artworkUrl,
                    size = artSize,
                    corner = 28.dp,
                )
            }
        }
        Spacer(Modifier.height(22.dp))

        AnimatedContent(
            targetState = Triple(state.mediaId, state.title, state.artist),
            transitionSpec = {
                (fadeIn(VeyMotion.defaultEffects(reduced)) +
                    slideInVertically(VeyMotion.defaultSpatial(reduced)) { it / 4 }) togetherWith
                    (fadeOut(VeyMotion.fastEffects(reduced)) +
                        slideOutVertically(VeyMotion.fastSpatial(reduced)) { -it / 4 })
            },
            modifier = Modifier.fillMaxWidth(),
            label = "trackMeta",
        ) { meta ->
            Column(
                modifier = Modifier.fillMaxWidth(),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(
                    text = meta.second.ifBlank { "Немає активного треку" },
                    color = cs.onBackground,
                    style = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(4.dp))
                val subtitle = meta.third.ifBlank { "Виберіть трек" }
                Text(
                    text = subtitle,
                    color = cs.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center,
                    modifier = Modifier
                        .clip(CircleShape)
                        .clickable(enabled = state.artist.isNotBlank()) { onOpenArtist(state.artist) }
                        .padding(horizontal = 8.dp, vertical = 2.dp),
                )
            }
        }
        Spacer(Modifier.height(14.dp))

        // Clean minimal quick action row
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ExpressiveIconButton(
                icon = if (isFavorite) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                contentDescription = "Обране",
                selected = isFavorite,
                enabled = hasTrack,
                onClick = onToggleFavorite,
                size = 44.dp,
            )
            Spacer(Modifier.width(16.dp))
            ExpressiveIconButton(
                icon = Icons.AutoMirrored.Rounded.PlaylistAdd,
                contentDescription = "Додати до плейлиста",
                enabled = hasTrack,
                onClick = onAddToPlaylist,
                size = 44.dp,
            )
            Spacer(Modifier.width(16.dp))
            ExpressiveButton(
                text = formatSpeed(state.playbackSpeed),
                icon = Icons.Rounded.Speed,
                style = ExpressiveButtonStyle.TONAL,
                height = 40.dp,
                onClick = onOpenSpeed,
            )
        }
        Spacer(Modifier.height(16.dp))

        // Configurable progress slider (Metrolist Squiggly / Slim / M3 Expressive)
        when (sliderStyle) {
            SliderStyle.SQUIGGLY -> SquigglySlider(
                value = sliderValue,
                isPlaying = state.isPlaying,
                onValueChange = { dragValue = it },
                onValueChangeFinished = {
                    val value = dragValue
                    if (value != null) onSeek((value * duration).toLong())
                    dragValue = null
                },
                enabled = hasTrack && state.durationMs > 0,
            )
            SliderStyle.SLIM -> SlimSlider(
                value = sliderValue,
                onValueChange = { dragValue = it },
                onValueChangeFinished = {
                    val value = dragValue
                    if (value != null) onSeek((value * duration).toLong())
                    dragValue = null
                },
                enabled = hasTrack && state.durationMs > 0,
            )
            SliderStyle.EXPRESSIVE -> ExpressiveSlider(
                value = sliderValue,
                valueLabel = formatTimeMs((sliderValue * duration).toLong()),
                onValueChange = { dragValue = it },
                onValueChangeFinished = {
                    val value = dragValue
                    if (value != null) onSeek((value * duration).toLong())
                    dragValue = null
                },
                enabled = hasTrack && state.durationMs > 0,
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            val shownPos = dragValue?.let { (it * duration).toLong() } ?: state.positionMs
            Text(
                text = formatTimeMs(shownPos),
                color = cs.onSurfaceVariant,
                style = MaterialTheme.typography.labelSmall,
            )
            Text(
                text = if (state.durationMs > 0) formatTimeMs(state.durationMs) else "--:--",
                color = cs.onSurfaceVariant,
                style = MaterialTheme.typography.labelSmall,
            )
        }
        Spacer(Modifier.height(12.dp))

        // Transport row with MorphingPlayFab
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            ExpressiveIconButton(
                icon = VeyIcons.Shuffle,
                contentDescription = "Перемішати",
                selected = state.shuffle,
                enabled = hasTrack,
                onClick = onToggleShuffle,
                size = 46.dp,
            )
            ExpressiveIconButton(
                icon = VeyIcons.SkipBack,
                contentDescription = "Попередній трек",
                enabled = hasTrack,
                onClick = onPrevious,
                size = 54.dp,
            )
            MorphingPlayFab(
                isPlaying = state.isPlaying,
                isBuffering = state.isBuffering,
                enabled = hasTrack,
                onClick = onTogglePlayPause,
                size = 74.dp,
            )
            ExpressiveIconButton(
                icon = VeyIcons.SkipForward,
                contentDescription = "Наступний трек",
                enabled = hasTrack,
                onClick = onNext,
                size = 54.dp,
            )
            val repeatActive = state.repeatMode != Player.REPEAT_MODE_OFF
            ExpressiveIconButton(
                icon = if (state.repeatMode == Player.REPEAT_MODE_ONE) Icons.Rounded.RepeatOne else VeyIcons.Repeat,
                contentDescription = "Повтор",
                selected = repeatActive,
                enabled = hasTrack,
                onClick = onCycleRepeat,
                size = 46.dp,
            )
        }
        Spacer(Modifier.height(20.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ExpressiveButton(
                text = "Текст",
                onClick = onShowLyrics,
                modifier = Modifier.weight(1f),
                icon = VeyIcons.Captions,
                style = ExpressiveButtonStyle.TONAL,
            )
            ExpressiveButton(
                text = "Черга · ${state.queue.size}",
                onClick = onShowQueue,
                modifier = Modifier.weight(1f),
                icon = VeyIcons.ListMusic,
                style = ExpressiveButtonStyle.TONAL,
            )
        }
        Spacer(Modifier.height(24.dp))
    }
}

@Composable
private fun LyricsPanel(
    lyrics: LyricsUiState,
    positionMs: Long,
    positionAnchorElapsedMs: Long,
    isPlaying: Boolean,
    playbackSpeed: Float,
    offsetMs: Long,
    showTranslation: Boolean,
    showRomanization: Boolean,
    selectedProvider: String,
    braccatoThemeId: String,
    onSelectBraccatoTheme: (String) -> Unit,
    onSeek: (Long) -> Unit,
    onRetry: () -> Unit,
    onToggleTranslation: (Boolean) -> Unit,
    onToggleRomanization: (Boolean) -> Unit,
    onSelectProvider: (String) -> Unit,
    onAdjustOffset: (Long) -> Unit,
    onResetOffset: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    when (lyrics) {
        LyricsUiState.Idle -> Box(modifier = modifier, contentAlignment = Alignment.Center) {
            Text(
                text = "Відтворіть трек, щоб побачити текст пісні.",
                color = cs.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(horizontal = 28.dp),
            )
        }

        LyricsUiState.Loading -> Box(modifier = modifier, contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                MorphingLoadingIndicator(size = 56.dp, contained = true, contentDescription = "Шукаємо текст пісні")
                Spacer(Modifier.height(12.dp))
                Text("Шукаємо текст пісні…", color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            }
        }

        LyricsUiState.Empty -> Box(modifier = modifier, contentAlignment = Alignment.Center) {
            EmptyState(
                icon = Icons.Rounded.Lyrics,
                title = "Текст не знайдено",
                message = "Провайдери Vey не знайшли текст для цього треку.",
                actionLabel = "Спробувати ще",
                onAction = onRetry,
                modifier = Modifier.padding(horizontal = 20.dp),
            )
        }

        is LyricsUiState.Error -> Box(modifier = modifier, contentAlignment = Alignment.Center) {
            EmptyState(
                icon = Icons.Rounded.ErrorOutline,
                title = "Не вдалося завантажити текст",
                message = lyrics.message,
                actionLabel = "Спробувати ще",
                onAction = onRetry,
                modifier = Modifier.padding(horizontal = 20.dp),
            )
        }

        is LyricsUiState.Ready -> {
            val choice = lyrics.lyrics
            val braccatoLyrics = remember(choice) {
                choice.braccatoLyrics.ifEmpty {
                    choice.lines.map { line ->
                        BraccatoLyric(
                            startTimeMs = line.startMs ?: 0.0,
                            durationMs = ((line.endMs ?: line.startMs ?: 0.0) - (line.startMs ?: 0.0)).coerceAtLeast(0.0),
                            words = line.text.orEmpty(),
                            parts = line.words.takeIf { it.isNotEmpty() }?.map { w ->
                                BraccatoPart(
                                    startTimeMs = w.startMs,
                                    durationMs = ((w.endMs ?: w.startMs) - w.startMs).coerceAtLeast(0.0),
                                    words = w.text.orEmpty(),
                                    isBackground = w.isBackground,
                                )
                            },
                            agent = line.agent ?: line.speaker,
                            romanization = line.romanization,
                            translation = line.translation?.let { su.vey.app.lyrics.BraccatoTranslation(it, "") },
                            isInstrumental = line.isInstrumental,
                        )
                    }
                }
            }
            val reduced = isReducedMotion
            val activeTheme = remember(braccatoThemeId) { BraccatoTheme.byId(braccatoThemeId) }
            var showToolbar by remember { mutableStateOf(false) }
            var providerMenuOpen by remember { mutableStateOf(false) }

            Column(modifier = modifier) {
                // Header row
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = listOf(choice.provider.ifBlank { "Текст" }, activeTheme.label)
                            .joinToString(" · "),
                        color = cs.onSurfaceVariant,
                        style = MaterialTheme.typography.labelSmall,
                    )
                    Spacer(Modifier.weight(1f))
                    ExpressiveIconButton(
                        icon = Icons.Rounded.Tune,
                        contentDescription = "Налаштування тексту",
                        selected = showToolbar,
                        onClick = { showToolbar = !showToolbar },
                        size = 38.dp,
                    )
                }

                // Collapsible Braccato Lyrics Toolbar (Style, Offset, Translation, Romanization, Provider)
                AnimatedVisibility(
                    visible = showToolbar,
                    enter = fadeIn(VeyMotion.defaultEffects(reduced)) +
                        expandVertically(VeyMotion.defaultSpatial(reduced), expandFrom = Alignment.Top),
                    exit = fadeOut(VeyMotion.fastEffects(reduced)) +
                        shrinkVertically(VeyMotion.fastSpatial(reduced), shrinkTowards = Alignment.Top),
                ) {
                    val isLightTheme = cs.background.luminance() > 0.5f
                    Surface(
                        color = cs.surfaceContainerHigh.copy(alpha = if (isLightTheme) 0.96f else 0.94f),
                        shape = RoundedCornerShape(28.dp),
                        tonalElevation = if (isLightTheme) 1.dp else 2.dp,
                        border = if (isLightTheme) androidx.compose.foundation.BorderStroke(1.dp, cs.outlineVariant.copy(alpha = 0.65f)) else null,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 6.dp),
                    ) {
                        Column(
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            // Braccato theme presets (md3.io chips: 32dp, 8dp corners)
                            androidx.compose.foundation.lazy.LazyRow(
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                items(BraccatoTheme.Presets.size) { i ->
                                    val preset = BraccatoTheme.Presets[i]
                                    val selected = preset.id.equals(activeTheme.id, ignoreCase = true)
                                    ExpressiveFilterChip(
                                        selected = selected,
                                        onClick = { onSelectBraccatoTheme(preset.id) },
                                        label = preset.label,
                                    )
                                }
                            }
                            androidx.compose.foundation.lazy.LazyRow(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                item {
                                    Text("Зсув", style = MaterialTheme.typography.labelLarge, color = cs.onSurfaceVariant)
                                }
                                item {
                                    ExpressiveButton("−100 мс", onClick = { onAdjustOffset(-100L) }, height = 36.dp)
                                }
                                item {
                                    ExpressiveButton(
                                        text = "${offsetMs} мс",
                                        style = ExpressiveButtonStyle.OUTLINED,
                                        height = 36.dp,
                                        onClick = onResetOffset,
                                    )
                                }
                                item {
                                    ExpressiveButton("+100 мс", onClick = { onAdjustOffset(100L) }, height = 36.dp)
                                }
                            }
                            androidx.compose.foundation.lazy.LazyRow(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                item {
                                    ExpressiveFilterChip(
                                        selected = showTranslation,
                                        onClick = { onToggleTranslation(!showTranslation) },
                                        label = "Переклад",
                                    )
                                }
                                item {
                                    ExpressiveFilterChip(
                                        selected = showRomanization,
                                        onClick = { onToggleRomanization(!showRomanization) },
                                        label = "Романізація",
                                    )
                                }
                                item {
                                    Box {
                                        ExpressiveSplitButton(
                                            label = selectedProvider,
                                            onClick = { providerMenuOpen = !providerMenuOpen },
                                            expanded = providerMenuOpen,
                                            onExpandedChange = { providerMenuOpen = it },
                                            height = 40.dp,
                                            style = ExpressiveButtonStyle.TONAL,
                                        )
                                        ExpressiveDropdownMenu(
                                            expanded = providerMenuOpen,
                                            onDismissRequest = { providerMenuOpen = false },
                                        ) {
                                            val options = (LyricProviders + choice.availableProviders).distinct()
                                            options.forEach { p ->
                                                ExpressiveDropdownMenuItem(
                                                    text = p,
                                                    onClick = {
                                                        providerMenuOpen = false
                                                        onSelectProvider(p)
                                                    },
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Braccato-rust Kotlin renderer (clean edge-to-edge lyrics, no noisy footer credit)
                BraccatoLyricsView(
                    lyrics = braccatoLyrics,
                    positionMs = positionMs.toDouble(),
                    positionAnchorElapsedMs = positionAnchorElapsedMs,
                    isPlaying = isPlaying,
                    playbackSpeed = playbackSpeed,
                    theme = activeTheme,
                    showTranslation = showTranslation,
                    showRomanization = showRomanization,
                    footerCredit = "",
                    onSeek = { ms -> onSeek(ms.toLong()) },
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                )
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun QueuePanel(
    queue: List<QueueItem>,
    currentIndex: Int,
    isPlaying: Boolean,
    onJumpTo: (Int) -> Unit,
    onMoveUp: (Int) -> Unit,
    onMoveDown: (Int) -> Unit,
    onRemove: (Int) -> Unit,
    onShuffle: () -> Unit,
    onClear: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    if (queue.isEmpty()) {
        Box(modifier = modifier, contentAlignment = Alignment.Center) {
            EmptyState(
                icon = Icons.AutoMirrored.Rounded.QueueMusic,
                title = "Черга порожня",
                message = "Увімкніть будь-який трек — він з’явиться тут.",
                modifier = Modifier.padding(horizontal = 20.dp),
            )
        }
        return
    }

    Column(modifier = modifier) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = formatTrackCount(queue.size),
                color = cs.onSurfaceVariant,
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.weight(1f),
            )
            ExpressiveToolbar {
                ExpressiveToolbarItem(
                    icon = Icons.Rounded.Shuffle,
                    contentDescription = "Перемішати",
                    onClick = onShuffle,
                )
                ExpressiveToolbarItem(
                    icon = Icons.Rounded.DeleteSweep,
                    contentDescription = "Очистити чергу",
                    onClick = onClear,
                )
            }
        }
        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f),
            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            itemsIndexed(
                items = queue,
                key = { index, item -> "$index:${item.mediaId}" },
            ) { index, item ->
                val active = index == currentIndex
                val rowBg by animateColorAsState(
                    targetValue = if (active) cs.primaryContainer.copy(alpha = 0.65f) else Color.Transparent,
                    animationSpec = VeyMotion.fastEffects(isReducedMotion),
                    label = "queueRowBg$index",
                )
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .animateItem()
                        .clip(RoundedCornerShape(16.dp))
                        .background(rowBg)
                        .clickable { onJumpTo(index) }
                        .padding(start = 8.dp, end = 2.dp, top = 7.dp, bottom = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Artwork(url = item.artworkUrl, size = 46.dp, corner = 10.dp)
                        if (active) {
                            Box(
                                modifier = Modifier
                                    .size(46.dp)
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(Color.Black.copy(alpha = 0.55f)),
                                contentAlignment = Alignment.Center,
                            ) {
                                PlayingWaveformBadge(isPlaying = isPlaying, tint = Color.White)
                            }
                        }
                    }
                    Spacer(Modifier.width(10.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = item.title.ifBlank { "Без назви" },
                            color = if (active) cs.onPrimaryContainer else cs.onSurface,
                            style = MaterialTheme.typography.titleSmall.copy(
                                fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
                            ),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = item.artist.ifBlank { "Невідомий виконавець" },
                            color = if (active) cs.onPrimaryContainer.copy(alpha = 0.8f) else cs.onSurfaceVariant,
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    if (queue.size > 1) {
                        IconButton(
                            onClick = { onMoveUp(index) },
                            enabled = index > 0,
                            modifier = Modifier.size(30.dp),
                        ) {
                            Icon(Icons.Rounded.ArrowUpward, null, modifier = Modifier.size(16.dp))
                        }
                        IconButton(
                            onClick = { onMoveDown(index) },
                            enabled = index < queue.lastIndex,
                            modifier = Modifier.size(30.dp),
                        ) {
                            Icon(Icons.Rounded.ArrowDownward, null, modifier = Modifier.size(16.dp))
                        }
                    }
                    IconButton(onClick = { onRemove(index) }, modifier = Modifier.size(34.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = "Прибрати", tint = cs.onSurfaceVariant, modifier = Modifier.size(18.dp))
                    }
                }
            }
        }
    }
}
