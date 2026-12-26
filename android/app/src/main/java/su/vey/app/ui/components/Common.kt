package su.vey.app.ui.components

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistPlay
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material.icons.rounded.Videocam
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import coil.request.ImageRequest
import su.vey.app.data.Track
import su.vey.app.ui.theme.VeyMotion
import su.vey.app.ui.theme.isReducedMotion
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sin

fun formatTime(seconds: Double): String {
    if (!seconds.isFinite() || seconds < 0) return "0:00"
    val total = seconds.toLong()
    val h = total / 3600
    val m = (total % 3600) / 60
    val s = total % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
}

fun formatTimeMs(ms: Long): String = formatTime(ms / 1000.0)

fun formatTrackCount(count: Int): String {
    val mod10 = count % 10
    val mod100 = count % 100
    return when {
        mod10 == 1 && mod100 != 11 -> "$count трек"
        mod10 in 2..4 && (mod100 < 12 || mod100 > 14) -> "$count треки"
        else -> "$count треків"
    }
}

fun formatSpeed(speed: Float): String =
    "${"%.2f".format(speed).trimEnd('0').trimEnd('.')}×"

fun syncLabel(syncType: String): String = when (syncType.lowercase()) {
    "richsync" -> "Послівно"
    "wordsync" -> "Послівно"
    "synced" -> "Синхронізовано"
    "" -> "Текст"
    else -> syncType
}

fun gradientColors(seed: String): List<Color> {
    var hash = 0
    for (ch in seed) hash = hash * 31 + ch.code
    val hue = (abs(hash) % 360).toFloat()
    val hue2 = (hue + 48f) % 360f
    return listOf(Color.hsl(hue, 0.55f, 0.34f), Color.hsl(hue2, 0.62f, 0.18f))
}

@Composable
fun Artwork(
    url: String?,
    size: Dp,
    modifier: Modifier = Modifier,
    corner: Dp = 12.dp,
    circular: Boolean = false,
) {
    val shape = if (circular) CircleShape else RoundedCornerShape(corner)
    val cs = MaterialTheme.colorScheme
    Box(
        modifier = modifier
            .size(size)
            .clip(shape)
            .background(Brush.linearGradient(listOf(cs.surfaceContainerHighest, cs.surfaceContainer))),
        contentAlignment = Alignment.Center,
    ) {
        if (!url.isNullOrBlank()) {
            AsyncImage(
                model = ImageRequest.Builder(LocalContext.current)
                    .data(url)
                    .crossfade(true)
                    .build(),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Icon(
                imageVector = Icons.Rounded.MusicNote,
                contentDescription = null,
                tint = cs.onSurfaceVariant.copy(alpha = 0.6f),
                modifier = Modifier.size(size * 0.42f),
            )
        }
    }
}

@Composable
fun PlayingWaveformBadge(
    isPlaying: Boolean,
    tint: Color = MaterialTheme.colorScheme.primary,
    modifier: Modifier = Modifier,
) {
    val reduced = isReducedMotion
    val infinite = rememberInfiniteTransition(label = "wave")
    val p1 by infinite.animateFloat(
        initialValue = 0.3f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(460, easing = LinearEasing), RepeatMode.Reverse),
        label = "b1",
    )
    val p2 by infinite.animateFloat(
        initialValue = 0.9f,
        targetValue = 0.25f,
        animationSpec = infiniteRepeatable(tween(380, easing = LinearEasing), RepeatMode.Reverse),
        label = "b2",
    )
    val p3 by infinite.animateFloat(
        initialValue = 0.45f,
        targetValue = 0.95f,
        animationSpec = infiniteRepeatable(tween(520, easing = LinearEasing), RepeatMode.Reverse),
        label = "b3",
    )
    val heights = if (isPlaying && !reduced) listOf(p1, p2, p3) else listOf(0.55f, 0.9f, 0.4f)

    Row(
        modifier = modifier.size(width = 16.dp, height = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        heights.forEach { frac ->
            Box(
                modifier = Modifier
                    .width(3.dp)
                    .fillMaxHeight(frac.coerceIn(0.25f, 1f))
                    .clip(RoundedCornerShape(50))
                    .background(tint),
            )
        }
    }
}

@Composable
fun PageTitle(
    eyebrow: String,
    title: String,
    subtitle: String? = null,
    modifier: Modifier = Modifier,
    trailing: (@Composable () -> Unit)? = null,
) {
    val cs = MaterialTheme.colorScheme
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(50))
                    .background(cs.secondaryContainer)
                    .padding(horizontal = 10.dp, vertical = 3.dp),
            ) {
                Text(
                    text = eyebrow.uppercase(),
                    color = cs.onSecondaryContainer,
                    style = MaterialTheme.typography.labelSmall,
                    letterSpacing = 0.9.sp,
                )
            }
            Spacer(Modifier.height(8.dp))
            Text(
                text = title,
                color = cs.onBackground,
                style = MaterialTheme.typography.headlineLarge,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (!subtitle.isNullOrBlank()) {
                Spacer(Modifier.height(3.dp))
                Text(
                    text = subtitle,
                    color = cs.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 2,
                )
            }
        }
        if (trailing != null) {
            Spacer(Modifier.width(12.dp))
            trailing()
        }
    }
}

