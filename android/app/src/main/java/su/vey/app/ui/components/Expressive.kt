package su.vey.app.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import su.vey.app.ui.theme.VeyMotion
import su.vey.app.ui.theme.isReducedMotion
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

// ---------------------------------------------------------------------------
// md3.io Progress indicators: wavy linear + wavy circular, 4dp gap, round
// caps, 4dp stop indicator, 3dp amplitude, 40dp wavelength.
// ---------------------------------------------------------------------------

@Composable
fun WavyLinearProgressIndicator(
    progress: Float,
    modifier: Modifier = Modifier,
    trackHeight: Dp = 8.dp,
    amplitude: Dp = 3.dp,
    wavelength: Dp = 40.dp,
    activeColor: Color = MaterialTheme.colorScheme.primary,
    trackColor: Color = MaterialTheme.colorScheme.secondaryContainer,
    stopColor: Color = MaterialTheme.colorScheme.primary,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val clamped = progress.coerceIn(0f, 1f)
    val animated by animateFloatAsState(
        targetValue = clamped,
        animationSpec = tween(durationMillis = 500, easing = LinearEasing),
        label = "wavyLinearProgress",
    )
    val infinite = rememberInfiniteTransition(label = "wavyLinear")
    val phase by infinite.animateFloat(
        initialValue = 0f,
        targetValue = (2f * PI).toFloat(),
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1100, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "wavyLinearPhase",
    )
    val resolvedTrack = if (trackColor == cs.secondaryContainer) cs.secondaryContainer.copy(alpha = 0.72f) else trackColor

    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(trackHeight)
            .semantics { contentDescription = "${(clamped * 100).roundToInt()}%" },
    ) {
        val trackH = size.height.coerceAtLeast(1f)
        val centerY = size.height / 2f
        val radius = CornerRadius(trackH / 2f, trackH / 2f)
        val stopR = min(2.dp.toPx(), trackH / 2f)
        val gap = 4.dp.toPx()
        val hasStop = animated < 0.995f
        val trackEnd = if (hasStop) (size.width - stopR * 2f - gap).coerceAtLeast(trackH) else size.width
        val amp = min(amplitude.toPx(), trackH / 2f)
        val waveLen = wavelength.toPx().coerceAtLeast(1f)

        drawRoundRect(
            color = resolvedTrack,
            topLeft = Offset(0f, centerY - trackH / 2f),
            size = Size(trackEnd, trackH),
            cornerRadius = radius,
        )

        val activeW = (animated * trackEnd).coerceIn(0f, trackEnd)
        if (activeW > 0.5f) {
            if (activeW <= trackH || reduced) {
                drawRoundRect(
                    color = activeColor,
                    topLeft = Offset(0f, centerY - trackH / 2f),
                    size = Size(activeW.coerceAtLeast(trackH), trackH),
                    cornerRadius = radius,
                )
            } else {
                val path = Path()
                val step = 1.5.dp.toPx()
                val taper = 10.dp.toPx()
                var x = 0f
                var first = true
                while (x <= activeW) {
                    val edge = min(1f, min(x / taper, (activeW - x) / taper).coerceAtLeast(0f))
                    val easedEdge = edge * edge * (3f - 2f * edge)
                    val y = centerY + sin((x / waveLen) * (2f * PI).toFloat() - phase) * amp * easedEdge
                    if (first) {
                        path.moveTo(x, y)
                        first = false
                    } else {
                        path.lineTo(x, y)
                    }
                    x += step
                }
                val endEdge = 0f
                path.lineTo(activeW, centerY + endEdge)
                drawPath(
                    path = path,
                    color = activeColor,
                    style = Stroke(width = trackH, cap = StrokeCap.Round, join = StrokeJoin.Round),
                )
            }
        }

        if (hasStop) {
            drawCircle(
                color = stopColor,
                radius = stopR,
                center = Offset(size.width - stopR, centerY),
            )
        }
    }
}

