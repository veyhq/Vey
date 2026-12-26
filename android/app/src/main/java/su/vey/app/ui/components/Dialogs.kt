package su.vey.app.ui.components

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.automirrored.rounded.PlaylistPlay
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import su.vey.app.data.Playlist
import su.vey.app.data.Track

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AddToPlaylistSheet(
    track: Track? = null,
    trackCount: Int = 1,
    playlists: List<Playlist>,
    onDismiss: () -> Unit,
    onSelect: (Playlist) -> Unit,
    onCreateNew: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        containerColor = cs.surfaceContainerLow,
        contentColor = cs.onSurface,
        sheetMaxWidth = 640.dp,
        scrimColor = Color.Black.copy(alpha = 0.32f),
        dragHandle = { ExpressiveBottomSheetHandle() },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 24.dp, end = 24.dp, bottom = 28.dp),
        ) {
            Text(
                text = "Додати до плейлиста",
                style = MaterialTheme.typography.headlineSmall,
                color = cs.onSurface,
            )
            Spacer(Modifier.height(4.dp))
            val subtitle = if (track != null) {
                buildString {
                    append(track.title.ifBlank { "Без назви" })
                    if (track.artist.isNotBlank()) {
                        append(" · ")
                        append(track.artist)
                    }
                }
            } else {
                "Вибрано: ${formatTrackCount(trackCount)}"
            }
            Text(
                text = subtitle,
                color = cs.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(14.dp))

            if (playlists.isEmpty()) {
                Text(
                    text = "Плейлистів ще немає. Створіть перший — треки додадуться автоматично.",
                    color = cs.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium,
                )
            } else {
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 320.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    items(playlists, key = { it.id }) { playlist ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(16.dp))
                                .clickable { onSelect(playlist) }
                                .padding(horizontal = 10.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(40.dp)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(cs.primaryContainer),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = Icons.AutoMirrored.Rounded.PlaylistPlay,
                                    contentDescription = null,
                                    tint = cs.onPrimaryContainer,
                                    modifier = Modifier.size(22.dp),
                                )
                            }
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = playlist.title,
                                    color = cs.onSurface,
                                    style = MaterialTheme.typography.titleSmall,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = formatTrackCount(playlist.trackIds.size),
                                    color = cs.onSurfaceVariant,
                                    style = MaterialTheme.typography.bodySmall,
                                )
                            }
                            Icon(
                                imageVector = Icons.Rounded.Add,
                                contentDescription = null,
                                tint = cs.onSurfaceVariant,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                }
                Spacer(Modifier.height(10.dp))
                Hairline()
                Spacer(Modifier.height(12.dp))
            }

            ExpressiveButton(
                text = "Створити новий плейлист",
                onClick = onCreateNew,
                modifier = Modifier.fillMaxWidth(),
                icon = Icons.Rounded.Add,
                style = if (playlists.isEmpty()) ExpressiveButtonStyle.FILLED else ExpressiveButtonStyle.TONAL,
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TrackActionsSheet(
    track: Track,
    isFavorite: Boolean,
    onDismiss: () -> Unit,
    onToggleFavorite: () -> Unit,
    onPlayNext: () -> Unit,
    onAddToQueue: () -> Unit,
    onAddToPlaylist: () -> Unit,
    onOpenArtist: (() -> Unit)? = null,
    onOpenLyrics: () -> Unit,
    onRemove: (() -> Unit)? = null,
    removeLabel: String = "Прибрати",
) {
    val cs = MaterialTheme.colorScheme
    val context = LocalContext.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        containerColor = cs.surfaceContainerLow,
        contentColor = cs.onSurface,
        sheetMaxWidth = 640.dp,
        scrimColor = Color.Black.copy(alpha = 0.32f),
        dragHandle = { ExpressiveBottomSheetHandle() },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 24.dp, end = 24.dp, bottom = 28.dp),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Artwork(url = track.thumbnailUrl, size = 52.dp, corner = 12.dp)
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = track.title.ifBlank { "Без назви" },
                        color = cs.onSurface,
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = listOf(track.artist, track.album).filter { it.isNotBlank() }.joinToString(" · "),
                        color = cs.onSurfaceVariant,
                        style = MaterialTheme.typography.bodySmall,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Spacer(Modifier.height(10.dp))
            Hairline()
            Spacer(Modifier.height(6.dp))

            SheetActionRow(
                icon = if (isFavorite) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                label = if (isFavorite) "Прибрати з обраного" else "Додати в обране",
                tint = if (isFavorite) cs.primary else cs.onSurface,
                onClick = { onDismiss(); onToggleFavorite() },
            )
            SheetActionRow(
                icon = Icons.AutoMirrored.Rounded.PlaylistPlay,
                label = "Відтворити наступним",
                onClick = { onDismiss(); onPlayNext() },
            )
            SheetActionRow(
                icon = Icons.AutoMirrored.Rounded.QueueMusic,
                label = "Додати в чергу",
                onClick = { onDismiss(); onAddToQueue() },
            )
            SheetActionRow(
                icon = Icons.AutoMirrored.Rounded.PlaylistAdd,
                label = "Додати до плейлиста",
                onClick = { onDismiss(); onAddToPlaylist() },
            )
            if (onOpenArtist != null && track.artist.isNotBlank()) {
                SheetActionRow(
                    icon = Icons.Rounded.Person,
                    label = "Відкрити виконавця: ${track.artist}",
                    onClick = { onDismiss(); onOpenArtist() },
                )
            }
            SheetActionRow(
                icon = Icons.Rounded.Lyrics,
                label = "Текст пісні",
                onClick = { onDismiss(); onOpenLyrics() },
            )
            SheetActionRow(
                icon = Icons.Rounded.Share,
                label = "Поділитися",
                onClick = {
                    onDismiss()
                    shareTrack(context, track)
                },
            )
            if (onRemove != null) {
                SheetActionRow(
                    icon = Icons.Rounded.Delete,
                    label = removeLabel,
                    tint = cs.error,
                    onClick = { onDismiss(); onRemove() },
                )
            }
        }
    }
}