enum class ExpressiveButtonStyle { FILLED, TONAL, OUTLINED, TEXT }

@Composable
fun ExpressiveButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    style: ExpressiveButtonStyle = ExpressiveButtonStyle.TONAL,
    enabled: Boolean = true,
    height: Dp = 44.dp,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val corner by animateDpAsState(
        targetValue = if (pressed) 10.dp else height / 2,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "btnCorner",
    )
    val pressScale by animateFloatAsState(
        targetValue = if (pressed) 0.96f else 1f,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "btnPressScale",
    )
    val shape = RoundedCornerShape(corner)
    val bg = when (style) {
        ExpressiveButtonStyle.FILLED -> if (enabled) cs.primary else cs.surfaceContainerHighest
        ExpressiveButtonStyle.TONAL -> if (enabled) cs.secondaryContainer else cs.surfaceContainerHigh
        ExpressiveButtonStyle.OUTLINED -> Color.Transparent
        ExpressiveButtonStyle.TEXT -> Color.Transparent
    }
    val fg = when (style) {
        ExpressiveButtonStyle.FILLED -> if (enabled) cs.onPrimary else cs.onSurfaceVariant.copy(alpha = 0.6f)
        ExpressiveButtonStyle.TONAL -> if (enabled) cs.onSecondaryContainer else cs.onSurfaceVariant.copy(alpha = 0.6f)
        ExpressiveButtonStyle.OUTLINED -> if (enabled) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.5f)
        ExpressiveButtonStyle.TEXT -> if (enabled) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.5f)
    }
    val borderMod = if (style == ExpressiveButtonStyle.OUTLINED) {
        Modifier.border(1.dp, if (enabled) cs.outline else cs.outlineVariant, shape)
    } else Modifier

    Row(
        modifier = modifier
            .height(height)
            .graphicsLayer {
                scaleX = pressScale
                scaleY = pressScale
            }
            .clip(shape)
            .background(bg)
            .then(borderMod)
            .clickable(
                enabled = enabled,
                interactionSource = interactionSource,
                indication = ripple(color = fg.copy(alpha = 0.25f)),
                onClick = onClick,
            )
            .padding(horizontal = if (style == ExpressiveButtonStyle.TEXT) 10.dp else 18.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = fg, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(7.dp))
        }
        Text(
            text = text,
            color = fg,
            style = MaterialTheme.typography.labelLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

// Backward-compatible wrapper matching previous callsites.
@Composable
fun PillButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    primary: Boolean = false,
    enabled: Boolean = true,
) {
    ExpressiveButton(
        text = text,
        onClick = onClick,
        modifier = modifier,
        icon = icon,
        style = if (primary) ExpressiveButtonStyle.FILLED else ExpressiveButtonStyle.TONAL,
        enabled = enabled,
        height = 42.dp,
    )
}

@Composable
fun ExpressiveIconButton(
    icon: ImageVector,
    contentDescription: String?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    enabled: Boolean = true,
    size: Dp = 44.dp,
    containerColor: Color? = null,
    tint: Color? = null,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val corner by animateDpAsState(
        targetValue = when {
            pressed -> 12.dp
            selected -> 16.dp
            else -> size / 2
        },
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "iconCorner",
    )
    val bg by animateColorAsState(
        targetValue = containerColor ?: when {
            !enabled -> cs.surfaceContainerHigh.copy(alpha = 0.5f)
            selected -> cs.primaryContainer
            else -> cs.surfaceContainerHigh
        },
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "iconBg",
    )
    val fg by animateColorAsState(
        targetValue = tint ?: when {
            !enabled -> cs.onSurfaceVariant.copy(alpha = 0.45f)
            selected -> cs.onPrimaryContainer
            else -> cs.onSurface
        },
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "iconFg",
    )
    val pressScale by animateFloatAsState(
        targetValue = if (pressed) 0.9f else 1f,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "iconPressScale",
    )

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer {
                scaleX = pressScale
                scaleY = pressScale
            }
            .clip(RoundedCornerShape(corner))
            .background(bg)
            .clickable(
                enabled = enabled,
                interactionSource = interactionSource,
                indication = ripple(color = fg.copy(alpha = 0.25f)),
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        AnimatedContent(
            targetState = icon,
            transitionSpec = {
                (fadeIn(VeyMotion.fastEffects(reduced)) +
                    scaleIn(initialScale = 0.72f, animationSpec = VeyMotion.fastSpatial(reduced))) togetherWith
                    (fadeOut(VeyMotion.fastEffects(reduced)) +
                        scaleOut(targetScale = 0.72f, animationSpec = VeyMotion.fastSpatial(reduced)))
            },
            label = "iconSwap",
        ) { currentIcon ->
            Icon(
                imageVector = currentIcon,
                contentDescription = contentDescription,
                tint = fg,
                modifier = Modifier.size(size * 0.5f),
            )
        }
    }
}

