package su.vey.app.ui.components

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import coil.request.ImageRequest
import su.vey.app.data.MiniPlayerStyle
import su.vey.app.playback.PlayerUiState
import su.vey.app.ui.theme.VeyMotion
import su.vey.app.ui.theme.isReducedMotion
import kotlin.math.roundToInt

/**
 * Refined Metrolist-style floating pill MiniPlayer:
 * - Clean floating capsule (`CircleShape`) with crisp elevation & subtle translucent border
 * - Smooth artwork-tinted backdrop (downsampled blur works on ALL Android APIs!)
 * - Circular album art wrapped by a smooth radial progress ring
 * - Overlaid Play / Pause icon right on the artwork (toggles directly)
 * - Clean title + artist + subtle Next icon (no button stack)
 * - Swipe left/right to skip track, swipe up to open full player
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun MiniPlayer(
    player: PlayerUiState,
    onOpen: () -> Unit,
    onOpenQueue: () -> Unit,
    onOpenMenu: (() -> Unit)? = null,
    onTogglePlayPause: () -> Unit,
    onNext: () -> Unit,
    onPrevious: () -> Unit,
    modifier: Modifier = Modifier,
    style: MiniPlayerStyle = MiniPlayerStyle.FLOATING,
) {
    val cs = MaterialTheme.colorScheme
    val isLight = cs.background.luminance() > 0.5f
    val reduced = isReducedMotion
    val progress = if (player.durationMs > 0) {
        (player.positionMs.toFloat() / player.durationMs.toFloat()).coerceIn(0f, 1f)
    } else {
        0f
    }
    val animatedProgress by animateFloatAsState(
        targetValue = progress,
        animationSpec = tween(durationMillis = if (reduced) 0 else 480, easing = LinearEasing),
        label = "miniProgress",
    )

    var dragX by remember { mutableFloatStateOf(0f) }
    val animatedX by animateFloatAsState(
        targetValue = dragX,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "miniDragX",
    )

    val isBlur = style == MiniPlayerStyle.BLUR
    val isCompact = style == MiniPlayerStyle.COMPACT
    val barHeight = if (isCompact) 54.dp else 64.dp
    val artSize = if (isCompact) 42.dp else 50.dp
    val isS = android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S

    // Liquid-glass pill: no opaque Surface fill — blurred artwork wash + low-alpha
    // tinted gradient + specular edge, so scrolling content stays visible through the
    // bar like the reference photo.
    val glassTint = if (isLight) Color(0xFFF8FAFF) else cs.surfaceContainerHigh
    val glassStart = when {
        isCompact -> if (isLight) 0.78f else 0.42f
        isBlur -> if (isLight) 0.62f else 0.16f
        else -> if (isLight) 0.68f else 0.18f
    }
    val glassEnd = when {
        isCompact -> if (isLight) 0.90f else 0.58f
        isBlur -> if (isLight) 0.78f else 0.28f
        else -> if (isLight) 0.84f else 0.32f
    }
    val glassMid = (glassStart + glassEnd) / 2f
    val borderBrush = Brush.linearGradient(
        colors = if (isLight) {
            listOf(
                Color.White.copy(alpha = 0.98f),
                cs.primary.copy(alpha = 0.18f),
                cs.outlineVariant.copy(alpha = 0.65f),
            )
        } else {
            listOf(
                Color.White.copy(alpha = 0.36f),
                Color.White.copy(alpha = 0.06f),
                Color.White.copy(alpha = 0.20f),
            )
        },
    )
    val artAlpha = when {
        isCompact -> if (isLight) 0.22f else 0.55f
        isBlur -> if (isLight) 0.26f else 0.48f
        else -> if (isLight) 0.18f else 0.34f
    }
    val artBlur = if (isBlur) 32.dp else 22.dp
    val titleShadow = Shadow(
        color = if (isLight) Color.White.copy(alpha = 0.75f) else Color.Black.copy(alpha = 0.55f),
        blurRadius = if (isLight) 6f else 10f,
    )

    Surface(
        color = Color.Transparent,
        contentColor = cs.onSurface,
        shape = CircleShape,
        tonalElevation = 0.dp,
        shadowElevation = if (isCompact) 3.dp else 7.dp,
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = if (isCompact) 10.dp else 14.dp)
            .height(barHeight)
            .offset { IntOffset(animatedX.roundToInt(), 0) }
            .clip(CircleShape)
            .border(width = 1.dp, brush = borderBrush, shape = CircleShape)
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onHorizontalDrag = { change, dragAmount ->
                        change.consume()
                        dragX = (dragX + dragAmount).coerceIn(-160f, 160f)
                    },
                    onDragEnd = {
                        when {
                            dragX < -85f -> onNext()
                            dragX > 85f -> onPrevious()
                        }
                        dragX = 0f
                    },
                    onDragCancel = { dragX = 0f },
                )
            }
            .pointerInput(Unit) {
                detectVerticalDragGestures { change, dragAmount ->
                    if (dragAmount < -22f) {
                        change.consume()
                        onOpen()
                    }
                }
            }
            .combinedClickable(
                onClick = onOpen,
                onLongClick = onOpenMenu ?: onOpenQueue,
            ),
    ) {
        Box(modifier = Modifier.fillMaxSize()) {
            // Smooth album-art wash behind the glass (works across ALL Android versions)
            if (!player.artworkUrl.isNullOrBlank()) {
                AsyncImage(
                    model = ImageRequest.Builder(LocalContext.current)
                        .data(player.artworkUrl)
                        .size(if (isS) 96 else 24)
                        .crossfade(300)
                        .build(),
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    alpha = artAlpha,
                    modifier = Modifier
                        .matchParentSize()
                        .let { if (isS) it.blur(artBlur) else it },
                )
            }
            // Translucent tinted glass gradient — content remains visible behind the pill
            Box(
                modifier = Modifier
                    .matchParentSize()
                    .background(
                        Brush.horizontalGradient(
                            colors = listOf(
                                glassTint.copy(alpha = glassStart),
                                glassTint.copy(alpha = glassMid),
                                glassTint.copy(alpha = glassEnd),
                            ),
                        ),
                    ),
            )
            // Subtle glass specular edge highlight
            Box(
                modifier = Modifier
                    .matchParentSize()
                    .background(
                        Brush.verticalGradient(
                            colors = listOf(
                                Color.White.copy(alpha = if (isLight) 0.28f else 0.10f),
                                Color.Transparent,
                                Color.Black.copy(alpha = if (isLight) 0.04f else 0.16f),
                            ),
                        ),
                    ),
            )

            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(start = 7.dp, end = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // Circular artwork + radial progress ring + overlaid Play/Pause tap target
                Box(
                    modifier = Modifier
                        .size(artSize)
                        .clip(CircleShape)
                        .clickable(onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center,
                ) {
                    Artwork(
                        url = player.artworkUrl,
                        size = artSize - 6.dp,
                        circular = true,
                    )
                    Box(
                        modifier = Modifier
                            .size(artSize - 6.dp)
                            .clip(CircleShape)
                            .background(Color.Black.copy(alpha = 0.34f)),
                    )
                    val ringTrack = (if (isLight) cs.onSurface else Color.White).copy(alpha = 0.22f)
                    val ringColor = cs.primary
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        val stroke = Stroke(width = 2.6.dp.toPx(), cap = StrokeCap.Round)
                        drawArc(
                            color = ringTrack,
                            startAngle = -90f,
                            sweepAngle = 360f,
                            useCenter = false,
                            style = stroke,
                        )
                        if (animatedProgress > 0f) {
                            drawArc(
                                color = ringColor,
                                startAngle = -90f,
                                sweepAngle = animatedProgress * 360f,
                                useCenter = false,
                                style = stroke,
                            )
                        }
                    }
                    if (player.isBuffering) {
                        WavyCircularProgressIndicator(
                            progress = null,
                            size = 22.dp,
                            strokeWidth = 2.4.dp,
                            amplitude = 1.dp,
                            wavelength = 16.dp,
                            activeColor = Color.White,
                            trackColor = Color.White.copy(alpha = 0.22f),
                            contentDescription = "Буферизація",
                        )
                    } else {
                        AnimatedContent(
                            targetState = player.isPlaying,
                            transitionSpec = {
                                (fadeIn(VeyMotion.fastEffects(reduced)) +
                                    scaleIn(initialScale = 0.65f, animationSpec = VeyMotion.fastSpatial(reduced))) togetherWith
                                    (fadeOut(VeyMotion.fastEffects(reduced)) +
                                        scaleOut(targetScale = 0.65f, animationSpec = VeyMotion.fastSpatial(reduced)))
                            },
                            label = "miniPlayIcon",
                        ) { playing ->
                            Icon(
                                imageVector = if (playing) VeyIcons.Pause else VeyIcons.Play,
                                contentDescription = if (playing) "Пауза" else "Відтворити",
                                tint = Color.White,
                                modifier = Modifier.size(17.dp),
                            )
                        }
                    }
                }

                Spacer(Modifier.width(12.dp))

                AnimatedContent(
                    targetState = Triple(player.mediaId, player.title, player.artist),
                    transitionSpec = {
                        (fadeIn(VeyMotion.defaultEffects(reduced)) +
                            slideInVertically(VeyMotion.defaultSpatial(reduced)) { it / 3 }) togetherWith
                            (fadeOut(VeyMotion.fastEffects(reduced)) +
                                slideOutVertically(VeyMotion.fastSpatial(reduced)) { -it / 3 })
                    },
                    modifier = Modifier.weight(1f),
                    label = "miniTrackMeta",
                ) { meta ->
                    Column {
                        Text(
                            text = meta.second.ifBlank { "Без назви" },
                            color = cs.onSurface,
                            style = MaterialTheme.typography.titleSmall.copy(
                                fontWeight = FontWeight.SemiBold,
                                shadow = titleShadow,
                            ),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = meta.third.ifBlank { "Невідомий виконавець" },
                            color = cs.onSurfaceVariant,
                            style = MaterialTheme.typography.bodySmall.copy(
                                shadow = titleShadow.copy(
                                    color = if (isLight) Color.White.copy(alpha = 0.65f) else Color.Black.copy(alpha = 0.42f),
                                ),
                            ),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }

                if (!isCompact) {
                    Spacer(Modifier.width(6.dp))
                    Box(
                        modifier = Modifier
                            .size(38.dp)
                            .clip(CircleShape)
                            .background(cs.onSurface.copy(alpha = 0.08f))
                            .clickable(onClick = onNext),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = VeyIcons.SkipForward,
                            contentDescription = "Наступний трек",
                            tint = cs.onSurface,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
        }
    }
}
