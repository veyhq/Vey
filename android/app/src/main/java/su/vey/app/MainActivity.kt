package su.vey.app

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.outlined.Home
import androidx.compose.material.icons.outlined.LibraryMusic
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.LibraryMusic
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import su.vey.app.data.LocalAudioScanner
import su.vey.app.data.Track
import su.vey.app.data.toTrack
import su.vey.app.ui.ArtistDetailState
import su.vey.app.ui.VeyViewModel
import su.vey.app.ui.components.AddToPlaylistSheet
import su.vey.app.ui.components.Artwork
import su.vey.app.ui.components.CreatePlaylistDialog
import su.vey.app.ui.components.EmptyState
import su.vey.app.ui.components.ExpressiveButton
import su.vey.app.ui.components.ExpressiveButtonStyle
import su.vey.app.ui.components.ExpressiveIconButton
import su.vey.app.ui.components.LoadingCard
import su.vey.app.ui.components.MiniPlayer
import su.vey.app.ui.components.SectionHeader
import su.vey.app.ui.components.SpeedSheet
import su.vey.app.ui.components.TrackListItem
import su.vey.app.ui.components.formatTrackCount
import su.vey.app.ui.components.shareTrack
import su.vey.app.ui.screens.HomeScreen
import su.vey.app.ui.screens.LibraryScreen
import su.vey.app.ui.screens.PlayerScreen
import su.vey.app.ui.screens.SearchScreen
import su.vey.app.ui.screens.SettingsScreen
import su.vey.app.ui.theme.VeyMotion
import su.vey.app.ui.theme.VeyTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Log.e("VeySABRTest", "onCreate called, intent=${intent?.action} data=${intent?.data}")
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        handleIntent(intent)
        setContent {
            val vm: VeyViewModel = viewModel()
            val themeMode by vm.themeMode.collectAsState()
            val reducedMotion by vm.reducedMotion.collectAsState()
            val dynamicSeed by vm.dynamicArtSeed.collectAsState()

            LaunchedEffect(themeMode.isLight) {
                val style = if (themeMode.isLight) {
                    SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT)
                } else {
                    SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
                }
                enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
            }

            VeyTheme(
                mode = themeMode,
                dynamicSeedColor = dynamicSeed,
                reducedMotion = reducedMotion,
            ) {
                VeyApp(vm = vm)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIntent(intent)
    }

    private fun handleIntent(intent: Intent) {
        val action = intent.action
        val data = intent.data
        Log.e("VeySABRTest", "handleIntent called: action=$action, data=$data")
        if (action == Intent.ACTION_VIEW && data != null) {
            val videoId = extractVideoId(data.toString())
            Log.e("VeySABRTest", "Extracted videoId=$videoId")
            if (videoId != null) {
                val app = application as VeyApplication
                app.ytm.markForceSabr(videoId)
                app.ytm.invalidateStream(videoId)
                // Test SABR extraction directly
                lifecycleScope.launch(Dispatchers.IO) {
                    Log.e("VeySABRTest", "Starting SABR extraction for $videoId")
                    try {
                        val stream = app.ytm.resolveAudioStreamBlocking(videoId, forceRefresh = true)
                        Log.e("VeySABRTest", "SABR extraction SUCCESS: url=${stream.url}, origin=${stream.webOrigin}, ua=${stream.userAgent}")
                    } catch (e: Exception) {
                        Log.e("VeySABRTest", "SABR extraction FAILED: ${e.message}", e)
                    }
                }
            }
        }
    }

    private fun extractVideoId(url: String): String? {
        val uri = Uri.parse(url)
        // https://music.youtube.com/watch?v=VIDEO_ID
        // https://www.youtube.com/watch?v=VIDEO_ID
        // https://youtu.be/VIDEO_ID
        return uri.getQueryParameter("v")?.takeIf { it.length == 11 }
            ?: uri.lastPathSegment?.takeIf { it.length == 11 }
    }
}

private data class NavTab(
    val label: String,
    val selectedIcon: ImageVector,
    val unselectedIcon: ImageVector,
)

private val Tabs = listOf(
    NavTab("Головна", su.vey.app.ui.components.VeyIcons.Home, su.vey.app.ui.components.VeyIcons.Home),
    NavTab("Пошук", su.vey.app.ui.components.VeyIcons.Search, su.vey.app.ui.components.VeyIcons.Search),
    NavTab("Медіатека", su.vey.app.ui.components.VeyIcons.Library, su.vey.app.ui.components.VeyIcons.Library),
)