@Composable
fun CircleIconButton(
    icon: ImageVector,
    contentDescription: String?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color? = null,
    background: Color? = null,
    enabled: Boolean = true,
    size: Dp = 44.dp,
) {
    ExpressiveIconButton(
        icon = icon,
        contentDescription = contentDescription,
        onClick = onClick,
        modifier = modifier,
        enabled = enabled,
        size = size,
        containerColor = background,
        tint = tint,
    )
}

@Composable
fun MorphingPlayFab(
    isPlaying: Boolean,
    isBuffering: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 72.dp,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val corner by animateDpAsState(
        targetValue = when {
            pressed -> 14.dp
            isPlaying -> 20.dp
            else -> size / 2
        },
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "fabCorner",
    )
    val bg by animateColorAsState(
        targetValue = if (enabled) {
            if (isPlaying) cs.primaryContainer else cs.primary
        } else {
            cs.surfaceContainerHighest
        },
        animationSpec = VeyMotion.defaultEffects(reduced),
        label = "fabBg",
    )
    val fg by animateColorAsState(
        targetValue = if (enabled) {
            if (isPlaying) cs.onPrimaryContainer else cs.onPrimary
        } else {
            cs.onSurfaceVariant
        },
        animationSpec = VeyMotion.defaultEffects(reduced),
        label = "fabFg",
    )
    val pressScale by animateFloatAsState(
        targetValue = if (pressed) 0.92f else 1f,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "fabPressScale",
    )

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer {
                scaleX = pressScale
                scaleY = pressScale
            }
            .clip(RoundedCornerShape(corner))
            .background(bg)
            .clickable(
                enabled = enabled,
                interactionSource = interactionSource,
                indication = ripple(color = fg.copy(alpha = 0.25f)),
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (isBuffering && enabled) {
            MorphingLoadingIndicator(
                size = 36.dp,
                contained = false,
                contentDescription = "Буферизація",
            )
        } else {
            AnimatedContent(
                targetState = isPlaying,
                transitionSpec = {
                    (fadeIn(VeyMotion.fastEffects(reduced)) +
                        scaleIn(initialScale = 0.7f, animationSpec = VeyMotion.fastSpatial(reduced))) togetherWith
                        (fadeOut(VeyMotion.fastEffects(reduced)) +
                            scaleOut(targetScale = 0.7f, animationSpec = VeyMotion.fastSpatial(reduced)))
                },
                label = "fabIcon",
            ) { playing ->
                Icon(
                    imageVector = if (playing) VeyIcons.Pause else VeyIcons.Play,
                    contentDescription = if (playing) "Пауза" else "Відтворити",
                    tint = fg,
                    modifier = Modifier.size(34.dp),
                )
            }
        }
    }
}