@Composable
private fun SheetActionRow(
    icon: ImageVector,
    label: String,
    tint: Color = MaterialTheme.colorScheme.onSurface,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(14.dp))
        Text(
            text = label,
            color = tint,
            style = MaterialTheme.typography.bodyLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun SpeedSheet(
    currentSpeed: Float,
    onDismiss: () -> Unit,
    onSelectSpeed: (Float) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        containerColor = cs.surfaceContainerLow,
        contentColor = cs.onSurface,
        sheetMaxWidth = 640.dp,
        scrimColor = Color.Black.copy(alpha = 0.32f),
        dragHandle = { ExpressiveBottomSheetHandle() },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 24.dp, end = 24.dp, bottom = 28.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.Speed, contentDescription = null, tint = cs.primary, modifier = Modifier.size(22.dp))
                Spacer(Modifier.width(10.dp))
                Text("Швидкість відтворення", style = MaterialTheme.typography.headlineSmall, color = cs.onSurface)
            }
            Spacer(Modifier.height(14.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                listOf(0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 1.75f, 2.0f).forEach { spd ->
                    val selected = kotlin.math.abs(currentSpeed - spd) < 0.02f
                    ExpressiveButton(
                        text = formatSpeed(spd),
                        icon = if (selected) Icons.Rounded.Check else null,
                        onClick = { onSelectSpeed(spd); onDismiss() },
                        style = if (selected) ExpressiveButtonStyle.FILLED else ExpressiveButtonStyle.TONAL,
                        height = 42.dp,
                    )
                }
            }
        }
    }
}

