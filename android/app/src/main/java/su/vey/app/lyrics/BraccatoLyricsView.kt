package su.vey.app.lyrics

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.collectIsDraggedAsState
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import su.vey.app.ui.components.ExpressiveButton
import su.vey.app.ui.components.ExpressiveButtonStyle
import su.vey.app.ui.theme.VeyMotion
import su.vey.app.ui.theme.isReducedMotion
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin

/**
 * Native Jetpack Compose renderer ported from `braccato-rust` (`braccato-slint` + `braccato-engine`):
 * - Overlapping duet `StageSelection` (`CURRENT`, `PREVIOUS`, `QUEUED`, `GONE`)
 * - True word-by-word horizontal gradient sweep + glow + vertical wave & wobble
 * - Line-sync 50ms word stagger wave (`BraccatoEngine.lineSyncPhase`)
 * - Rising-water instrumental note animation (exact SVG path from `instrumental-note.svg`)
 * - Lucid focus blur for distant lines + click-to-seek on lines & words
 * - Supports background vocals (`isBackground`), romanization & translation
 */
@Composable
fun BraccatoLyricsView(
    lyrics: List<BraccatoLyric>,
    positionMs: Double,
    theme: BraccatoTheme,
    showTranslation: Boolean,
    showRomanization: Boolean,
    positionAnchorElapsedMs: Long = android.os.SystemClock.elapsedRealtime(),
    isPlaying: Boolean = false,
    playbackSpeed: Float = 1.0f,
    footerCredit: String = "",
    onSeek: (Double) -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion

    // High-precision 60/120fps vsync-interpolated clock driven by ExoPlayer's anchor timestamp
    var frameClockMs by remember { mutableDoubleStateOf(positionMs) }
    val latestPositionMs by rememberUpdatedState(positionMs)
    LaunchedEffect(positionMs, positionAnchorElapsedMs, isPlaying, playbackSpeed) {
        if (!isPlaying) {
            frameClockMs = positionMs
            return@LaunchedEffect
        }
        frameClockMs = positionMs
        while (true) {
            withFrameNanos {
                val elapsed = (android.os.SystemClock.elapsedRealtime() - positionAnchorElapsedMs)
                    .coerceIn(0L, 450L)
                frameClockMs = latestPositionMs + elapsed * playbackSpeed.toDouble()
            }
        }
    }

    val hasSync = remember(lyrics) {
        lyrics.any { it.startTimeMs > 0.0 || it.durationMs > 0.0 || !it.parts.isNullOrEmpty() }
    }
    // Derive active stage from live State `frameClockMs` (works both playing AND paused/seeking!)
    val stage by remember(lyrics, hasSync) {
        derivedStateOf {
            if (hasSync) BraccatoEngine.stageSelection(lyrics, frameClockMs) else BraccatoEngine.StageSelection()
        }
    }
    val activeIdx = stage.current ?: -1

    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    var autoScrollPaused by remember { mutableStateOf(false) }

    LaunchedEffect(lyrics) {
        autoScrollPaused = false
    }

    val isUserScrolling by listState.interactionSource.collectIsDraggedAsState()
    LaunchedEffect(isUserScrolling) {
        if (isUserScrolling) autoScrollPaused = true
    }

    LaunchedEffect(activeIdx, lyrics, autoScrollPaused) {
        if (hasSync && activeIdx >= 0 && !autoScrollPaused) {
            val viewportH = listState.layoutInfo.viewportSize.height
            val targetOffset = if (viewportH > 0) -(viewportH * theme.targetScrollPosRatio * 0.72f).toInt() else 0
            if (reduced) {
                listState.scrollToItem(index = activeIdx, scrollOffset = targetOffset)
            } else {
                listState.animateScrollToItem(index = activeIdx, scrollOffset = targetOffset)
            }
        }
    }

    Box(modifier = modifier) {
        LazyColumn(
            state = listState,
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                .drawWithContent {
                    drawContent()
                    // Smooth top/bottom fade mask like Metrolist & Apple Music lyrics
                    drawRect(
                        brush = Brush.verticalGradient(
                            0f to Color.Transparent,
                            0.08f to Color.Black,
                            0.88f to Color.Black,
                            1f to Color.Transparent,
                        ),
                        blendMode = BlendMode.DstIn,
                    )
                },
            contentPadding = PaddingValues(horizontal = 24.dp, vertical = 64.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            itemsIndexed(
                items = lyrics,
                key = { i, l -> "$i:${l.startTimeMs}:${l.words.hashCode()}" },
            ) { index, lyric ->
                val role = if (hasSync) stage.role(index) else BraccatoEngine.StageRole.CURRENT
                val isLineActive = role == BraccatoEngine.StageRole.CURRENT || role == BraccatoEngine.StageRole.PREVIOUS
                val distance = if (activeIdx >= 0) abs(index - activeIdx) else 0
                val lineClockMs = if (isLineActive) frameClockMs else lyric.startTimeMs
                if (lyric.instrumental) {
                    BraccatoInstrumentalBreak(
                        lyric = lyric,
                        positionMs = lineClockMs,
                        role = role,
                        theme = theme,
                        onClick = {
                            onSeek(lyric.startTimeMs)
                            autoScrollPaused = false
                        },
                    )
                } else {
                    BraccatoLyricLineRow(
                        lyric = lyric,
                        positionMs = lineClockMs,
                        role = role,
                        distance = distance,
                        hasSync = hasSync,
                        theme = theme,
                        reducedMotion = reduced,
                        showTranslation = showTranslation,
                        showRomanization = showRomanization,
                        onSeekLine = {
                            onSeek(BraccatoEngine.seekTime(lyric))
                            autoScrollPaused = false
                        },
                        onSeekPart = { partIdx ->
                            onSeek(BraccatoEngine.seekTime(lyric, partIdx))
                            autoScrollPaused = false
                        },
                    )
                }
            }
            if (footerCredit.isNotBlank()) {
                item {
                    Spacer(Modifier.height(12.dp))
                    Text(
                        text = footerCredit,
                        color = cs.onSurfaceVariant.copy(alpha = 0.55f),
                        style = MaterialTheme.typography.labelSmall,
                        modifier = Modifier.padding(bottom = 32.dp),
                    )
                }
            }
        }

        AnimatedVisibility(
            visible = autoScrollPaused && hasSync && activeIdx >= 0,
            enter = fadeIn(VeyMotion.defaultEffects(reduced)) +
                slideInVertically(VeyMotion.defaultSpatial(reduced)) { it / 2 },
            exit = fadeOut(VeyMotion.fastEffects(reduced)) +
                slideOutVertically(VeyMotion.fastSpatial(reduced)) { it / 2 },
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .padding(bottom = 18.dp),
        ) {
            ExpressiveButton(
                text = "Повернутися до слів",
                icon = Icons.Rounded.Lyrics,
                style = ExpressiveButtonStyle.FILLED,
                height = 40.dp,
                onClick = {
                    autoScrollPaused = false
                    scope.launch {
                        val viewportH = listState.layoutInfo.viewportSize.height
                        val targetOffset = if (viewportH > 0) -(viewportH * theme.targetScrollPosRatio * 0.72f).toInt() else 0
                        listState.animateScrollToItem(activeIdx, targetOffset)
                    }
                },
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun BraccatoLyricLineRow(
    lyric: BraccatoLyric,
    positionMs: Double,
    role: BraccatoEngine.StageRole,
    distance: Int,
    hasSync: Boolean,
    theme: BraccatoTheme,
    reducedMotion: Boolean,
    showTranslation: Boolean,
    showRomanization: Boolean,
    onSeekLine: () -> Unit,
    onSeekPart: (Int) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val isActive = role == BraccatoEngine.StageRole.CURRENT || role == BraccatoEngine.StageRole.PREVIOUS
    val isPrimary = role == BraccatoEngine.StageRole.CURRENT
    val isPast = role == BraccatoEngine.StageRole.GONE

    val targetScale = when {
        !hasSync || !theme.animateLineScale -> 1f
        isPrimary -> theme.activeScale
        role == BraccatoEngine.StageRole.PREVIOUS -> 0.98f
        else -> theme.inactiveScale
    }
    val scaleAnim by animateFloatAsState(
        targetValue = targetScale,
        animationSpec = VeyMotion.defaultSpatial(reducedMotion),
        label = "braccatoScale",
    )

    val targetAlpha = when {
        !hasSync -> 0.92f
        isPrimary -> 1f
        role == BraccatoEngine.StageRole.PREVIOUS -> 0.85f
        isPast -> (0.42f - (distance - 1).coerceAtLeast(0) * 0.06f).coerceAtLeast(0.22f)
        else -> (0.68f - (distance - 1).coerceAtLeast(0) * 0.09f).coerceAtLeast(0.26f)
    }
    val alphaAnim by animateFloatAsState(
        targetValue = targetAlpha,
        animationSpec = VeyMotion.defaultEffects(reducedMotion),
        label = "braccatoAlpha",
    )

    val highlightBg by animateColorAsState(
        targetValue = if (isPrimary && hasSync && theme.highlightGlow) {
            cs.primaryContainer.copy(alpha = 0.16f)
        } else {
            Color.Transparent
        },
        animationSpec = VeyMotion.defaultEffects(reducedMotion),
        label = "lineHighlightBg",
    )

    val targetBlur = if (
        android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.S ||
        !hasSync || isActive || reducedMotion || !theme.lucidFocus || theme.inactiveBlurDp <= 0f
    ) {
        0.dp
    } else {
        (theme.inactiveBlurDp * (distance.coerceAtMost(3) / 2f)).dp
    }
    val blurAnim by animateDpAsState(
        targetValue = targetBlur,
        animationSpec = VeyMotion.defaultEffects(reducedMotion),
        label = "braccatoBlur",
    )

    val isRightAligned = lyric.agent.equals("v2", ignoreCase = true)
    val horizontalAlign = if (isRightAligned) Alignment.End else Alignment.Start
    val textAlign = if (isRightAligned) TextAlign.End else TextAlign.Start

    val baseStyle = TextStyle(
        fontSize = theme.fontSizeSp.sp,
        lineHeight = (theme.fontSizeSp * theme.lineSpacing).sp,
        fontWeight = if (isPrimary) FontWeight.ExtraBold else FontWeight.Bold,
        letterSpacing = (-0.4).sp,
    )

    val parts = lyric.parts.orEmpty()
    val hasWordSync = parts.isNotEmpty()

    Column(
        horizontalAlignment = horizontalAlign,
        modifier = Modifier
            .fillMaxWidth()
            .graphicsLayer {
                scaleX = scaleAnim
                scaleY = scaleAnim
                translationY = if (reducedMotion) 0f else (1f - alphaAnim) * 12f
                transformOrigin = TransformOrigin(if (isRightAligned) 1f else 0f, 0.5f)
                alpha = alphaAnim
            }
            .let { mod -> if (blurAnim > 0.2.dp) mod.blur(blurAnim) else mod }
            .clip(RoundedCornerShape(18.dp))
            .background(highlightBg)
            .clickable(enabled = hasSync, onClick = onSeekLine)
            .padding(vertical = 6.dp, horizontal = 8.dp),
    ) {
        when {
            hasWordSync && isActive -> {
                val indexedParts = remember(parts) { parts.mapIndexed { idx, p -> idx to p } }
                val leadParts = remember(indexedParts) { indexedParts.filter { it.second.isBackground != true } }
                val bgParts = remember(indexedParts) { indexedParts.filter { it.second.isBackground == true } }

                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(0.dp, if (isRightAligned) Alignment.End else Alignment.Start),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    leadParts.forEach { (rawIdx, part) ->
                        BraccatoWordChip(
                            part = part,
                            positionMs = positionMs,
                            baseStyle = baseStyle,
                            theme = theme,
                            reducedMotion = reducedMotion,
                            activeColor = cs.onBackground,
                            inactiveColor = cs.onBackground.copy(alpha = 0.36f),
                            glowColor = cs.primary,
                            onClick = { onSeekPart(rawIdx) },
                        )
                    }
                }
                if (bgParts.isNotEmpty()) {
                    Spacer(Modifier.height(2.dp))
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(0.dp, if (isRightAligned) Alignment.End else Alignment.Start),
                    ) {
                        val bgStyle = baseStyle.copy(
                            fontSize = (theme.fontSizeSp * theme.backgroundFontScale).sp,
                            lineHeight = (theme.fontSizeSp * theme.backgroundFontScale * 1.25f).sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        bgParts.forEach { (rawIdx, part) ->
                            BraccatoWordChip(
                                part = part,
                                positionMs = positionMs,
                                baseStyle = bgStyle,
                                theme = theme,
                                reducedMotion = reducedMotion,
                                activeColor = cs.primary.copy(alpha = 0.92f),
                                inactiveColor = cs.onSurfaceVariant.copy(alpha = 0.45f),
                                glowColor = cs.primary,
                                onClick = { onSeekPart(rawIdx) },
                            )
                        }
                    }
                }
            }

            hasSync && isPrimary && !hasWordSync -> {
                // Line-sync 50ms word stagger wave from BraccatoEngine.lineSyncPhase
                val words = remember(lyric.words) { lyric.words.split(Regex("\\s+")).filter { it.isNotEmpty() } }
                val (started, _) = BraccatoEngine.lineSyncPhase(lyric, positionMs)
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp, if (isRightAligned) Alignment.End else Alignment.Start),
                ) {
                    words.forEachIndexed { idx, w ->
                        val lit = idx < started
                        val c by animateColorAsState(
                            targetValue = if (lit) cs.onBackground else cs.onBackground.copy(alpha = 0.45f),
                            animationSpec = VeyMotion.fastEffects(reducedMotion),
                            label = "stagger$idx",
                        )
                        val wordScale by animateFloatAsState(
                            targetValue = if (lit && !reducedMotion) 1.03f else 1f,
                            animationSpec = VeyMotion.fastSpatial(reducedMotion),
                            label = "staggerScale$idx",
                        )
                        Text(
                            text = w,
                            style = baseStyle,
                            color = c,
                            modifier = Modifier.graphicsLayer {
                                scaleX = wordScale
                                scaleY = wordScale
                            },
                        )
                    }
                }
            }

            else -> {
                Text(
                    text = lyric.words,
                    style = baseStyle,
                    color = if (isPrimary) cs.onBackground else cs.onSurfaceVariant,
                    textAlign = textAlign,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }

        if (showRomanization && !lyric.romanization.isNullOrBlank()) {
            Spacer(Modifier.height(4.dp))
            Text(
                text = lyric.romanization,
                color = if (isActive) cs.primary.copy(alpha = 0.92f) else cs.onSurfaceVariant.copy(alpha = 0.68f),
                style = MaterialTheme.typography.bodySmall.copy(
                    fontSize = 13.sp,
                    lineHeight = 18.sp,
                    fontWeight = FontWeight.Medium,
                    letterSpacing = 0.3.sp,
                ),
                textAlign = textAlign,
            )
        }

        val translationText = lyric.translation?.text ?: lyric.translations?.values?.firstOrNull()
        if (showTranslation && !translationText.isNullOrBlank()) {
            Spacer(Modifier.height(4.dp))
            Text(
                text = translationText,
                color = if (isActive) cs.onSurface.copy(alpha = 0.86f) else cs.onSurfaceVariant.copy(alpha = 0.62f),
                style = MaterialTheme.typography.bodyMedium.copy(
                    fontSize = 14.sp,
                    lineHeight = 20.sp,
                ),
                textAlign = textAlign,
            )
        }
    }
}

@Composable
private fun BraccatoWordChip(
    part: BraccatoPart,
    positionMs: Double,
    baseStyle: TextStyle,
    theme: BraccatoTheme,
    reducedMotion: Boolean,
    activeColor: Color,
    inactiveColor: Color,
    glowColor: Color,
    onClick: () -> Unit,
) {
    val start = part.startTimeMs
    val dur = part.durationMs.coerceAtLeast(120.0)
    val end = start + dur
    val rawProgress = ((positionMs - start) / dur).toFloat()
    val progress = rawProgress.coerceIn(0f, 1f)
    val isCurrentlySung = positionMs >= start && positionMs < end
    val isCompleted = positionMs >= end
    val isLongWord = dur >= theme.longWordThresholdMs

    // Letter wave lift & wobble peak from braccato-themes
    val liftY = if (!reducedMotion && theme.letterWave && isCurrentlySung) {
        val arc = sin(progress * PI).toFloat()
        val emPx = theme.fontSizeSp
        theme.letterWaveYEm * emPx * arc
    } else 0f

    val wobbleScale = if (!reducedMotion && theme.wordWobble && isCurrentlySung && isLongWord) {
        val arc = sin(progress * PI).toFloat()
        1f + (theme.wobblePeak.scaleX - 1f) * arc * 1.4f
    } else if (!reducedMotion && theme.letterWave && isCurrentlySung) {
        1f + 0.03f * sin(progress * PI).toFloat()
    } else 1f

    // Spring pop when a word starts singing, settles gently after it finishes.
    val popScale by animateFloatAsState(
        targetValue = when {
            reducedMotion -> 1f
            isCurrentlySung && theme.wordWobble -> 1.035f
            else -> 1f
        },
        animationSpec = VeyMotion.fastSpatial(reducedMotion),
        label = "wordPopScale",
    )
    val glowStrength by animateFloatAsState(
        targetValue = if (isCurrentlySung && !reducedMotion && theme.highlightGlow) 1f else 0f,
        animationSpec = VeyMotion.fastEffects(reducedMotion),
        label = "wordGlowStrength",
    )

    val rawWordText = part.words
    val trimmedWord = rawWordText.trim()
    if (trimmedWord.isEmpty()) return
    // Preserve inter-span spacing from TTML/LRC/QRC. Compose may trim trailing plain
    // spaces in a single Text item, so convert edge whitespace to non-breaking spaces.
    val hasLeadingSpace = rawWordText.firstOrNull()?.isWhitespace() == true
    val hasTrailingSpace = rawWordText.lastOrNull()?.isWhitespace() == true
    val textToDraw = buildString {
        if (hasLeadingSpace) append('\u00A0')
        append(trimmedWord)
        if (hasTrailingSpace) append('\u00A0')
    }

    Box(
        modifier = Modifier
            .graphicsLayer {
                translationY = liftY
                scaleX = wobbleScale * popScale
                scaleY = wobbleScale * popScale
            }
            .clickable(onClick = onClick),
    ) {
        if (!theme.highlightSwipe || reducedMotion) {
            Text(
                text = textToDraw,
                style = baseStyle,
                color = if (isCurrentlySung || isCompleted) activeColor else inactiveColor,
            )
        } else {
            // Base dim layer
            Text(
                text = textToDraw,
                style = baseStyle,
                color = inactiveColor,
            )
            // Soft glow halo while actively singing a word (Android 12+ real blur, graceful alpha fallback below)
            if (theme.highlightGlow && glowStrength > 0.01f) {
                val isS = android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S
                val glowAlpha = ((if (isS) 0.42f else 0.22f) * sin(progress * PI).toFloat() * glowStrength).coerceIn(0f, 0.42f)
                Text(
                    text = textToDraw,
                    style = baseStyle,
                    color = glowColor.copy(alpha = glowAlpha),
                    modifier = if (isS) Modifier.blur(8.dp) else Modifier,
                )
            }
            // Sweeping opaque fill clipped by a smooth linear gradient mask driven at 60/120fps
            if (progress > 0f) {
                val feather = 0.24f
                Text(
                    text = textToDraw,
                    style = baseStyle,
                    color = activeColor,
                    modifier = Modifier
                        .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                        .drawWithContent {
                            drawContent()
                            if (progress < 0.996f) {
                                val edge = progress * (1f + feather) - feather / 2f
                                val c0 = (edge - feather / 2f).coerceIn(0f, 1f)
                                val c1 = (edge + feather / 2f).coerceIn(0f, 1f)
                                if (c1 > c0) {
                                    drawRect(
                                        brush = Brush.horizontalGradient(
                                            0f to Color.Black,
                                            c0 to Color.Black,
                                            c1 to Color.Transparent,
                                            1f to Color.Transparent,
                                        ),
                                        blendMode = BlendMode.DstIn,
                                    )
                                } else {
                                    drawRect(
                                        brush = Brush.horizontalGradient(
                                            0f to Color.Black,
                                            c0 to Color.Black,
                                            1f to Color.Transparent,
                                        ),
                                        blendMode = BlendMode.DstIn,
                                    )
                                }
                            }
                        },
                )
            }
        }
    }
}

/**
 * Port of Braccato's rising-water instrumental music-note silhouette (`instrumental-note.svg`).
 */
@Composable
private fun BraccatoInstrumentalBreak(
    lyric: BraccatoLyric,
    positionMs: Double,
    role: BraccatoEngine.StageRole,
    theme: BraccatoTheme,
    onClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val reduced = isReducedMotion
    val isActive = role == BraccatoEngine.StageRole.CURRENT
    val dur = lyric.durationMs.coerceAtLeast(1000.0)
    val fillLevel = ((positionMs - lyric.startTimeMs) / dur).toFloat().coerceIn(0f, 1f)

    val alpha by animateFloatAsState(
        targetValue = if (isActive) 1f else 0.3f,
        animationSpec = VeyMotion.defaultEffects(reduced),
        label = "instAlpha",
    )
    val animatedFill by animateFloatAsState(
        targetValue = fillLevel,
        animationSpec = VeyMotion.defaultEffects(reduced),
        label = "instFill",
    )
    val containerBg by animateColorAsState(
        targetValue = if (isActive) cs.primaryContainer.copy(alpha = 0.34f) else cs.surfaceContainerLow.copy(alpha = 0.72f),
        animationSpec = VeyMotion.defaultEffects(reduced),
        label = "instContainerBg",
    )

    val infinite = rememberInfiniteTransition(label = "instWave")
    val phase by infinite.animateFloat(
        initialValue = 0f,
        targetValue = (2 * PI).toFloat(),
        animationSpec = infiniteRepeatable(tween(1500, easing = LinearEasing), RepeatMode.Restart),
        label = "wavePhase",
    )

    // Note path ported directly from vey/third-party/braccato-rust/crates/slint/ui/instrumental-note.svg
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .alpha(alpha)
            .clip(RoundedCornerShape(18.dp))
            .background(containerBg)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Canvas(modifier = Modifier.size(34.dp)) {
            val s = size.minDimension / 24f
            val notePath = Path().apply {
                moveTo(10f, 21f)
                cubicTo(8.35f, 21f, 7.175f, 19.825f, 6f, 17f)
                cubicTo(6f, 14.175f, 7.175f, 13f, 10f, 13f)
                lineTo(12f, 13.55f)
                lineTo(12f, 4f)
                cubicTo(12f, 3.575f, 12.288f, 3.288f, 13f, 3f)
                lineTo(17f, 3f)
                cubicTo(17.425f, 3f, 17.713f, 3.288f, 18f, 4f)
                lineTo(18f, 6f)
                cubicTo(18f, 6.425f, 17.712f, 6.713f, 17f, 7f)
                lineTo(14f, 7f)
                lineTo(14f, 17f)
                cubicTo(14f, 18.65f, 12.825f, 19.825f, 10f, 21f)
                close()
            }
            val breathe = if (isActive && !reduced) 1f + 0.05f * sin(phase) else 1f
            scale(scaleX = s * breathe, scaleY = s * breathe, pivot = Offset(12f * s, 12f * s)) {
                // Dim silhouette
                drawPath(notePath, color = cs.onSurfaceVariant.copy(alpha = 0.28f))
                if (theme.animateInstrumental && isActive && !reduced) {
                    clipPath(notePath) {
                        val waterTop = 21f - (animatedFill * 18f)
                        val wavePath = Path().apply {
                            moveTo(0f, 24f)
                            lineTo(0f, waterTop)
                            for (x in 0..24 step 2) {
                                val wy = waterTop + sin(x * 0.45f + phase) * 0.9f
                                lineTo(x.toFloat(), wy)
                            }
                            lineTo(24f, 24f)
                            close()
                        }
                        drawPath(wavePath, color = cs.primary)
                    }
                } else if (isActive) {
                    drawPath(notePath, color = cs.primary)
                }
            }
        }
        // Subtle 3-dot progress pulse matching Apple Music / Metrolist
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            repeat(3) { i ->
                val dotThreshold = (i + 1) / 3f
                val lit = isActive && animatedFill >= (dotThreshold - 0.33f)
                val pulse = if (lit && !reduced) 1f + 0.25f * sin(phase + i * 1.4f) else 1f
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .graphicsLayer {
                            scaleX = pulse
                            scaleY = pulse
                        }
                        .clip(CircleShape)
                        .background(if (lit) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.3f)),
                )
            }
        }
    }
}