@Composable
private fun VeyApp(vm: VeyViewModel) {
    val context = LocalContext.current
    val player by vm.player.state.collectAsState()
    val lyrics by vm.lyrics.collectAsState()
    val favorites by vm.library.favorites.collectAsState()
    val playlists by vm.library.playlists.collectAsState()
    val artistDetail by vm.artistDetail.collectAsState()
    val reducedMotion by vm.reducedMotion.collectAsState()
    val lyricsTranslation by vm.lyricsTranslation.collectAsState()
    val lyricsRomanization by vm.lyricsRomanization.collectAsState()
    val lyricsProvider by vm.lyricsProvider.collectAsState()
    val lyricsOffsetMs by vm.lyricsOffsetMs.collectAsState()
    val sliderStyle by vm.sliderStyle.collectAsState()
    val playerBgStyle by vm.playerBgStyle.collectAsState()
    val miniPlayerStyle by vm.miniPlayerStyle.collectAsState()
    val braccatoThemeId by vm.braccatoThemeId.collectAsState()

    val favoriteIds = remember(favorites) { favorites.map { it.id }.toSet() }

    val audioPermissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission(),
    ) { _ ->
        vm.refreshPermissions()
    }

    val notificationPermissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission(),
    ) { _ ->
        vm.refreshPermissions()
    }

    val requestAudioPermission = {
        audioPermissionLauncher.launch(LocalAudioScanner.requiredAudioPermission())
    }

    val requestNotificationPermission = {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    // Prompt POST_NOTIFICATIONS cleanly on Android 13+ once on startup.
    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            !LocalAudioScanner.hasNotificationPermission(context)
        ) {
            notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    LaunchedEffect(vm) {
        vm.messages.collect { message ->
            Toast.makeText(context, message, Toast.LENGTH_SHORT).show()
        }
    }

    var tab by rememberSaveable { mutableStateOf(0) }
    var showSettings by rememberSaveable { mutableStateOf(false) }
    var libraryInitialTab by rememberSaveable { mutableStateOf(0) }
    var showPlayer by rememberSaveable { mutableStateOf(false) }
    var playerMode by rememberSaveable { mutableStateOf(0) }
    var addToPlaylistTracks by remember { mutableStateOf<List<Track>?>(null) }
    var showCreatePlaylist by rememberSaveable { mutableStateOf(false) }
    var pendingPlaylistTracks by remember { mutableStateOf<List<Track>>(emptyList()) }
    var showSpeedSheet by remember { mutableStateOf(false) }

    val openLyrics: (List<Track>, Int) -> Unit = { list, index ->
        val track = list.getOrNull(index)
        if (track != null) {
            if (player.mediaId != track.videoId) {
                vm.playList(list, index)
            }
            playerMode = 1
            showPlayer = true
        }
    }

    val currentTrack = remember(player.mediaId, player.queue, player.currentIndex) {
        player.queue.getOrNull(player.currentIndex)?.toTrack()
    }

    val cs = MaterialTheme.colorScheme

    Box(modifier = Modifier.fillMaxSize().background(cs.background)) {
        Scaffold(
            containerColor = cs.background,
            bottomBar = {
                val isLight = cs.background.luminance() > 0.5f
                androidx.compose.material3.Surface(
                    color = if (isLight) cs.surface.copy(alpha = 0.94f) else cs.surfaceContainer,
                    tonalElevation = 0.dp,
                    border = if (isLight) androidx.compose.foundation.BorderStroke(1.dp, cs.outlineVariant.copy(alpha = 0.55f)) else null,
                ) {
                    NavigationBar(
                        containerColor = Color.Transparent,
                        tonalElevation = 0.dp,
                    ) {
                        Tabs.forEachIndexed { index, item ->
                            val selected = tab == index && artistDetail == null
                            NavigationBarItem(
                                selected = selected,
                                onClick = {
                                    if (artistDetail != null) vm.closeArtist()
                                    tab = index
                                },
                                icon = {
                                    val iconScale by animateFloatAsState(
                                        targetValue = if (selected) 1.08f else 1f,
                                        animationSpec = VeyMotion.fastSpatial(reducedMotion),
                                        label = "navIconScale$index",
                                    )
                                    Icon(
                                        imageVector = if (selected) item.selectedIcon else item.unselectedIcon,
                                        contentDescription = item.label,
                                        modifier = Modifier
                                            .padding(horizontal = 2.dp)
                                            .graphicsLayer {
                                                scaleX = iconScale
                                                scaleY = iconScale
                                            },
                                    )
                                },
                                label = {
                                    Text(
                                        text = item.label,
                                        style = MaterialTheme.typography.labelSmall.copy(
                                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                        ),
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                },
                                colors = NavigationBarItemDefaults.colors(
                                    selectedIconColor = cs.onPrimaryContainer,
                                    selectedTextColor = cs.onSurface,
                                    indicatorColor = cs.primaryContainer,
                                    unselectedIconColor = cs.onSurfaceVariant,
                                    unselectedTextColor = cs.onSurfaceVariant,
                                ),
                            )
                        }
                    }
                }
            },
        ) { innerPadding ->
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding),
            ) {
                val activeArtist = artistDetail
                // Content scrolls behind the transparent glass MiniPlayer; screens add bottom inset padding.
                val contentBottomPad = if (player.mediaId != null) 86.dp else 0.dp
                Box(modifier = Modifier.fillMaxSize()) {
                    AnimatedVisibility(
                        visible = activeArtist != null,
                        enter = slideInVertically(VeyMotion.defaultSpatial(reducedMotion)) { it / 8 } +
                            fadeIn(VeyMotion.defaultEffects(reducedMotion)) +
                            scaleIn(initialScale = 0.97f, animationSpec = VeyMotion.defaultSpatial(reducedMotion)),
                        exit = slideOutVertically(VeyMotion.fastSpatial(reducedMotion)) { it / 8 } +
                            fadeOut(VeyMotion.fastEffects(reducedMotion)),
                    ) {
                        val detail = activeArtist
                        if (detail != null) {
                            BackHandler { vm.closeArtist() }
                            ArtistDetailOverlay(
                                detail = detail,
                                player = player,
                                favoriteIds = favoriteIds,
                                onBack = { vm.closeArtist() },
                                onPlayAll = { list -> vm.playList(list, 0) },
                                onShuffle = { list -> vm.playShuffled(list) },
                                onPlayTrack = { list, idx -> vm.playList(list, idx) },
                                onToggleFavorite = { vm.toggleFavorite(it) },
                                onPlayNext = { vm.playNext(it) },
                                onAddToQueue = { vm.addToQueue(it) },
                                onAddToPlaylist = { addToPlaylistTracks = listOf(it) },
                                onOpenLyrics = openLyrics,
                                bottomInset = contentBottomPad,
                            )
                        }
                    }
                    if (activeArtist == null) {
                        AnimatedContent(
                            targetState = tab,
                            transitionSpec = {
                                val forward = targetState > initialState
                                val enter = slideInHorizontally(
                                    animationSpec = VeyMotion.defaultSpatial(reducedMotion),
                                    initialOffsetX = { full -> if (forward) full / 5 else -full / 5 },
                                ) + fadeIn(VeyMotion.defaultEffects(reducedMotion))
                                val exit = slideOutHorizontally(
                                    animationSpec = VeyMotion.fastSpatial(reducedMotion),
                                    targetOffsetX = { full -> if (forward) -full / 8 else full / 8 },
                                ) + fadeOut(VeyMotion.fastEffects(reducedMotion))
                                enter togetherWith exit
                            },
                            label = "tabSwitch",
                        ) { currentTab ->
                            when (currentTab) {
                                0 -> HomeScreen(
                                    vm = vm,
                                    player = player,
                                    favoriteIds = favoriteIds,
                                    onOpenLyrics = openLyrics,
                                    onAddToPlaylist = { addToPlaylistTracks = listOf(it) },
                                    onOpenSearch = { tab = 1 },
                                    onOpenSettings = { showSettings = true },
                                    onOpenDeviceLibrary = {
                                        libraryInitialTab = 5
                                        tab = 2
                                    },
                                    onOpenFavorites = {
                                        libraryInitialTab = 4
                                        tab = 2
                                    },
                                    onOpenArtist = { vm.openArtist(it, isId = it.startsWith("UC")) },
                                    onRequestAudioPermission = requestAudioPermission,
                                    bottomInset = contentBottomPad,
                                )

                                1 -> SearchScreen(
                                    vm = vm,
                                    player = player,
                                    favoriteIds = favoriteIds,
                                    onOpenLyrics = openLyrics,
                                    onAddToPlaylist = { addToPlaylistTracks = listOf(it) },
                                    onOpenArtist = { vm.openArtist(it, isId = it.startsWith("UC")) },
                                    bottomInset = contentBottomPad,
                                )

                                else -> LibraryScreen(
                                    vm = vm,
                                    player = player,
                                    favoriteIds = favoriteIds,
                                    initialTab = libraryInitialTab,
                                    onInitialTabConsumed = { libraryInitialTab = 0 },
                                    onOpenLyrics = openLyrics,
                                    onAddToPlaylist = { addToPlaylistTracks = listOf(it) },
                                    onAddMultipleToPlaylist = { addToPlaylistTracks = it },
                                    onCreatePlaylist = {
                                        pendingPlaylistTracks = emptyList()
                                        showCreatePlaylist = true
                                    },
                                    onOpenArtist = { vm.openArtist(it, isId = it.startsWith("UC")) },
                                    onRequestAudioPermission = requestAudioPermission,
                                    bottomInset = contentBottomPad,
                                )
                            }
                        }
                    }
                }

                // Settings Screen Overlay
                AnimatedVisibility(
                    visible = showSettings,
                    enter = slideInHorizontally(VeyMotion.defaultSpatial(reducedMotion)) { it / 4 } +
                        fadeIn(VeyMotion.defaultEffects(reducedMotion)),
                    exit = slideOutHorizontally(VeyMotion.fastSpatial(reducedMotion)) { it / 4 } +
                        fadeOut(VeyMotion.fastEffects(reducedMotion)),
                ) {
                    SettingsScreen(
                        vm = vm,
                        onRequestAudioPermission = requestAudioPermission,
                        onRequestNotificationPermission = requestNotificationPermission,
                        onBack = { showSettings = false },
                        bottomInset = contentBottomPad,
                    )
                }

                // Metrolist-style floating pill MiniPlayer hovering cleanly above the NavigationBar
                androidx.compose.animation.AnimatedVisibility(
                    visible = player.mediaId != null,
                    enter = slideInVertically(VeyMotion.defaultSpatial(reducedMotion)) { it } +
                        fadeIn(VeyMotion.defaultEffects(reducedMotion)),
                    exit = slideOutVertically(VeyMotion.fastSpatial(reducedMotion)) { it } +
                        fadeOut(VeyMotion.fastEffects(reducedMotion)),
                    modifier = Modifier.align(Alignment.BottomCenter),
                ) {
                    MiniPlayer(
                        player = player,
                        style = miniPlayerStyle,
                        onOpen = {
                            playerMode = 0
                            showPlayer = true
                        },
                        onOpenQueue = {
                            playerMode = 2
                            showPlayer = true
                        },
                        onOpenMenu = {
                            playerMode = 0
                            showPlayer = true
                        },
                        onTogglePlayPause = { vm.togglePlayPause() },
                        onNext = { vm.next() },
                        onPrevious = { vm.previous() },
                        modifier = Modifier
                            .padding(bottom = 10.dp),
                    )
                }
            }
        }

        // Full-screen M3 Expressive Player Modal
        AnimatedVisibility(
            visible = showPlayer,
            enter = slideInVertically(VeyMotion.defaultSpatial(reducedMotion)) { it } +
                fadeIn(VeyMotion.defaultEffects(reducedMotion)) +
                scaleIn(initialScale = 0.94f, animationSpec = VeyMotion.defaultSpatial(reducedMotion)),
            exit = slideOutVertically(VeyMotion.fastSpatial(reducedMotion)) { it } +
                fadeOut(VeyMotion.defaultEffects(reducedMotion)) +
                scaleOut(targetScale = 0.96f, animationSpec = VeyMotion.fastSpatial(reducedMotion)),
        ) {
            PlayerScreen(
                state = player,
                lyrics = lyrics,
                isFavorite = player.mediaId != null && player.mediaId in favoriteIds,
                mode = playerMode,
                lyricsTranslation = lyricsTranslation,
                lyricsRomanization = lyricsRomanization,
                lyricsProvider = lyricsProvider,
                lyricsOffsetMs = lyricsOffsetMs,
                sliderStyle = sliderStyle,
                playerBgStyle = playerBgStyle,
                braccatoThemeId = braccatoThemeId,
                onSelectBraccatoTheme = { vm.setBraccatoThemeId(it) },
                onModeChange = { playerMode = it },
                onClose = { showPlayer = false },
                onTogglePlayPause = { vm.togglePlayPause() },
                onToggleFavorite = { currentTrack?.let { vm.toggleFavorite(it) } },
                onAddToPlaylist = { currentTrack?.let { addToPlaylistTracks = listOf(it) } },
                onOpenArtist = { name ->
                    showPlayer = false
                    vm.openArtist(name)
                },
                onOpenSpeed = { showSpeedSheet = true },
                onNext = { vm.next() },
                onPrevious = { vm.previous() },
                onSeek = { ms, play -> vm.seekTo(ms, play) },
                onToggleShuffle = { vm.toggleShuffle() },
                onCycleRepeat = { vm.cycleRepeat() },
                onJumpTo = { vm.jumpToQueue(it) },
                onMoveQueueItem = { from, to -> vm.moveQueueItem(from, to) },
                onRemoveQueueItem = { vm.removeQueueItem(it) },
                onClearQueue = { vm.clearQueue() },
                onRetryLyrics = { vm.retryLyrics() },
                onToggleTranslation = { vm.setLyricsTranslation(it) },
                onToggleRomanization = { vm.setLyricsRomanization(it) },
                onSelectLyricsProvider = { vm.setLyricsProvider(it) },
                onAdjustLyricsOffset = { vm.adjustLyricsOffset(it) },
                onResetLyricsOffset = { vm.resetLyricsOffset() },
                onShare = { currentTrack?.let { shareTrack(context, it) } },
                onRefreshStream = { vm.refreshCurrentStream() },
                onStartRadio = { vm.startRadio() },
            )
        }
    }

    // ---- Modal Sheets & Dialogs ----
    addToPlaylistTracks?.let { tracksToAdd ->
        AddToPlaylistSheet(
            track = if (tracksToAdd.size == 1) tracksToAdd.first() else null,
            trackCount = tracksToAdd.size,
            playlists = playlists,
            onDismiss = { addToPlaylistTracks = null },
            onSelect = { playlist ->
                addToPlaylistTracks = null
                if (tracksToAdd.size == 1) vm.addToPlaylist(playlist.id, tracksToAdd.first())
                else vm.addMultipleToPlaylist(playlist.id, tracksToAdd)
            },
            onCreateNew = {
                addToPlaylistTracks = null
                pendingPlaylistTracks = tracksToAdd
                showCreatePlaylist = true
            },
        )
    }

    if (showCreatePlaylist) {
        CreatePlaylistDialog(
            pendingTrackTitle = pendingPlaylistTracks.firstOrNull()?.title?.takeIf { pendingPlaylistTracks.size == 1 },
            onDismiss = {
                showCreatePlaylist = false
                pendingPlaylistTracks = emptyList()
            },
            onCreate = { title, done ->
                vm.createPlaylist(title, pendingPlaylistTracks) { created ->
                    if (created != null) {
                        showCreatePlaylist = false
                        pendingPlaylistTracks = emptyList()
                    }
                    done(created != null)
                }
            },
        )
    }

    if (showSpeedSheet) {
        SpeedSheet(
            currentSpeed = player.playbackSpeed,
            onDismiss = { showSpeedSheet = false },
            onSelectSpeed = { vm.setPlaybackSpeed(it) },
        )
    }
}