@Composable
fun CreatePlaylistDialog(
    pendingTrackTitle: String?,
    onDismiss: () -> Unit,
    onCreate: (String, (Boolean) -> Unit) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    var title by rememberSaveable { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var submitting by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = { if (!submitting) onDismiss() },
        containerColor = cs.surfaceContainerHigh,
        shape = RoundedCornerShape(28.dp),
        title = {
            Text(
                text = if (pendingTrackTitle != null) "Новий плейлист" else "Створити плейлист",
                color = cs.onSurface,
                style = MaterialTheme.typography.headlineSmall,
            )
        },
        text = {
            Column {
                if (pendingTrackTitle != null) {
                    Text(
                        text = "«$pendingTrackTitle» буде додано автоматично.",
                        color = cs.onSurfaceVariant,
                        style = MaterialTheme.typography.bodySmall,
                    )
                    Spacer(Modifier.height(10.dp))
                }
                OutlinedTextField(
                    value = title,
                    onValueChange = {
                        title = it
                        if (error != null) error = null
                    },
                    modifier = Modifier.fillMaxWidth(),
                    enabled = !submitting,
                    singleLine = true,
                    placeholder = { Text("Наприклад: Нічні поїздки") },
                    isError = error != null,
                    shape = RoundedCornerShape(16.dp),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = cs.primary,
                        unfocusedBorderColor = cs.outline,
                    ),
                )
                if (error != null) {
                    Spacer(Modifier.height(6.dp))
                    Text(text = error.orEmpty(), color = cs.error, style = MaterialTheme.typography.bodySmall)
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !submitting,
                onClick = {
                    val clean = title.trim()
                    if (clean.isEmpty()) {
                        error = "Введіть назву плейлиста"
                    } else {
                        submitting = true
                        onCreate(clean) { success ->
                            submitting = false
                            if (success) title = ""
                        }
                    }
                },
            ) {
                if (submitting) {
                    WavyCircularProgressIndicator(progress = null, size = 24.dp, strokeWidth = 3.dp, amplitude = 1.dp, wavelength = 18.dp)
                } else {
                    Text("Створити", color = cs.primary, fontWeight = FontWeight.SemiBold)
                }
            }
        },
        dismissButton = {
            TextButton(enabled = !submitting, onClick = onDismiss) {
                Text("Скасувати", color = cs.onSurfaceVariant)
            }
        },
    )
}

@Composable
fun RenamePlaylistDialog(
    currentTitle: String,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    var title by rememberSaveable(currentTitle) { mutableStateOf(currentTitle) }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = cs.surfaceContainerHigh,
        shape = RoundedCornerShape(28.dp),
        title = { Text("Перейменувати плейлист", style = MaterialTheme.typography.headlineSmall) },
        text = {
            OutlinedTextField(
                value = title,
                onValueChange = { title = it },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(16.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = cs.primary,
                    unfocusedBorderColor = cs.outline,
                ),
            )
        },
        confirmButton = {
            TextButton(
                enabled = title.trim().isNotEmpty(),
                onClick = { onConfirm(title.trim()) },
            ) {
                Text("Зберегти", color = cs.primary, fontWeight = FontWeight.SemiBold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Скасувати", color = cs.onSurfaceVariant)
            }
        },
    )
}

@Composable
fun ConfirmDeleteDialog(
    title: String,
    message: String,
    confirmLabel: String = "Видалити",
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = cs.surfaceContainerHigh,
        shape = RoundedCornerShape(28.dp),
        title = { Text(title, style = MaterialTheme.typography.headlineSmall) },
        text = { Text(message, color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium) },
        confirmButton = {
            TextButton(onClick = onConfirm) {
                Text(confirmLabel, color = cs.error, fontWeight = FontWeight.SemiBold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Скасувати", color = cs.onSurfaceVariant)
            }
        },
    )
}

@Composable
fun ImportPlaylistDialog(
    onDismiss: () -> Unit,
    onImport: (String, String, (Boolean) -> Unit) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    var title by rememberSaveable { mutableStateOf("") }
    var query by rememberSaveable { mutableStateOf("") }
    var loading by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = { if (!loading) onDismiss() },
        containerColor = cs.surfaceContainerHigh,
        shape = RoundedCornerShape(28.dp),
        title = { Text("Імпорт плейлиста", style = MaterialTheme.typography.headlineSmall) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    "Введіть тему або посилання на добірку — Vey підбере треки через каталог.",
                    color = cs.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall,
                )
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    enabled = !loading,
                    singleLine = true,
                    placeholder = { Text("Назва плейлиста") },
                    shape = RoundedCornerShape(16.dp),
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    enabled = !loading,
                    singleLine = true,
                    placeholder = { Text("Запит або URL") },
                    shape = RoundedCornerShape(16.dp),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            TextButton(
                enabled = !loading && query.isNotBlank(),
                onClick = {
                    loading = true
                    onImport(title, query) { ok ->
                        loading = false
                        if (ok) onDismiss()
                    }
                },
            ) {
                if (loading) {
                    WavyCircularProgressIndicator(progress = null, size = 24.dp, strokeWidth = 3.dp, amplitude = 1.dp, wavelength = 18.dp)
                } else {
                    Text("Імпортувати", color = cs.primary, fontWeight = FontWeight.SemiBold)
                }
            }
        },
        dismissButton = {
            TextButton(enabled = !loading, onClick = onDismiss) {
                Text("Скасувати", color = cs.onSurfaceVariant)
            }
        },
    )
}