@Composable
fun WavyCircularProgressIndicator(
    progress: Float?,
    modifier: Modifier = Modifier,
    size: Dp = 48.dp,
    strokeWidth: Dp = 5.dp,
    amplitude: Dp = 3.dp,
    wavelength: Dp = 40.dp,
    activeColor: Color = MaterialTheme.colorScheme.primary,
    trackColor: Color = MaterialTheme.colorScheme.secondaryContainer,
    contentDescription: String = "Завантаження",
) {
    val reduced = isReducedMotion
    val clamped = (progress ?: 0f).coerceIn(0f, 1f)
    val animated by animateFloatAsState(
        targetValue = clamped,
        animationSpec = tween(durationMillis = 500, easing = LinearEasing),
        label = "wavyCircularProgress",
    )
    val infinite = rememberInfiniteTransition(label = "wavyCircular")
    val phase by infinite.animateFloat(
        initialValue = 0f,
        targetValue = (2f * PI).toFloat(),
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1300, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "wavyCircularPhase",
    )
    val rotation by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1200, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "wavyCircularRotation",
    )

    val desc = contentDescription
    Canvas(
        modifier = modifier
            .size(size)
            .semantics { this.contentDescription = desc },
    ) {
        val strokePx = strokeWidth.toPx()
        val radius = (size.toPx() - strokePx) / 2f - amplitude.toPx()
        val amp = min(amplitude.toPx(), radius * 0.25f)
        val center = Offset(this.size.width / 2f, this.size.height / 2f)
        val waveLen = wavelength.toPx().coerceAtLeast(1f)

        drawCircle(
            color = trackColor,
            radius = radius,
            center = center,
            style = Stroke(width = strokePx),
        )

        val indeterminate = progress == null
        val sweepDeg = if (indeterminate) 250f else animated * 360f
        if (sweepDeg <= 0.5f) return@Canvas
        val startDeg = if (indeterminate) rotation else -90f
        val waves = (2f * PI.toFloat() * radius / waveLen).coerceAtLeast(1f)
        val steps = max(24, (sweepDeg / 3f).roundToInt())
        val path = Path()
        for (i in 0..steps) {
            val f = i.toFloat() / steps.toFloat()
            val deg = startDeg + sweepDeg * f
            val rad = deg * PI.toFloat() / 180f
            val edge = if (indeterminate) {
                sin(f * PI).toFloat().coerceIn(0f, 1f)
            } else {
                min(1f, min(f / 0.08f, (1f - f) / 0.08f).coerceAtLeast(0f))
            }
            val wave = if (reduced) 0f else sin(f * sweepDeg * PI.toFloat() / 180f * waves - phase) * amp * edge
            val r = radius + wave
            val x = center.x + cos(rad) * r
            val y = center.y + sin(rad) * r
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        drawPath(
            path = path,
            color = activeColor,
            style = Stroke(width = strokePx, cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
    }
}

// ---------------------------------------------------------------------------
// md3.io Loading indicator: 48dp container, 38dp active shape, seven shapes
// morphing every 650ms on the (0.6, 200) spring with a quarter turn, plus a
// full turn every 4666ms.
// ---------------------------------------------------------------------------

private const val MORPH_SAMPLES = 96
private const val MORPH_SHAPES = 7

private fun shapeRadii(shape: Int, samples: Int): FloatArray {
    val out = FloatArray(samples)
    var maxR = 0.0001f
    for (i in 0 until samples) {
        val a = (i.toFloat() / samples.toFloat()) * (2f * PI.toFloat())
        val c = cos(a)
        val s = sin(a)
        val r = when (shape % MORPH_SHAPES) {
            0 -> 1f // circle
            1 -> 1f / (abs(c).pow(4) + abs(s).pow(4)).pow(0.25f) // squircle
            2 -> 1f / (abs(c) + abs(s)) // diamond
            3 -> 0.76f + 0.24f * cos(8f * a) // 8-point sun
            4 -> 0.86f + 0.14f * cos(6f * a) // flower
            5 -> 1f / sqrt((c / 1.0f).pow(2) + (s / 0.64f).pow(2)) // pill
            else -> 0.84f + 0.16f * cos(10f * a) // scalloped cookie
        }
        out[i] = r
        if (r > maxR) maxR = r
    }
    for (i in 0 until samples) out[i] = out[i] / maxR
    return out
}

@Composable
fun MorphingLoadingIndicator(
    modifier: Modifier = Modifier,
    size: Dp = 48.dp,
    contained: Boolean = true,
    contentDescription: String = "Завантаження",
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val infinite = rememberInfiniteTransition(label = "morphLoading")
    val morph by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 6f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 650 * 6, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "morphShape",
    )
    val turn by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 4666, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "morphTurn",
    )

    val shapeTable = remember {
        Array(MORPH_SHAPES) { shape -> shapeRadii(shape, MORPH_SAMPLES) }
    }
    val outerColor = if (contained) cs.primaryContainer else Color.Transparent
    val innerColor = if (contained) cs.onPrimaryContainer else cs.primary

    val desc = contentDescription
    Canvas(
        modifier = modifier
            .size(size)
            .semantics { this.contentDescription = desc },
    ) {
        val center = Offset(this.size.width / 2f, this.size.height / 2f)
        val outerR = this.size.minDimension / 2f
        if (contained) {
            drawCircle(color = outerColor, radius = outerR, center = center)
        }
        val activeR = outerR * (38f / 48f)
        val cycle = if (reduced) 0f else morph % 6f
        val from = floor(cycle).toInt().coerceIn(0, MORPH_SHAPES - 1)
        val to = (from + 1) % MORPH_SHAPES
        val frac = cycle - floor(cycle)
        val eased = frac * frac * (3f - 2f * frac)
        val a = shapeTable[from]
        val b = shapeTable[to]
        val spin = (if (reduced) 0f else turn + cycle * 90f) * PI.toFloat() / 180f

        val path = Path()
        for (i in 0 until MORPH_SAMPLES) {
            val radius = (a[i] + (b[i] - a[i]) * eased) * activeR
            val theta = (i.toFloat() / MORPH_SAMPLES) * (2f * PI.toFloat()) + spin
            val x = center.x + cos(theta) * radius
            val y = center.y + sin(theta) * radius
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        path.close()
        drawPath(path, color = innerColor)
    }
}

// ---------------------------------------------------------------------------
// md3.io FAB menu: 56dp actions, 24dp end padding, 24dp icon + 8dp gap,
// 4dp between items, 8dp list-to-close gap, 26-114ms stagger.
// ---------------------------------------------------------------------------

data class FabMenuAction(
    val label: String,
    val icon: ImageVector,
    val onClick: () -> Unit,
)

@Composable
fun ExpressiveFabMenu(
    expanded: Boolean,
    onExpandedChange: (Boolean) -> Unit,
    actions: List<FabMenuAction>,
    modifier: Modifier = Modifier,
    fabIcon: ImageVector,
    fabContentDescription: String = "Дії",
    fabSize: Dp = 56.dp,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.End,
    ) {
        actions.take(6).forEachIndexed { index, action ->
            val delay = (index * 23).coerceAtMost(114)
            AnimatedVisibility(
                visible = expanded,
                enter = fadeIn(tween(if (reduced) 0 else 150, delayMillis = if (reduced) 0 else delay)) +
                    slideInVertically(
                        animationSpec = tween(if (reduced) 0 else 210, delayMillis = if (reduced) 0 else delay),
                        initialOffsetY = { it / 3 },
                    ) +
                    scaleIn(
                        animationSpec = spring(dampingRatio = 0.6f, stiffness = 600f),
                        initialScale = 0.86f,
                    ),
                exit = fadeOut(tween(90)) + scaleOut(tween(90), targetScale = 0.9f),
            ) {
                Row(
                    modifier = Modifier
                        .height(56.dp)
                        .clip(RoundedCornerShape(28.dp))
                        .background(cs.surfaceContainerHigh)
                        .clickable {
                            onExpandedChange(false)
                            action.onClick()
                        }
                        .padding(horizontal = 24.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = action.icon,
                        contentDescription = null,
                        tint = cs.onSurface,
                        modifier = Modifier.size(24.dp),
                    )
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = action.label,
                        color = cs.onSurface,
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
            if (expanded) Spacer(Modifier.height(4.dp))
        }
        if (expanded) Spacer(Modifier.height(4.dp))
        val closeBg = if (expanded) cs.surfaceContainerHighest else cs.primaryContainer
        val closeFg = if (expanded) cs.onSurface else cs.onPrimaryContainer
        Box(
            modifier = Modifier
                .size(fabSize)
                .clip(CircleShape)
                .background(closeBg)
                .clickable { onExpandedChange(!expanded) },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = if (expanded) Icons.Rounded.Close else fabIcon,
                contentDescription = if (expanded) "Закрити" else fabContentDescription,
                tint = closeFg,
                modifier = Modifier.size(if (expanded) 20.dp else 24.dp),
            )
        }
    }
}

// ---------------------------------------------------------------------------
// md3.io Split button: two halves 2dp apart, pill outer corners, inner corner
// 8dp (12dp when expanded), leading 24dp / trailing 15dp padding, 26dp
// chevron rotating 180 degrees when open.
// ---------------------------------------------------------------------------

@Composable
fun ExpressiveSplitButton(
    label: String,
    onClick: () -> Unit,
    expanded: Boolean,
    onExpandedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = null,
    enabled: Boolean = true,
    height: Dp = 56.dp,
    style: ExpressiveButtonStyle = ExpressiveButtonStyle.FILLED,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val innerCorner by animateDpAsState(
        targetValue = if (expanded) 12.dp else 8.dp,
        animationSpec = VeyMotion.fastSpatial(reduced),
        label = "splitInnerCorner",
    )
    val chevronRotation by animateFloatAsState(
        targetValue = if (expanded) 180f else 0f,
        animationSpec = VeyMotion.defaultSpatial(reduced),
        label = "splitChevron",
    )
    val bg = when (style) {
        ExpressiveButtonStyle.FILLED -> if (enabled) cs.primary else cs.surfaceContainerHighest
        ExpressiveButtonStyle.TONAL -> if (enabled) cs.secondaryContainer else cs.surfaceContainerHigh
        ExpressiveButtonStyle.OUTLINED, ExpressiveButtonStyle.TEXT -> cs.surfaceContainerHigh
    }
    val fg = when (style) {
        ExpressiveButtonStyle.FILLED -> if (enabled) cs.onPrimary else cs.onSurfaceVariant.copy(alpha = 0.55f)
        ExpressiveButtonStyle.TONAL -> if (enabled) cs.onSecondaryContainer else cs.onSurfaceVariant.copy(alpha = 0.55f)
        ExpressiveButtonStyle.OUTLINED, ExpressiveButtonStyle.TEXT -> if (enabled) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.55f)
    }
    val outer = height / 2
    val leadingShape = RoundedCornerShape(
        topStart = outer,
        bottomStart = outer,
        topEnd = innerCorner,
        bottomEnd = innerCorner,
    )
    val trailingShape = RoundedCornerShape(
        topStart = innerCorner,
        bottomStart = innerCorner,
        topEnd = outer,
        bottomEnd = outer,
    )

    Row(
        modifier = modifier.height(height),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Surface(
            onClick = onClick,
            enabled = enabled,
            shape = leadingShape,
            color = bg,
            contentColor = fg,
            modifier = Modifier
                .weight(1f)
                .fillMaxHeight(),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(start = 24.dp, end = 16.dp),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (leadingIcon != null) {
                    Icon(leadingIcon, contentDescription = null, tint = fg, modifier = Modifier.size(24.dp))
                    Spacer(Modifier.width(8.dp))
                }
                Text(
                    text = label,
                    color = fg,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Surface(
            onClick = { onExpandedChange(!expanded) },
            enabled = enabled,
            shape = trailingShape,
            color = bg,
            contentColor = fg,
            modifier = Modifier
                .width(52.dp)
                .fillMaxHeight(),
        ) {
            Box(contentAlignment = Alignment.Center) {
                Icon(
                    imageVector = Icons.Rounded.KeyboardArrowDown,
                    contentDescription = if (expanded) "Згорнути" else "Розгорнути",
                    tint = fg,
                    modifier = Modifier
                        .size(26.dp)
                        .graphicsLayer { rotationZ = chevronRotation },
                )
            }
        }
    }
}

// ---------------------------------------------------------------------------
// md3.io Floating toolbar: 64dp, 8dp padding, 4dp spacing, pill, primary
// container, selected item surface-container.
// ---------------------------------------------------------------------------

@Composable
fun ExpressiveToolbar(
    modifier: Modifier = Modifier,
    content: @Composable RowScope.() -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Surface(
        modifier = modifier.height(64.dp),
        shape = CircleShape,
        color = cs.primaryContainer,
        contentColor = cs.onPrimaryContainer,
        tonalElevation = 0.dp,
        shadowElevation = 2.dp,
    ) {
        Row(
            modifier = Modifier
                .fillMaxHeight()
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            content = content,
        )
    }
}

@Composable
fun ExpressiveToolbarItem(
    icon: ImageVector,
    contentDescription: String?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    enabled: Boolean = true,
) {
    val cs = MaterialTheme.colorScheme
    val bg = if (selected) cs.surfaceContainer else Color.Transparent
    val fg = if (enabled) cs.onPrimaryContainer else cs.onPrimaryContainer.copy(alpha = 0.45f)
    Box(
        modifier = modifier
            .size(48.dp)
            .clip(CircleShape)
            .background(bg)
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = contentDescription,
            tint = fg,
            modifier = Modifier.size(24.dp),
        )
    }
}

// ---------------------------------------------------------------------------
// md3.io Carousel: 8dp gap, 16dp container padding, 28dp item corners.
// ---------------------------------------------------------------------------

@Composable
fun <T> ExpressiveCarousel(
    items: List<T>,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(horizontal = 16.dp),
    spacing: Dp = 8.dp,
    key: ((Int, T) -> Any)? = null,
    itemContent: @Composable (Int, T) -> Unit,
) {
    LazyRow(
        modifier = modifier,
        contentPadding = contentPadding,
        horizontalArrangement = Arrangement.spacedBy(spacing),
    ) {
        items(
            count = items.size,
            key = if (key != null) { index -> key(index, items[index]) } else null,
        ) { index ->
            itemContent(index, items[index])
        }
    }
}

@Composable
fun ExpressiveCarouselCard(
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
    containerColor: Color = MaterialTheme.colorScheme.surfaceContainerLow,
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = RoundedCornerShape(28.dp)
    if (onClick != null) {
        Surface(
            onClick = onClick,
            modifier = modifier,
            shape = shape,
            color = containerColor,
            tonalElevation = 1.dp,
        ) {
            Column(content = content)
        }
    } else {
        Surface(
            modifier = modifier,
            shape = shape,
            color = containerColor,
            tonalElevation = 1.dp,
        ) {
            Column(content = content)
        }
    }
}

// ---------------------------------------------------------------------------
// md3.io Chips: 32dp, 8dp corners, 1dp outline-variant, 16dp padding (8dp
// beside a leading icon), 18dp icon with 8dp gap, 24dp avatar, 48dp target.
// ---------------------------------------------------------------------------

@Composable
fun ExpressiveFilterChip(
    selected: Boolean,
    onClick: () -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = null,
    enabled: Boolean = true,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val container by androidx.compose.animation.animateColorAsState(
        targetValue = when {
            !enabled -> cs.surfaceContainer.copy(alpha = 0.5f)
            selected -> cs.secondaryContainer
            else -> Color.Transparent
        },
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "chipContainer",
    )
    val content by androidx.compose.animation.animateColorAsState(
        targetValue = when {
            !enabled -> cs.onSurface.copy(alpha = 0.38f)
            selected -> cs.onSecondaryContainer
            else -> cs.onSurfaceVariant
        },
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "chipContent",
    )
    val shape = RoundedCornerShape(8.dp)
    val interaction = remember { MutableInteractionSource() }
    Box(
        modifier = modifier
            .heightIn(min = 48.dp)
            .clip(shape)
            .clickable(
                enabled = enabled,
                interactionSource = interaction,
                indication = ripple(color = content.copy(alpha = 0.2f)),
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            modifier = Modifier
                .height(32.dp)
                .clip(shape)
                .background(container)
                .then(
                    if (selected) Modifier else Modifier.border(1.dp, cs.outlineVariant, shape),
                )
                .padding(horizontal = if (leadingIcon != null) 8.dp else 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (leadingIcon != null) {
                Icon(
                    imageVector = leadingIcon,
                    contentDescription = null,
                    tint = content,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(8.dp))
            }
            Text(
                text = label,
                color = content,
                style = MaterialTheme.typography.labelLarge,
                maxLines = 1,
                softWrap = false,
            )
        }
    }
}

// ---------------------------------------------------------------------------
// md3.io Cards: 12dp corners; elevated surface-container-low, filled
// surface-container-highest, outlined surface + 1dp outline-variant.
// ---------------------------------------------------------------------------

enum class ExpressiveCardStyle { ELEVATED, FILLED, OUTLINED }

@Composable
fun ExpressiveCard(
    modifier: Modifier = Modifier,
    style: ExpressiveCardStyle = ExpressiveCardStyle.ELEVATED,
    onClick: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(12.dp)
    val color = when (style) {
        ExpressiveCardStyle.ELEVATED -> cs.surfaceContainerLow
        ExpressiveCardStyle.FILLED -> cs.surfaceContainerHighest
        ExpressiveCardStyle.OUTLINED -> cs.surface
    }
    val border = if (style == ExpressiveCardStyle.OUTLINED) BorderStroke(1.dp, cs.outlineVariant) else null
    val elevation = if (style == ExpressiveCardStyle.ELEVATED) 1.dp else 0.dp
    if (onClick != null) {
        Surface(
            onClick = onClick,
            modifier = modifier,
            shape = shape,
            color = color,
            border = border,
            tonalElevation = elevation,
            shadowElevation = elevation,
        ) {
            Column(content = content)
        }
    } else {
        Surface(
            modifier = modifier,
            shape = shape,
            color = color,
            border = border,
            tonalElevation = elevation,
            shadowElevation = elevation,
        ) {
            Column(content = content)
        }
    }
}

// ---------------------------------------------------------------------------
// md3.io Tabs: 48dp (label) or 64dp (icon + label), Label Title Small, 24dp
// icon, primary 3dp indicator with 3dp top corners, inset 2dp, min 24dp.
// ---------------------------------------------------------------------------

data class ExpressiveTab(
    val label: String,
    val icon: ImageVector? = null,
)

@Composable
fun ExpressiveTabs(
    tabs: List<ExpressiveTab>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val hasIcons = tabs.any { it.icon != null }
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(if (hasIcons) 64.dp else 48.dp)
            .background(cs.surface),
    ) {
        tabs.forEachIndexed { index, tab ->
            val selected = index == selectedIndex
            val fg by androidx.compose.animation.animateColorAsState(
                targetValue = if (selected) cs.primary else cs.onSurfaceVariant,
                animationSpec = VeyMotion.fastEffects(reduced),
                label = "tabFg$index",
            )
            val indicatorW by animateDpAsState(
                targetValue = if (selected) 32.dp else 0.dp,
                animationSpec = VeyMotion.fastSpatial(reduced),
                label = "tabIndicator$index",
            )
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clickable { onSelect(index) },
                contentAlignment = Alignment.Center,
            ) {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    if (tab.icon != null) {
                        Icon(
                            imageVector = tab.icon,
                            contentDescription = null,
                            tint = fg,
                            modifier = Modifier.size(24.dp),
                        )
                        if (hasIcons) Spacer(Modifier.height(2.dp))
                    }
                    Text(
                        text = tab.label,
                        color = fg,
                        style = MaterialTheme.typography.titleSmall.copy(
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(bottom = 2.dp)
                        .widthIn(min = 24.dp)
                        .width(indicatorW)
                        .height(3.dp)
                        .clip(RoundedCornerShape(topStart = 3.dp, topEnd = 3.dp))
                        .background(cs.primary),
                )
            }
        }
    }
}

@Composable
fun ExpressiveScrollableTabs(
    tabs: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    LazyRow(
        modifier = modifier
            .fillMaxWidth()
            .height(48.dp)
            .background(cs.surface),
        contentPadding = PaddingValues(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        itemsIndexed(tabs) { index, label ->
            val selected = index == selectedIndex
            val fg by androidx.compose.animation.animateColorAsState(
                targetValue = if (selected) cs.primary else cs.onSurfaceVariant,
                animationSpec = VeyMotion.fastEffects(reduced),
                label = "scrollTabFg$index",
            )
            val indicatorW by animateDpAsState(
                targetValue = if (selected) 48.dp else 0.dp,
                animationSpec = VeyMotion.fastSpatial(reduced),
                label = "scrollTabIndicator$index",
            )
            Box(
                modifier = Modifier
                    .widthIn(min = 88.dp)
                    .fillMaxHeight()
                    .clickable { onSelect(index) }
                    .padding(horizontal = 16.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    color = fg,
                    style = MaterialTheme.typography.titleSmall.copy(
                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(bottom = 2.dp)
                        .widthIn(min = 24.dp)
                        .width(indicatorW)
                        .height(3.dp)
                        .clip(RoundedCornerShape(topStart = 3.dp, topEnd = 3.dp))
                        .background(cs.primary),
                )
            }
        }
    }
}

// ---------------------------------------------------------------------------
// md3.io Search bar: 56dp, full pill, surface-container-high, Body Large,
// 24dp icons in 48dp targets, 3dp secondary focus ring.
// ---------------------------------------------------------------------------

@Composable
fun ExpressiveSearchBar(
    value: String,
    onValueChange: (String) -> Unit,
    onSearch: () -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector = Icons.Rounded.Search,
    onClear: (() -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    var focused by remember { mutableStateOf(false) }
    val ringColor by androidx.compose.animation.animateColorAsState(
        targetValue = if (focused) cs.secondary else Color.Transparent,
        animationSpec = VeyMotion.fastEffects(reduced),
        label = "searchRing",
    )
    Surface(
        modifier = modifier
            .fillMaxWidth()
            .height(56.dp),
        shape = CircleShape,
        color = cs.surfaceContainerHigh,
        border = if (focused) BorderStroke(3.dp, ringColor) else null,
        tonalElevation = 0.dp,
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier.size(48.dp),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = leadingIcon,
                    contentDescription = null,
                    tint = if (focused) cs.primary else cs.onSurfaceVariant,
                    modifier = Modifier.size(24.dp),
                )
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                modifier = Modifier
                    .weight(1f)
                    .onFocusChanged { focused = it.isFocused },
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = cs.onSurface),
                cursorBrush = SolidColor(cs.primary),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                decorationBox = { innerTextField ->
                    Box(contentAlignment = Alignment.CenterStart) {
                        if (value.isEmpty()) {
                            Text(
                                text = placeholder,
                                color = cs.onSurfaceVariant,
                                style = MaterialTheme.typography.bodyLarge,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        innerTextField()
                    }
                },
            )
            if (value.isNotEmpty() && onClear != null) {
                Box(
                    modifier = Modifier
                        .size(48.dp)
                        .clip(CircleShape)
                        .clickable(onClick = onClear),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = "Очистити",
                        tint = cs.onSurfaceVariant,
                        modifier = Modifier.size(24.dp),
                    )
                }
            }
            trailing?.invoke()
        }
    }
}

// ---------------------------------------------------------------------------
// md3.io Menus: 16dp container corners, 44dp item targets, surface-container
// high, 3dp elevation. Bottom-sheet handle: 32x4dp bar in a 48dp target.
// ---------------------------------------------------------------------------

@Composable
fun ExpressiveDropdownMenu(
    expanded: Boolean,
    onDismissRequest: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    DropdownMenu(
        expanded = expanded,
        onDismissRequest = onDismissRequest,
        modifier = modifier,
        shape = RoundedCornerShape(16.dp),
        containerColor = cs.surfaceContainerHigh,
        tonalElevation = 3.dp,
        shadowElevation = 8.dp,
        content = content,
    )
}

@Composable
fun ExpressiveDropdownMenuItem(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = null,
    trailingIcon: ImageVector? = null,
    enabled: Boolean = true,
    destructive: Boolean = false,
) {
    val cs = MaterialTheme.colorScheme
    val fg = if (destructive) cs.error else cs.onSurface
    DropdownMenuItem(
        text = {
            Text(
                text = text,
                color = if (enabled) fg else fg.copy(alpha = 0.45f),
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        },
        onClick = onClick,
        modifier = modifier.heightIn(min = 44.dp),
        enabled = enabled,
        leadingIcon = leadingIcon?.let { icon ->
            {
                Icon(
                    imageVector = icon,
                    contentDescription = null,
                    tint = if (enabled) fg else fg.copy(alpha = 0.45f),
                    modifier = Modifier.size(20.dp),
                )
            }
        },
        trailingIcon = trailingIcon?.let { icon ->
            {
                Icon(
                    imageVector = icon,
                    contentDescription = null,
                    tint = if (enabled) fg else fg.copy(alpha = 0.45f),
                    modifier = Modifier.size(20.dp),
                )
            }
        },
    )
}

@Composable
fun ExpressiveInputChip(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = null,
    trailingContentDescription: String? = null,
    onTrailingClick: (() -> Unit)? = null,
) {
    val cs = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(8.dp)
    Box(
        modifier = modifier
            .heightIn(min = 48.dp)
            .clip(shape)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            modifier = Modifier
                .height(32.dp)
                .clip(shape)
                .background(cs.surfaceContainerHigh)
                .border(1.dp, cs.outlineVariant, shape)
                .padding(start = if (leadingIcon != null) 8.dp else 16.dp, end = if (onTrailingClick != null) 4.dp else 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (leadingIcon != null) {
                Icon(
                    imageVector = leadingIcon,
                    contentDescription = null,
                    tint = cs.onSurfaceVariant,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(8.dp))
            }
            Text(
                text = label,
                color = cs.onSurface,
                style = MaterialTheme.typography.labelLarge,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.widthIn(max = 220.dp),
            )
            if (onTrailingClick != null) {
                Spacer(Modifier.width(4.dp))
                Box(
                    modifier = Modifier
                        .size(24.dp)
                        .clip(CircleShape)
                        .clickable(onClick = onTrailingClick),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = trailingContentDescription,
                        tint = cs.onSurfaceVariant,
                        modifier = Modifier.size(18.dp),
                    )
                }
            }
        }
    }
}

@Composable
fun ExpressiveBottomSheetHandle(modifier: Modifier = Modifier) {
    val cs = MaterialTheme.colorScheme
    Box(
        modifier = modifier
            .size(width = 48.dp, height = 48.dp),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .size(width = 32.dp, height = 4.dp)
                .clip(CircleShape)
                .background(cs.onSurfaceVariant.copy(alpha = 0.4f)),
        )
    }
}