@Composable
fun ConnectedButtonGroup(
    options: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
    showCheckmark: Boolean = false,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        options.forEachIndexed { index, label ->
            val selected = index == selectedIndex
            val isFirst = index == 0
            val isLast = index == options.lastIndex
            val segInteraction = remember { MutableInteractionSource() }
            val segPressed by segInteraction.collectIsPressedAsState()
            val startCorner by animateDpAsState(
                targetValue = when {
                    segPressed -> 4.dp
                    selected -> 20.dp
                    isFirst -> 20.dp
                    else -> 8.dp
                },
                animationSpec = VeyMotion.fastSpatial(reduced),
                label = "cbgStart$index",
            )
            val endCorner by animateDpAsState(
                targetValue = when {
                    segPressed -> 4.dp
                    selected -> 20.dp
                    isLast -> 20.dp
                    else -> 8.dp
                },
                animationSpec = VeyMotion.fastSpatial(reduced),
                label = "cbgEnd$index",
            )
            val bg by animateColorAsState(
                targetValue = if (selected) cs.secondaryContainer else cs.surfaceContainerHigh,
                animationSpec = VeyMotion.fastEffects(reduced),
                label = "cbgBg$index",
            )
            val fg by animateColorAsState(
                targetValue = if (selected) cs.onSecondaryContainer else cs.onSurfaceVariant,
                animationSpec = VeyMotion.fastEffects(reduced),
                label = "cbgFg$index",
            )
            val shape = RoundedCornerShape(
                topStart = startCorner,
                bottomStart = startCorner,
                topEnd = endCorner,
                bottomEnd = endCorner,
            )

            Row(
                modifier = Modifier
                    .weight(1f)
                    .height(40.dp)
                    .clip(shape)
                    .background(bg)
                    .clickable(
                        interactionSource = segInteraction,
                        indication = ripple(color = fg.copy(alpha = 0.22f)),
                    ) { onSelect(index) }
                    .padding(horizontal = 6.dp),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (showCheckmark && selected) {
                    Icon(
                        imageVector = Icons.Rounded.Check,
                        contentDescription = null,
                        tint = fg,
                        modifier = Modifier.size(14.dp),
                    )
                    Spacer(Modifier.width(3.dp))
                }
                Text(
                    text = label,
                    color = fg,
                    style = MaterialTheme.typography.labelMedium.copy(
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                        letterSpacing = (-0.2).sp,
                    ),
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
fun ExpressiveSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val trackColor by animateColorAsState(
        targetValue = if (checked) cs.primary else cs.surfaceContainerHighest,
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "swTrack",
    )
    val borderColor by animateColorAsState(
        targetValue = if (checked) cs.primary else cs.outline,
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "swBorder",
    )
    val thumbColor by animateColorAsState(
        targetValue = if (checked) cs.onPrimary else cs.outline,
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "swThumb",
    )
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val thumbSize by animateDpAsState(
        targetValue = when {
            pressed -> 28.dp
            checked -> 24.dp
            else -> 16.dp
        },
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "swThumbSize",
    )
    val thumbOffset by animateDpAsState(
        targetValue = when {
            pressed && checked -> 22.dp
            pressed -> 2.dp
            checked -> 24.dp
            else -> 6.dp
        },
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "swThumbOffset",
    )

    Box(
        modifier = modifier
            .size(width = 52.dp, height = 32.dp)
            .clip(CircleShape)
            .background(trackColor)
            .border(2.dp, borderColor, CircleShape)
            .clickable(
                enabled = enabled,
                interactionSource = interactionSource,
                indication = ripple(color = thumbColor.copy(alpha = 0.25f)),
            ) { onCheckedChange(!checked) },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .padding(start = thumbOffset)
                .size(thumbSize)
                .clip(CircleShape)
                .background(thumbColor),
            contentAlignment = Alignment.Center,
        ) {
            if (checked) {
                Icon(
                    imageVector = Icons.Rounded.Check,
                    contentDescription = null,
                    tint = cs.primary,
                    modifier = Modifier.size(16.dp),
                )
            }
        }
    }
}

@Composable
fun ExpressiveSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    onValueChangeFinished: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    valueLabel: String? = null,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    var widthPx by remember { mutableFloatStateOf(1f) }
    var dragging by remember { mutableStateOf(false) }
    val clamped = value.coerceIn(0f, 1f)
    val activeColor = if (enabled) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.4f)
    val inactiveColor = cs.secondaryContainer.copy(alpha = 0.78f)
    val handleW by animateDpAsState(
        targetValue = if (dragging) 2.dp else 4.dp,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "sliderHandleW",
    )
    val handleH by animateDpAsState(
        targetValue = if (dragging) 40.dp else 36.dp,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "sliderHandleH",
    )

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(64.dp)
            .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                detectTapGestures { offset ->
                    val frac = (offset.x / widthPx).coerceIn(0f, 1f)
                    onValueChange(frac)
                    onValueChangeFinished()
                }
            }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                detectHorizontalDragGestures(
                    onDragStart = { offset ->
                        dragging = true
                        onValueChange((offset.x / widthPx).coerceIn(0f, 1f))
                    },
                    onHorizontalDrag = { change, _ ->
                        change.consume()
                        onValueChange((change.position.x / widthPx).coerceIn(0f, 1f))
                    },
                    onDragEnd = {
                        dragging = false
                        onValueChangeFinished()
                    },
                    onDragCancel = {
                        dragging = false
                        onValueChangeFinished()
                    },
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val trackH = 8.dp.toPx()
            val centerY = size.height * 0.68f
            val hw = handleW.toPx()
            val hh = handleH.toPx()
            val gap = 6.dp.toPx()
            val handleX = (clamped * (size.width - hw)) + hw / 2f
            val radius = CornerRadius(trackH / 2f, trackH / 2f)
            val stopR = 2.dp.toPx()
            val trackEnd = if (clamped < 0.995f) size.width - stopR * 2f - 4.dp.toPx() else size.width

            drawRoundRect(
                color = inactiveColor,
                topLeft = Offset(0f, centerY - trackH / 2f),
                size = Size(trackEnd, trackH),
                cornerRadius = radius,
            )

            val activeEnd = (handleX - hw / 2f - gap).coerceIn(0f, trackEnd)
            if (activeEnd > 0f) {
                drawRoundRect(
                    color = activeColor,
                    topLeft = Offset(0f, centerY - trackH / 2f),
                    size = Size(activeEnd, trackH),
                    cornerRadius = radius,
                )
            }

            if (clamped < 0.995f) {
                drawCircle(
                    color = if (enabled) cs.primary else activeColor,
                    radius = stopR,
                    center = Offset(size.width - stopR, centerY),
                )
            }

            drawRoundRect(
                color = activeColor,
                topLeft = Offset(handleX - hw / 2f, centerY - hh / 2f),
                size = Size(hw, hh),
                cornerRadius = CornerRadius(hw / 2f, hw / 2f),
            )
        }
        if (dragging && enabled) {
            val density = androidx.compose.ui.platform.LocalDensity.current
            val indicatorW = 48.dp
            val indicatorWpx = with(density) { indicatorW.toPx() }
            val x = (clamped * (widthPx - indicatorWpx)).coerceIn(0f, (widthPx - indicatorWpx).coerceAtLeast(0f))
            Surface(
                color = cs.inverseSurface,
                contentColor = cs.inverseOnSurface,
                shape = RoundedCornerShape(8.dp),
                tonalElevation = 2.dp,
                shadowElevation = 3.dp,
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .offset { IntOffset(x.roundToInt(), 0) }
                    .width(indicatorW)
                    .height(28.dp),
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Text(
                        text = valueLabel ?: "${(clamped * 100).roundToInt()}%",
                        style = MaterialTheme.typography.labelLarge,
                        color = cs.inverseOnSurface,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

/**
 * Metrolist / Material 3 Expressive wavy **SquigglySlider**.
 * Animates a smooth sinusoidal wave along the played portion while music is playing,
 * flattening gracefully when paused or disabled.
 */
@Composable
fun SquigglySlider(
    value: Float,
    isPlaying: Boolean,
    onValueChange: (Float) -> Unit,
    onValueChangeFinished: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    var widthPx by remember { mutableFloatStateOf(1f) }
    var dragging by remember { mutableStateOf(false) }
    val clamped = value.coerceIn(0f, 1f)
    val activeColor = if (enabled) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.4f)
    val inactiveColor = cs.onSurfaceVariant.copy(alpha = 0.24f)

    val infinite = rememberInfiniteTransition(label = "squiggle")
    val wavePhase by infinite.animateFloat(
        initialValue = 0f,
        targetValue = (2 * PI).toFloat(),
        animationSpec = infiniteRepeatable(tween(1700, easing = LinearEasing), RepeatMode.Restart),
        label = "squigglePhase",
    )
    val ampFraction by androidx.compose.animation.core.animateFloatAsState(
        targetValue = if (isPlaying && !dragging && !reduced && enabled) 1f else 0f,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "squiggleAmp",
    )
    val thumbRadius by animateDpAsState(
        targetValue = if (dragging) 9.dp else 6.dp,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "squiggleThumb",
    )

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(36.dp)
            .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                detectTapGestures { offset ->
                    val frac = (offset.x / widthPx).coerceIn(0f, 1f)
                    onValueChange(frac)
                    onValueChangeFinished()
                }
            }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                detectHorizontalDragGestures(
                    onDragStart = { offset ->
                        dragging = true
                        onValueChange((offset.x / widthPx).coerceIn(0f, 1f))
                    },
                    onHorizontalDrag = { change, _ ->
                        change.consume()
                        onValueChange((change.position.x / widthPx).coerceIn(0f, 1f))
                    },
                    onDragEnd = {
                        dragging = false
                        onValueChangeFinished()
                    },
                    onDragCancel = {
                        dragging = false
                        onValueChangeFinished()
                    },
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val centerY = size.height / 2f
            val strokePx = 3.5.dp.toPx()
            val maxAmpPx = 4.2.dp.toPx() * ampFraction
            val waveLengthPx = 34.dp.toPx()
            val thumbR = thumbRadius.toPx()
            val usableW = (size.width - thumbR * 2f).coerceAtLeast(1f)
            val thumbX = thumbR + clamped * usableW

            // Inactive straight track
            if (thumbX < size.width - thumbR) {
                drawLine(
                    color = inactiveColor,
                    start = Offset(thumbX + 4.dp.toPx(), centerY),
                    end = Offset(size.width - 2.dp.toPx(), centerY),
                    strokeWidth = strokePx,
                    cap = StrokeCap.Round,
                )
            }

            // Active wavy track
            val activeEnd = (thumbX - 4.dp.toPx()).coerceAtLeast(2.dp.toPx())
            if (activeEnd > 4.dp.toPx()) {
                val path = Path()
                val step = 3.dp.toPx()
                var x = 2.dp.toPx()
                var first = true
                while (x <= activeEnd) {
                    val edgeTaper = ((activeEnd - x) / 14.dp.toPx()).coerceIn(0f, 1f)
                    val y = centerY + sin((x / waveLengthPx) * (2f * PI.toFloat()) - wavePhase) * maxAmpPx * edgeTaper
                    if (first) {
                        path.moveTo(x, y)
                        first = false
                    } else {
                        path.lineTo(x, y)
                    }
                    x += step
                }
                path.lineTo(activeEnd, centerY)
                drawPath(
                    path = path,
                    color = activeColor,
                    style = Stroke(width = strokePx, cap = StrokeCap.Round),
                )
            }

            // Thumb
            drawCircle(
                color = activeColor,
                radius = thumbR,
                center = Offset(thumbX, centerY),
            )
        }
    }
}

