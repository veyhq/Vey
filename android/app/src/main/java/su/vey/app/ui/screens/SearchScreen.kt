package su.vey.app.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteSweep
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.InputChip
import androidx.compose.material3.InputChipDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import su.vey.app.data.SearchFilter
import su.vey.app.data.Track
import su.vey.app.playback.PlayerUiState
import su.vey.app.ui.VeyViewModel
import su.vey.app.ui.components.EmptyState
import su.vey.app.ui.components.ErrorBanner
import su.vey.app.ui.components.ExpressiveFilterChip
import su.vey.app.ui.components.ExpressiveInputChip
import su.vey.app.ui.components.ExpressiveSearchBar
import su.vey.app.ui.components.LoadingCard
import su.vey.app.ui.components.PageTitle
import su.vey.app.ui.components.SectionHeader
import su.vey.app.ui.components.TrackListItem
import su.vey.app.ui.components.formatTrackCount

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SearchScreen(
    vm: VeyViewModel,
    player: PlayerUiState,
    favoriteIds: Set<String>,
    onOpenLyrics: (List<Track>, Int) -> Unit,
    onAddToPlaylist: (Track) -> Unit,
    onOpenArtist: (String) -> Unit,
    bottomInset: Dp = 0.dp,
) {
    val cs = MaterialTheme.colorScheme
    val state by vm.search.collectAsState()
    val recent by vm.recentSearches.collectAsState()
    var query by rememberSaveable { mutableStateOf(state.searchedQuery) }
    LaunchedEffect(state.performed, state.searchedQuery) {
        if (!state.performed && state.searchedQuery.isEmpty() && query.isNotEmpty() && !state.loading) {
            query = ""
        }
    }
    val focusManager = LocalFocusManager.current
    val submit: (String) -> Unit = { q ->
        focusManager.clearFocus()
        if (q.isNotBlank()) vm.search(q)
    }

    val filteredRemote = remember(state.results, state.filter) {
        when (state.filter) {
            SearchFilter.ALL -> state.results
            SearchFilter.SONGS -> state.results.filter { !it.hasVideo && (it.kind.isNullOrBlank() || it.kind == "song") }
            SearchFilter.VIDEOS -> state.results.filter { it.hasVideo || it.kind == "video" }
            SearchFilter.ALBUMS -> state.results.filter { it.album.isNotBlank() }.distinctBy { it.album.lowercase() }
            SearchFilter.ARTISTS -> state.results.filter { it.artist.isNotBlank() }.distinctBy { it.artist.lowercase() }
            SearchFilter.LOCAL -> emptyList()
        }
    }

    val showLocal = state.filter == SearchFilter.ALL || state.filter == SearchFilter.LOCAL

    Column(
        modifier = Modifier
            .fillMaxSize()
            .imePadding()
            .padding(top = 16.dp),
    ) {
        PageTitle(
            eyebrow = "Пошук",
            title = "Знайти музику",
            modifier = Modifier.padding(horizontal = 20.dp),
        )
        Spacer(Modifier.height(12.dp))

        // md3.io search bar: 56dp full pill, surface-container-high, 3dp focus ring
        ExpressiveSearchBar(
            value = query,
            onValueChange = { query = it },
            onSearch = { submit(query) },
            placeholder = "Пісня, виконавець або альбом",
            modifier = Modifier.padding(horizontal = 20.dp),
            onClear = {
                query = ""
                vm.clearSearch()
            },
        )

        Spacer(Modifier.height(6.dp))

        LazyRow(
            contentPadding = PaddingValues(horizontal = 20.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(SearchFilter.entries) { filter ->
                ExpressiveFilterChip(
                    selected = state.filter == filter,
                    onClick = { vm.setSearchFilter(filter) },
                    label = filter.label,
                )
            }
        }

        Spacer(Modifier.height(2.dp))

        if (!state.performed) {
            LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f),
                contentPadding = PaddingValues(
                    start = 20.dp,
                    end = 20.dp,
                    top = 8.dp,
                    bottom = 8.dp + bottomInset,
                ),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (recent.isNotEmpty()) {
                    item {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(
                                text = "Нещодавні запити",
                                style = MaterialTheme.typography.titleMedium,
                                color = cs.onSurface,
                            )
                            TextButton(onClick = { vm.clearRecentSearches() }) {
                                Icon(Icons.Rounded.DeleteSweep, contentDescription = null, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("Очистити")
                            }
                        }
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            recent.forEach { item ->
                                ExpressiveInputChip(
                                    label = item,
                                    leadingIcon = Icons.Rounded.History,
                                    trailingContentDescription = "Прибрати",
                                    onClick = {
                                        query = item
                                        submit(item)
                                    },
                                    onTrailingClick = { vm.removeRecentSearch(item) },
                                )
                            }
                        }
                    }
                }
                item {
                    EmptyState(
                        icon = Icons.Rounded.Search,
                        title = "Почніть пошук",
                        message = "Шукайте треки онлайн або серед завантажених аудіофайлів на вашому пристрої.",
                    )
                }
            }
            return@Column
        }

        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f),
            contentPadding = PaddingValues(bottom = 24.dp + bottomInset),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (state.loading) {
                item {
                    Box(modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp)) {
                        LoadingCard("Шукаємо «${state.searchedQuery}»…")
                    }
                }
            }

            if (state.error != null && state.filter != SearchFilter.LOCAL) {
                item {
                    Box(modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp)) {
                        ErrorBanner(
                            message = state.error.orEmpty(),
                            onRetry = { vm.retrySearch() },
                        )
                    }
                }
            }

            if (showLocal && state.localResults.isNotEmpty()) {
                item {
                    SectionHeader(
                        title = "На пристрої",
                        trailing = formatTrackCount(state.localResults.size),
                        modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
                    )
                }
                itemsIndexed(
                    items = state.localResults,
                    key = { _, t -> "loc:${t.videoId}" },
                ) { index, track ->
                    TrackListItem(
                        track = track,
                        isActive = player.mediaId == track.videoId,
                        isPlaying = player.isPlaying,
                        isFavorite = track.videoId in favoriteIds,
                        onClick = { vm.playList(state.localResults, index) },
                        onToggleFavorite = { vm.toggleFavorite(track) },
                        onPlayNext = { vm.playNext(track) },
                        onAddToQueue = { vm.addToQueue(track) },
                        onAddToPlaylist = { onAddToPlaylist(track) },
                        onOpenLyrics = { onOpenLyrics(state.localResults, index) },
                        onOpenArtist = onOpenArtist,
                        modifier = Modifier.padding(horizontal = 12.dp),
                    )
                }
            }

            if (state.filter != SearchFilter.LOCAL && filteredRemote.isNotEmpty()) {
                item {
                    SectionHeader(
                        title = "Результати з каталогу",
                        trailing = formatTrackCount(filteredRemote.size),
                        modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp),
                    )
                }
                itemsIndexed(
                    items = filteredRemote,
                    key = { _, track -> "rem:${track.videoId}" },
                ) { index, track ->
                    TrackListItem(
                        track = track,
                        isActive = player.mediaId == track.videoId,
                        isPlaying = player.isPlaying,
                        isFavorite = track.videoId in favoriteIds,
                        onClick = {
                            if (state.filter == SearchFilter.ARTISTS && track.artist.isNotBlank()) {
                                onOpenArtist(track.artist)
                            } else {
                                vm.playList(filteredRemote, index)
                            }
                        },
                        onToggleFavorite = { vm.toggleFavorite(track) },
                        onPlayNext = { vm.playNext(track) },
                        onAddToQueue = { vm.addToQueue(track) },
                        onAddToPlaylist = { onAddToPlaylist(track) },
                        onOpenLyrics = { onOpenLyrics(filteredRemote, index) },
                        onOpenArtist = onOpenArtist,
                        modifier = Modifier.padding(horizontal = 12.dp),
                    )
                }
            }

            val nothingShown = !state.loading &&
                (!showLocal || state.localResults.isEmpty()) &&
                (state.filter == SearchFilter.LOCAL || filteredRemote.isEmpty())
            if (nothingShown) {
                item {
                    Box(modifier = Modifier.padding(horizontal = 20.dp, vertical = 10.dp)) {
                        EmptyState(
                            icon = if (state.error != null) Icons.Rounded.ErrorOutline else Icons.Rounded.MusicNote,
                            title = "Нічого не знайдено",
                            message = "За запитом «${state.searchedQuery}» немає збігів у вибраній категорії.",
                            actionLabel = if (state.filter != SearchFilter.LOCAL) "Повторити" else null,
                            onAction = if (state.filter != SearchFilter.LOCAL) ({ vm.retrySearch() }) else null,
                        )
                    }
                }
            }
        }
    }
}
