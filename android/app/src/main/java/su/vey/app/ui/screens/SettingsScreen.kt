package su.vey.app.ui.screens

import androidx.activity.compose.BackHandler
import android.content.Intent
import android.media.audiofx.AudioEffect
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.DeleteSweep
import androidx.compose.material.icons.rounded.Equalizer
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import su.vey.app.data.LyricProviders
import su.vey.app.data.MiniPlayerStyle
import su.vey.app.data.PlayerBgStyle
import su.vey.app.data.SliderStyle
import su.vey.app.data.ThemeMode
import su.vey.app.lyrics.BraccatoTheme
import su.vey.app.ui.VeyViewModel
import su.vey.app.ui.components.Badge
import su.vey.app.ui.components.ExpressiveButton
import su.vey.app.ui.components.ExpressiveButtonStyle
import su.vey.app.ui.components.ExpressiveFilterChip
import su.vey.app.ui.components.ExpressiveIconButton
import su.vey.app.ui.components.ExpressiveSwitch
import su.vey.app.ui.components.PageTitle
import su.vey.app.ui.components.YtWebSignInDialog
import su.vey.app.ui.components.formatSpeed
import su.vey.app.ui.theme.previewColorsFor

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SettingsScreen(
    vm: VeyViewModel,
    onRequestAudioPermission: () -> Unit,
    onRequestNotificationPermission: () -> Unit,
    onBack: (() -> Unit)? = null,
    bottomInset: Dp = 0.dp,
) {
    if (onBack != null) {
        BackHandler(onBack = onBack)
    }
    val cs = MaterialTheme.colorScheme
    val isLight = cs.background.luminance() > 0.5f
    val okColor = if (isLight) Color(0xFF168052) else Color(0xFF34D399)
    val context = LocalContext.current
    val themeMode by vm.themeMode.collectAsState()
    val dynamicSeed by vm.dynamicArtSeed.collectAsState()
    val reducedMotion by vm.reducedMotion.collectAsState()
    val autoplay by vm.autoplay.collectAsState()
    val hasAudioPerm by vm.hasAudioPermission.collectAsState()
    val hasNotifPerm by vm.hasNotificationPermission.collectAsState()
    val localTracks by vm.library.localTracks.collectAsState()
    val localScanning by vm.library.localScanning.collectAsState()
    val playerState by vm.player.state.collectAsState()
    val lyricsTranslation by vm.lyricsTranslation.collectAsState()
    val lyricsRomanization by vm.lyricsRomanization.collectAsState()
    val lyricsProvider by vm.lyricsProvider.collectAsState()
    val lyricsOffsetMs by vm.lyricsOffsetMs.collectAsState()
    val sliderStyle by vm.sliderStyle.collectAsState()
    val playerBgStyle by vm.playerBgStyle.collectAsState()
    val miniPlayerStyle by vm.miniPlayerStyle.collectAsState()
    val braccatoThemeId by vm.braccatoThemeId.collectAsState()
    val mintStatus by vm.mintStatus.collectAsState()
    val isFastTubeReady = vm.isFastTubeNativeReady

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(cs.background)
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 32.dp + bottomInset),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onBack != null) {
                ExpressiveIconButton(
                    icon = Icons.AutoMirrored.Rounded.ArrowBack,
                    contentDescription = "Назад",
                    onClick = onBack,
                    size = 42.dp,
                )
                Spacer(Modifier.width(10.dp))
            }
            PageTitle(
                eyebrow = "Параметри",
                title = "Налаштування",
                modifier = Modifier.weight(1f),
            )
        }

        // ---- Appearance ----
        SettingsCard(title = "Вигляд") {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.Palette, contentDescription = null, tint = cs.primary, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                Text("Кольорова тема", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
            }
            Spacer(Modifier.height(10.dp))
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                ThemeMode.entries.chunked(2).forEach { pair ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        pair.forEach { mode ->
                            val selected = mode == themeMode
                            val (bg, surface, accent) = previewColorsFor(mode, dynamicSeed)
                            Row(
                                modifier = Modifier
                                    .weight(1f)
                                    .clip(RoundedCornerShape(16.dp))
                                    .background(if (selected) cs.primaryContainer else cs.surfaceContainerHigh)
                                    .border(
                                        width = if (selected) 2.dp else 1.dp,
                                        color = if (selected) cs.primary else cs.outlineVariant,
                                        shape = RoundedCornerShape(16.dp),
                                    )
                                    .clickable { vm.setThemeMode(mode) }
                                    .padding(10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                // Live mini swatch
                                Box(
                                    modifier = Modifier
                                        .size(30.dp)
                                        .clip(CircleShape)
                                        .background(bg)
                                        .border(1.dp, surface, CircleShape),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(14.dp)
                                            .clip(CircleShape)
                                            .background(accent),
                                    )
                                }
                                Spacer(Modifier.width(8.dp))
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = mode.label,
                                        color = if (selected) cs.onPrimaryContainer else cs.onSurface,
                                        style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold),
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = mode.subtitle,
                                        color = if (selected) cs.onPrimaryContainer.copy(alpha = 0.78f) else cs.onSurfaceVariant,
                                        style = MaterialTheme.typography.labelSmall,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                if (selected) {
                                    Icon(Icons.Rounded.Check, null, tint = cs.primary, modifier = Modifier.size(16.dp))
                                }
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.height(14.dp))
            SettingsSwitchRow(
                title = "Менше руху",
                subtitle = "Спрощує пружинні анімації інтерфейсу",
                checked = reducedMotion,
                onCheckedChange = { vm.setReducedMotion(it) },
            )
            Spacer(Modifier.height(14.dp))
            Text("Стиль фону плеєра", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                PlayerBgStyle.entries.forEach { st ->
                    ExpressiveFilterChip(
                        selected = st == playerBgStyle,
                        onClick = { vm.setPlayerBgStyle(st) },
                        label = st.label,
                        leadingIcon = if (st == playerBgStyle) Icons.Rounded.Check else null,
                    )
                }
            }
            Spacer(Modifier.height(10.dp))
            Text("Стиль повзунка", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
            Spacer(Modifier.height(6.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                SliderStyle.entries.forEach { st ->
                    ExpressiveFilterChip(
                        selected = st == sliderStyle,
                        onClick = { vm.setSliderStyle(st) },
                        label = st.label,
                        leadingIcon = if (st == sliderStyle) Icons.Rounded.Check else null,
                    )
                }
            }
            Spacer(Modifier.height(10.dp))
            Text("Стиль міні-плеєра", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
            Spacer(Modifier.height(6.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                MiniPlayerStyle.entries.forEach { st ->
                    ExpressiveFilterChip(
                        selected = st == miniPlayerStyle,
                        onClick = { vm.setMiniPlayerStyle(st) },
                        label = st.label,
                        leadingIcon = if (st == miniPlayerStyle) Icons.Rounded.Check else null,
                    )
                }
            }
        }

        // ---- Local Music & Permissions ----
        SettingsCard(title = "Локальна музика") {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Smartphone, contentDescription = null, tint = cs.primary, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(10.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text("Доступ до аудіофайлів", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
                    Text(
                        text = if (hasAudioPerm) "Надано · знайдено ${localTracks.size} треків" else "Потрібен для офлайн-відтворення",
                        style = MaterialTheme.typography.bodySmall,
                        color = cs.onSurfaceVariant,
                    )
                }
                if (!hasAudioPerm) {
                    ExpressiveButton(
                        text = "Надати",
                        style = ExpressiveButtonStyle.FILLED,
                        height = 36.dp,
                        onClick = onRequestAudioPermission,
                    )
                } else {
                    Badge(text = "Активно", color = okColor)
                }
            }
            Spacer(Modifier.height(10.dp))
            ExpressiveButton(
                text = if (localScanning) "Сканування…" else "Сканувати пристрій",
                icon = Icons.Rounded.Refresh,
                style = ExpressiveButtonStyle.TONAL,
                enabled = !localScanning,
                onClick = {
                    if (hasAudioPerm) vm.scanDeviceAudio()
                    else onRequestAudioPermission()
                },
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(12.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Notifications, contentDescription = null, tint = cs.primary, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(10.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text("Сповіщення медіаплеєра", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
                    Text(
                        text = if (hasNotifPerm) "Дозволено" else "Потрібен для керування в шторці",
                        style = MaterialTheme.typography.bodySmall,
                        color = cs.onSurfaceVariant,
                    )
                }
                if (!hasNotifPerm) {
                    ExpressiveButton(
                        text = "Дозволити",
                        style = ExpressiveButtonStyle.TONAL,
                        height = 36.dp,
                        onClick = onRequestNotificationPermission,
                    )
                } else {
                    Badge(text = "OK", color = okColor)
                }
            }
        }

        // ---- Playback ----
        SettingsCard(title = "Відтворення та Fast-Tube") {
            SettingsSwitchRow(
                title = "Автовідтворення",
                subtitle = "Радіо YouTube Music додає схожі треки, коли черга закінчується",
                checked = autoplay,
                onCheckedChange = { vm.setAutoplay(it) },
            )
            Spacer(Modifier.height(12.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("Рушій потоку YouTube Music", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
                    Text(
                        text = if (isFastTubeReady) "Fast-Tube C11 + WebView BotGuard PO-token" else "Прямі мобільні клієнти + WebView Mint",
                        style = MaterialTheme.typography.bodySmall,
                        color = cs.onSurfaceVariant,
                    )
                }
                Spacer(Modifier.width(8.dp))
                Badge(
                    text = mintStatus.label,
                    color = when (mintStatus) {
                        su.vey.app.data.MintEngineState.READY -> okColor
                        su.vey.app.data.MintEngineState.WARMING -> cs.primary
                        su.vey.app.data.MintEngineState.DEGRADED -> cs.error
                        su.vey.app.data.MintEngineState.COLD -> cs.onSurfaceVariant
                    },
                )
            }
            Spacer(Modifier.height(8.dp))
            ExpressiveButton(
                text = "Прогріти токени зараз",
                icon = Icons.Rounded.Refresh,
                style = ExpressiveButtonStyle.TONAL,
                height = 38.dp,
                onClick = { vm.prewarmEngineNow() },
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(10.dp))
            var showYtSignIn by remember { mutableStateOf(false) }
            var ytSignedIn by remember { mutableStateOf(vm.isYtSignedIn) }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                ExpressiveButton(
                    text = if (ytSignedIn) "YouTube: Увійшли (оновити)" else "Увійти в YouTube Music",
                    style = if (ytSignedIn) ExpressiveButtonStyle.TONAL else ExpressiveButtonStyle.FILLED,
                    height = 38.dp,
                    onClick = { showYtSignIn = true },
                    modifier = Modifier.weight(1f),
                )
                if (ytSignedIn) {
                    ExpressiveButton(
                        text = "Вийти",
                        style = ExpressiveButtonStyle.OUTLINED,
                        height = 38.dp,
                        onClick = {
                            val cm = android.webkit.CookieManager.getInstance()
                            cm.removeAllCookies { cm.flush() }
                            vm.setYtSessionCookie(null)
                            ytSignedIn = false
                        },
                    )
                }
            }
            if (showYtSignIn) {
                YtWebSignInDialog(
                    onDismiss = { showYtSignIn = false },
                    onSignedIn = { cookie ->
                        vm.setYtSessionCookie(cookie)
                        ytSignedIn = vm.isYtSignedIn
                        showYtSignIn = false
                    },
                )
            }
            Spacer(Modifier.height(12.dp))
            Text("Швидкість", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                listOf(0.75f, 1.0f, 1.25f, 1.5f, 2.0f).forEach { spd ->
                    val selected = kotlin.math.abs(playerState.playbackSpeed - spd) < 0.02f
                    ExpressiveFilterChip(
                        selected = selected,
                        onClick = { vm.setPlaybackSpeed(spd) },
                        label = formatSpeed(spd),
                        leadingIcon = if (selected) Icons.Rounded.Check else null,
                    )
                }
            }
            Spacer(Modifier.height(12.dp))
            ExpressiveButton(
                text = "Еквалайзер",
                icon = Icons.Rounded.Equalizer,
                style = ExpressiveButtonStyle.TONAL,
                height = 40.dp,
                onClick = {
                    try {
                        val intent = Intent(AudioEffect.ACTION_DISPLAY_AUDIO_EFFECT_CONTROL_PANEL).apply {
                            putExtra(AudioEffect.EXTRA_PACKAGE_NAME, context.packageName)
                            putExtra(AudioEffect.EXTRA_CONTENT_TYPE, AudioEffect.CONTENT_TYPE_MUSIC)
                        }
                        context.startActivity(intent)
                    } catch (_: Exception) {
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(8.dp))
            ExpressiveButton(
                text = "Очистити збережену чергу",
                icon = Icons.Rounded.DeleteSweep,
                style = ExpressiveButtonStyle.OUTLINED,
                height = 40.dp,
                onClick = { vm.clearQueue() },
                modifier = Modifier.fillMaxWidth(),
            )
        }

        // ---- Lyrics ----
        SettingsCard(title = "Слова пісень") {
            SettingsSwitchRow(
                title = "Переклад",
                subtitle = "Показувати переклад рядків, якщо доступно",
                checked = lyricsTranslation,
                onCheckedChange = { vm.setLyricsTranslation(it) },
            )
            Spacer(Modifier.height(10.dp))
            SettingsSwitchRow(
                title = "Романізація",
                subtitle = "Показувати латиницю для CJK та інших мов",
                checked = lyricsRomanization,
                onCheckedChange = { vm.setLyricsRomanization(it) },
            )
            Spacer(Modifier.height(12.dp))
            Text("Стиль анімації слів (Braccato)", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                BraccatoTheme.Presets.forEach { preset ->
                    val selected = preset.id.equals(braccatoThemeId, ignoreCase = true)
                    ExpressiveFilterChip(
                        selected = selected,
                        onClick = { vm.setBraccatoThemeId(preset.id) },
                        label = preset.label,
                        leadingIcon = if (selected) Icons.Rounded.Check else null,
                    )
                }
            }
            Spacer(Modifier.height(10.dp))
            Text("Бажаний провайдер", style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
            Spacer(Modifier.height(6.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                LyricProviders.forEach { p ->
                    val selected = p.equals(lyricsProvider, ignoreCase = true)
                    ExpressiveFilterChip(
                        selected = selected,
                        onClick = { vm.setLyricsProvider(p) },
                        label = p,
                        leadingIcon = if (selected) Icons.Rounded.Check else null,
                    )
                }
            }
            Spacer(Modifier.height(10.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "Зсув синхронізації: ${lyricsOffsetMs} мс",
                    style = MaterialTheme.typography.bodySmall,
                    color = cs.onSurfaceVariant,
                )
                ExpressiveButton(
                    text = "Скинути",
                    style = ExpressiveButtonStyle.TEXT,
                    height = 34.dp,
                    enabled = lyricsOffsetMs != 0L,
                    onClick = { vm.resetLyricsOffset() },
                )
            }
        }

        // ---- About ----
        SettingsCard(title = "Про застосунок") {
            Row(verticalAlignment = Alignment.CenterVertically) {
                androidx.compose.foundation.Image(
                    painter = androidx.compose.ui.res.painterResource(su.vey.app.R.drawable.vey_logo),
                    contentDescription = "Vey",
                    modifier = Modifier
                        .size(44.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color.White)
                        .padding(4.dp),
                )
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "Vey 0.5.0 · Автономний плеєр",
                        color = cs.onSurface,
                        style = MaterialTheme.typography.titleSmall,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = "Прямий доступ до YouTube Music, провайдерів текстів та локальних файлів.",
                        color = cs.onSurfaceVariant,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        }
    }
}

@Composable
private fun SettingsCard(
    title: String,
    content: @Composable () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val isLight = cs.background.luminance() > 0.5f
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(if (isLight) cs.surface.copy(alpha = 0.94f) else cs.surfaceContainerLow)
            .border(
                width = 1.dp,
                color = if (isLight) cs.outlineVariant.copy(alpha = 0.72f) else cs.outlineVariant.copy(alpha = 0.35f),
                shape = RoundedCornerShape(16.dp),
            )
            .padding(16.dp),
    ) {
        Text(
            text = title,
            color = cs.primary,
            style = MaterialTheme.typography.labelLarge,
        )
        Spacer(Modifier.height(10.dp))
        content()
    }
}

@Composable
private fun SettingsSwitchRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onCheckedChange(!checked) },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleSmall, color = cs.onSurface)
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
        }
        Spacer(Modifier.width(12.dp))
        ExpressiveSwitch(checked = checked, onCheckedChange = onCheckedChange)
    }
}