@Composable
private fun ArtistDetailOverlay(
    detail: ArtistDetailState,
    player: su.vey.app.playback.PlayerUiState,
    favoriteIds: Set<String>,
    onBack: () -> Unit,
    onPlayAll: (List<Track>) -> Unit,
    onShuffle: (List<Track>) -> Unit,
    onPlayTrack: (List<Track>, Int) -> Unit,
    onToggleFavorite: (Track) -> Unit,
    onPlayNext: (Track) -> Unit,
    onAddToQueue: (Track) -> Unit,
    onAddToPlaylist: (Track) -> Unit,
    onOpenLyrics: (List<Track>, Int) -> Unit,
    bottomInset: androidx.compose.ui.unit.Dp = 0.dp,
) {
    val cs = MaterialTheme.colorScheme
    val page = detail.page
    val sections = page?.allSections.orEmpty()
    val sectionTracks = remember(sections) {
        sections.flatMap { it.items }.map { it.toTrack() }.filter { it.videoId.isNotBlank() }.distinctBy { it.videoId }
    }
    val tracks = page?.tracks.orEmpty().ifEmpty { sectionTracks }.ifEmpty { detail.fallbackTracks }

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
                    Brush.verticalGradient(listOf(cs.primaryContainer.copy(alpha = 0.72f), cs.surfaceContainer)),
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
                        url = page?.thumbnailUrl ?: tracks.firstOrNull { it.thumbnailUrl.isNotBlank() }?.thumbnailUrl,
                        size = 82.dp,
                        circular = true,
                    )
                    Spacer(Modifier.width(14.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text("ВИКОНАВЕЦЬ", style = MaterialTheme.typography.labelSmall, color = cs.primary)
                        Text(
                            text = page?.name?.ifBlank { detail.query } ?: detail.query,
                            style = MaterialTheme.typography.headlineSmall,
                            color = cs.onSurface,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        val meta = listOfNotNull(
                            page?.subscribers?.takeIf { it.isNotBlank() },
                            tracks.takeIf { it.isNotEmpty() }?.let { formatTrackCount(it.size) },
                        ).joinToString(" · ")
                        if (meta.isNotBlank()) {
                            Text(meta, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
                        }
                    }
                }
                if (tracks.isNotEmpty()) {
                    Spacer(Modifier.height(14.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ExpressiveButton(
                            text = "Слухати",
                            icon = Icons.Rounded.PlayArrow,
                            style = ExpressiveButtonStyle.FILLED,
                            height = 40.dp,
                            onClick = { onPlayAll(tracks) },
                        )
                        ExpressiveButton(
                            text = "Перемішати",
                            icon = Icons.Rounded.Shuffle,
                            style = ExpressiveButtonStyle.TONAL,
                            height = 40.dp,
                            onClick = { onShuffle(tracks) },
                        )
                    }
                }
            }
        }
        Spacer(Modifier.height(10.dp))

        when {
            detail.loading && tracks.isEmpty() -> Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                LoadingCard("Завантажуємо профіль виконавця…")
            }

            tracks.isEmpty() -> Box(modifier = Modifier.padding(horizontal = 20.dp)) {
                EmptyState(
                    icon = Icons.Rounded.Person,
                    title = "Треки не знайдено",
                    message = "Спробуйте пошук за іменем виконавця.",
                )
            }

            else -> LazyColumn(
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
                if (sections.isNotEmpty()) {
                    sections.forEach { section ->
                        val itemsAsTracks = section.items.map { it.toTrack() }.filter { it.videoId.isNotBlank() }
                        if (itemsAsTracks.isEmpty()) return@forEach
                        item(key = "sec-hdr:${section.key}") {
                            SectionHeader(
                                title = section.title,
                                trailing = formatTrackCount(itemsAsTracks.size),
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 8.dp),
                            )
                        }
                        itemsIndexed(
                            items = itemsAsTracks,
                            key = { idx, t -> "sec:${section.key}:$idx:${t.videoId}" },
                        ) { index, track ->
                            TrackListItem(
                                track = track,
                                isActive = player.mediaId == track.videoId,
                                isPlaying = player.isPlaying,
                                isFavorite = track.videoId in favoriteIds,
                                onClick = { onPlayTrack(itemsAsTracks, index) },
                                onToggleFavorite = { onToggleFavorite(track) },
                                onPlayNext = { onPlayNext(track) },
                                onAddToQueue = { onAddToQueue(track) },
                                onAddToPlaylist = { onAddToPlaylist(track) },
                                onOpenLyrics = { onOpenLyrics(itemsAsTracks, index) },
                            )
                        }
                    }
                } else {
                    itemsIndexed(tracks, key = { idx, t -> "$idx:${t.videoId}" }) { index, track ->
                        TrackListItem(
                            track = track,
                            isActive = player.mediaId == track.videoId,
                            isPlaying = player.isPlaying,
                            isFavorite = track.videoId in favoriteIds,
                            onClick = { onPlayTrack(tracks, index) },
                            onToggleFavorite = { onToggleFavorite(track) },
                            onPlayNext = { onPlayNext(track) },
                            onAddToQueue = { onAddToQueue(track) },
                            onAddToPlaylist = { onAddToPlaylist(track) },
                            onOpenLyrics = { onOpenLyrics(tracks, index) },
                        )
                    }
                }
            }
        }
    }
}