/**
 * Slim minimal progress bar slider (Metrolist `SLIM` slider option).
 */
@Composable
fun SlimSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    onValueChangeFinished: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val cs = MaterialTheme.colorScheme
    var widthPx by remember { mutableFloatStateOf(1f) }
    val clamped = value.coerceIn(0f, 1f)
    val activeColor = if (enabled) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.4f)

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(30.dp)
            .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                detectTapGestures { offset ->
                    onValueChange((offset.x / widthPx).coerceIn(0f, 1f))
                    onValueChangeFinished()
                }
            }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                detectHorizontalDragGestures(
                    onDragStart = { offset -> onValueChange((offset.x / widthPx).coerceIn(0f, 1f)) },
                    onHorizontalDrag = { change, _ ->
                        change.consume()
                        onValueChange((change.position.x / widthPx).coerceIn(0f, 1f))
                    },
                    onDragEnd = { onValueChangeFinished() },
                    onDragCancel = { onValueChangeFinished() },
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val trackH = 4.dp.toPx()
            val cy = size.height / 2f
            val r = CornerRadius(trackH / 2f, trackH / 2f)
            drawRoundRect(
                color = cs.onSurfaceVariant.copy(alpha = 0.25f),
                topLeft = Offset(0f, cy - trackH / 2f),
                size = Size(size.width, trackH),
                cornerRadius = r,
            )
            if (clamped > 0f) {
                drawRoundRect(
                    color = activeColor,
                    topLeft = Offset(0f, cy - trackH / 2f),
                    size = Size(size.width * clamped, trackH),
                    cornerRadius = r,
                )
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TrackListItem(
    track: Track,
    isActive: Boolean,
    isPlaying: Boolean,
    isFavorite: Boolean,
    onClick: () -> Unit,
    onToggleFavorite: () -> Unit,
    onPlayNext: () -> Unit,
    onAddToQueue: () -> Unit,
    onAddToPlaylist: () -> Unit,
    onOpenLyrics: () -> Unit,
    modifier: Modifier = Modifier,
    showAlbum: Boolean = true,
    isSelected: Boolean = false,
    selectionMode: Boolean = false,
    onLongClick: (() -> Unit)? = null,
    onOpenArtist: ((String) -> Unit)? = null,
    onRemove: (() -> Unit)? = null,
    removeLabel: String = "Прибрати",
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    var menuOpen by remember { mutableStateOf(false) }
    val rowInteraction = remember { MutableInteractionSource() }
    val rowPressed by rowInteraction.collectIsPressedAsState()
    val rowScale by animateFloatAsState(
        targetValue = if (rowPressed) 0.98f else 1f,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "rowPressScale",
    )
    val bg by animateColorAsState(
        targetValue = when {
            isSelected -> cs.primaryContainer.copy(alpha = 0.65f)
            isActive -> cs.primaryContainer.copy(alpha = 0.45f)
            else -> Color.Transparent
        },
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "rowBg",
    )

    Row(
        modifier = modifier
            .fillMaxWidth()
            .graphicsLayer {
                scaleX = rowScale
                scaleY = rowScale
            }
            .clip(RoundedCornerShape(16.dp))
            .background(bg)
            .combinedClickable(
                interactionSource = rowInteraction,
                indication = ripple(color = cs.primary.copy(alpha = 0.18f)),
                onClick = onClick,
                onLongClick = onLongClick,
            )
            .padding(start = 8.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (selectionMode) {
            Box(
                modifier = Modifier
                    .padding(end = 10.dp)
                    .size(24.dp)
                    .clip(CircleShape)
                    .background(if (isSelected) cs.primary else Color.Transparent)
                    .border(2.dp, if (isSelected) cs.primary else cs.outline, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                if (isSelected) {
                    Icon(
                        Icons.Rounded.Check,
                        contentDescription = null,
                        tint = cs.onPrimary,
                        modifier = Modifier.size(15.dp),
                    )
                }
            }
        }
        Box(contentAlignment = Alignment.Center) {
            Artwork(url = track.thumbnailUrl, size = 52.dp, corner = 12.dp)
            if (isActive) {
                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color.Black.copy(alpha = 0.56f)),
                    contentAlignment = Alignment.Center,
                ) {
                    PlayingWaveformBadge(isPlaying = isPlaying, tint = Color.White)
                }
            }
        }
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = track.title.ifBlank { "Без назви" },
                    color = if (isActive) cs.primary else cs.onSurface,
                    style = MaterialTheme.typography.titleSmall.copy(
                        fontWeight = if (isActive) FontWeight.Bold else FontWeight.Medium,
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (track.isLocal) {
                    Spacer(Modifier.width(5.dp))
                    Icon(
                        imageVector = Icons.Rounded.Smartphone,
                        contentDescription = "Локальний файл",
                        tint = cs.primary.copy(alpha = 0.85f),
                        modifier = Modifier.size(13.dp),
                    )
                } else if (track.hasVideo) {
                    Spacer(Modifier.width(5.dp))
                    Icon(
                        imageVector = Icons.Rounded.Videocam,
                        contentDescription = "Відео",
                        tint = cs.onSurfaceVariant.copy(alpha = 0.8f),
                        modifier = Modifier.size(13.dp),
                    )
                }
            }
            val subtitle = buildString {
                append(track.artist.ifBlank { "Невідомий виконавець" })
                if (showAlbum && track.album.isNotBlank()) {
                    append(" · ")
                    append(track.album)
                }
            }
            Text(
                text = subtitle,
                color = cs.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (track.durationSecs > 0 && !selectionMode) {
            Spacer(Modifier.width(6.dp))
            Text(
                text = formatTime(track.durationSecs),
                color = cs.onSurfaceVariant.copy(alpha = 0.72f),
                style = MaterialTheme.typography.labelSmall,
            )
        }
        if (!selectionMode) {
            IconButton(onClick = onToggleFavorite, modifier = Modifier.size(38.dp)) {
                AnimatedContent(
                    targetState = isFavorite,
                    transitionSpec = {
                        (fadeIn(VeyMotion.fastEffects(reduced)) +
                            scaleIn(initialScale = 0.55f, animationSpec = VeyMotion.fastSpatial(reduced))) togetherWith
                            (fadeOut(VeyMotion.fastEffects(reduced)) +
                                scaleOut(targetScale = 0.55f, animationSpec = VeyMotion.fastSpatial(reduced)))
                    },
                    label = "rowFavorite",
                ) { fav ->
                    Icon(
                        imageVector = if (fav) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                        contentDescription = if (fav) "Прибрати з обраного" else "Додати в обране",
                        tint = if (fav) cs.primary else cs.onSurfaceVariant,
                        modifier = Modifier.size(19.dp),
                    )
                }
            }
            Box {
                IconButton(onClick = { menuOpen = true }, modifier = Modifier.size(36.dp)) {
                    Icon(
                        imageVector = Icons.Rounded.MoreVert,
                        contentDescription = "Більше дій",
                        tint = cs.onSurfaceVariant,
                        modifier = Modifier.size(19.dp),
                    )
                }
                DropdownMenu(
                    expanded = menuOpen,
                    onDismissRequest = { menuOpen = false },
                    containerColor = cs.surfaceContainerHigh,
                ) {
                    DropdownMenuItem(
                        text = { Text("Відтворити наступним") },
                        leadingIcon = { Icon(Icons.AutoMirrored.Rounded.PlaylistPlay, null, modifier = Modifier.size(18.dp)) },
                        onClick = {
                            menuOpen = false
                            onPlayNext()
                        },
                    )
                    DropdownMenuItem(
                        text = { Text("Додати в чергу") },
                        leadingIcon = { Icon(Icons.AutoMirrored.Rounded.QueueMusic, null, modifier = Modifier.size(18.dp)) },
                        onClick = {
                            menuOpen = false
                            onAddToQueue()
                        },
                    )
                    DropdownMenuItem(
                        text = { Text("Додати до плейлиста") },
                        leadingIcon = { Icon(Icons.Rounded.Add, null, modifier = Modifier.size(18.dp)) },
                        onClick = {
                            menuOpen = false
                            onAddToPlaylist()
                        },
                    )
                    if (onOpenArtist != null && track.artist.isNotBlank()) {
                        DropdownMenuItem(
                            text = { Text("Відкрити виконавця") },
                            leadingIcon = { Icon(Icons.Rounded.Person, null, modifier = Modifier.size(18.dp)) },
                            onClick = {
                                menuOpen = false
                                onOpenArtist(track.artist)
                            },
                        )
                    }
                    DropdownMenuItem(
                        text = { Text("Текст пісні") },
                        leadingIcon = { Icon(Icons.Rounded.Lyrics, null, modifier = Modifier.size(18.dp)) },
                        onClick = {
                            menuOpen = false
                            onOpenLyrics()
                        },
                    )
                    if (onRemove != null) {
                        DropdownMenuItem(
                            text = { Text(removeLabel, color = cs.error) },
                            leadingIcon = { Icon(Icons.Rounded.Delete, null, tint = cs.error, modifier = Modifier.size(18.dp)) },
                            onClick = {
                                menuOpen = false
                                onRemove()
                            },
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun AlphabetIndexRail(
    letters: List<Char>,
    onSelectLetter: (Char) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (letters.isEmpty()) return
    val cs = MaterialTheme.colorScheme
    var activeLetter by remember { mutableStateOf<Char?>(null) }
    var railHeight by remember { mutableFloatStateOf(1f) }

    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (activeLetter != null) {
            Surface(
                color = cs.primaryContainer,
                contentColor = cs.onPrimaryContainer,
                shape = CircleShape,
                tonalElevation = 6.dp,
                modifier = Modifier
                    .padding(end = 8.dp)
                    .size(44.dp),
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Text(
                        text = activeLetter.toString(),
                        style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                    )
                }
            }
        }
        Column(
            modifier = Modifier
                .clip(RoundedCornerShape(50))
                .background(cs.surfaceContainerHigh.copy(alpha = 0.72f))
                .padding(vertical = 6.dp, horizontal = 3.dp)
                .onSizeChanged { railHeight = it.height.toFloat().coerceAtLeast(1f) }
                .pointerInput(letters) {
                    detectVerticalDragGestures(
                        onDragStart = { offset ->
                            val idx = ((offset.y / railHeight) * letters.size).roundToInt()
                                .coerceIn(0, letters.lastIndex)
                            val ch = letters[idx]
                            activeLetter = ch
                            onSelectLetter(ch)
                        },
                        onVerticalDrag = { change, _ ->
                            change.consume()
                            val idx = ((change.position.y / railHeight) * letters.size).roundToInt()
                                .coerceIn(0, letters.lastIndex)
                            val ch = letters[idx]
                            if (ch != activeLetter) {
                                activeLetter = ch
                                onSelectLetter(ch)
                            }
                        },
                        onDragEnd = { activeLetter = null },
                        onDragCancel = { activeLetter = null },
                    )
                }
                .pointerInput(letters) {
                    detectTapGestures { offset ->
                        val idx = ((offset.y / railHeight) * letters.size).roundToInt()
                            .coerceIn(0, letters.lastIndex)
                        val ch = letters[idx]
                        onSelectLetter(ch)
                    }
                },
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(1.dp),
        ) {
            letters.forEach { ch ->
                Text(
                    text = ch.toString(),
                    color = if (activeLetter == ch) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.8f),
                    fontSize = 9.5.sp,
                    fontWeight = if (activeLetter == ch) FontWeight.Bold else FontWeight.Medium,
                    lineHeight = 11.sp,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.width(16.dp),
                )
            }
        }
    }
}

@Composable
fun EmptyState(
    icon: ImageVector,
    title: String,
    message: String,
    modifier: Modifier = Modifier,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    val cs = MaterialTheme.colorScheme
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(24.dp))
            .background(cs.surfaceContainerLow)
            .padding(horizontal = 24.dp, vertical = 34.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(
            modifier = Modifier
                .size(56.dp)
                .clip(RoundedCornerShape(18.dp))
                .background(cs.secondaryContainer),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = cs.onSecondaryContainer, modifier = Modifier.size(28.dp))
        }
        Spacer(Modifier.height(6.dp))
        Text(title, color = cs.onSurface, style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
        Text(
            text = message,
            color = cs.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
            textAlign = TextAlign.Center,
            lineHeight = 19.sp,
        )
        if (actionLabel != null && onAction != null) {
            Spacer(Modifier.height(10.dp))
            ExpressiveButton(
                text = actionLabel,
                onClick = onAction,
                style = ExpressiveButtonStyle.FILLED,
            )
        }
    }
}

@Composable
fun SectionHeader(
    title: String,
    trailing: String? = null,
    modifier: Modifier = Modifier,
    onAction: (() -> Unit)? = null,
) {
    val cs = MaterialTheme.colorScheme
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = title,
            color = cs.onBackground,
            style = MaterialTheme.typography.titleLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (trailing != null) {
            val mod = if (onAction != null) Modifier.clip(CircleShape).clickable(onClick = onAction).padding(horizontal = 8.dp, vertical = 4.dp) else Modifier
            Text(
                text = trailing,
                color = if (onAction != null) cs.primary else cs.onSurfaceVariant,
                style = MaterialTheme.typography.labelMedium,
                modifier = mod,
            )
        }
    }
}

@Composable
fun Hairline(modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(1.dp)
            .background(MaterialTheme.colorScheme.outlineVariant),
    )
}

@Composable
fun Badge(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.primary,
) {
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(50))
            .background(color.copy(alpha = 0.16f))
            .padding(horizontal = 10.dp, vertical = 4.dp),
    ) {
        Text(
            text = text,
            color = color,
            style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
        )
    }
}