@android.annotation.SuppressLint("SetJavaScriptEnabled")
@Composable
fun YtWebSignInDialog(
    onDismiss: () -> Unit,
    onSignedIn: (String) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    var status by remember { mutableStateOf("Увійдіть у свій акаунт Google / YouTube Music нижче") }
    val cm = remember { android.webkit.CookieManager.getInstance() }
    var webViewRef by remember { mutableStateOf<android.webkit.WebView?>(null) }

    fun collectCookieHeader(): String? {
        val yt = cm.getCookie("https://music.youtube.com").orEmpty()
        val www = cm.getCookie("https://www.youtube.com").orEmpty()
        val merged = linkedMapOf<String, String>()
        for (raw in listOf(www, yt)) {
            for (part in raw.split(';')) {
                val t = part.trim()
                val eq = t.indexOf('=')
                if (eq > 0) merged[t.substring(0, eq).trim()] = t.substring(eq + 1).trim()
            }
        }
        if (!merged.containsKey("SAPISID") && !merged.containsKey("__Secure-3PAPISID")) return null
        return merged.entries.joinToString("; ") { "${it.key}=${it.value}" }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = cs.surfaceContainerHigh,
        shape = RoundedCornerShape(24.dp),
        title = { Text("Вхід у YouTube Music", style = MaterialTheme.typography.titleMedium) },
        text = {
            Column(modifier = Modifier.fillMaxWidth()) {
                Text(status, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
                Spacer(Modifier.height(8.dp))
                androidx.compose.ui.viewinterop.AndroidView(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(380.dp),
                    factory = { ctx ->
                        android.webkit.WebView(ctx).apply {
                            cm.setAcceptCookie(true)
                            cm.setAcceptThirdPartyCookies(this, true)
                            settings.javaScriptEnabled = true
                            settings.domStorageEnabled = true
                            webViewClient = object : android.webkit.WebViewClient() {
                                override fun onPageFinished(view: android.webkit.WebView?, url: String?) {
                                    cm.flush()
                                    val cookie = collectCookieHeader()
                                    if (cookie != null) {
                                        status = "Сесію знайдено — натисніть «Зберегти»"
                                    }
                                }
                            }
                            loadUrl("https://music.youtube.com/")
                            webViewRef = this
                        }
                    },
                    onRelease = { view ->
                        view.destroy()
                        if (webViewRef === view) webViewRef = null
                    },
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    cm.flush()
                    val cookie = collectCookieHeader()
                    if (cookie != null) {
                        onSignedIn(cookie)
                    } else {
                        status = "Ще немає SAPISID — завершіть вхід у YouTube Music."
                    }
                },
            ) {
                Text("Зберегти", color = cs.primary, fontWeight = FontWeight.SemiBold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Скасувати", color = cs.onSurfaceVariant)
            }
        },
    )
}

fun shareTrack(context: Context, track: Track) {
    val url = if (!track.isLocal && track.videoId.length == 11) {
        "https://music.youtube.com/watch?v=${track.videoId}"
    } else {
        ""
    }
    val heading = listOf(track.title, track.artist)
        .filter { it.isNotBlank() }
        .joinToString(" — ")
    val body = listOf(heading, url)
        .filter { it.isNotBlank() }
        .joinToString("\n")
    if (body.isBlank()) return
    val intent = Intent(Intent.ACTION_SEND).apply {
        type = "text/plain"
        putExtra(Intent.EXTRA_TEXT, body)
        putExtra(Intent.EXTRA_SUBJECT, track.title)
    }
    runCatching {
        context.startActivity(Intent.createChooser(intent, "Поділитися треком"))
    }
}
