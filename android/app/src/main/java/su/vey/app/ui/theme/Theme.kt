package su.vey.app.ui.theme

import android.graphics.Bitmap
import android.os.Build
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import su.vey.app.data.ThemeMode
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

// Legacy color exports retained for compatibility with any existing references.
val VeyBg = Color(0xFF000000)
val VeySurface = Color(0xFF0C0D12)
val VeySurfaceRaised = Color(0xFF171A23)
val VeySurfaceHigh = Color(0xFF1F2330)
val VeyBorder = Color(0xFF232A36)
val VeyBorderStrong = Color(0xFF333D4D)
val VeyInk = Color(0xFFF1F3F9)
val VeyInkSoft = Color(0xFFDDDDDD)
val VeyInkMuted = Color(0xFFA7B0C0)
val VeyInkFaint = Color(0xFF7B8598)
val VeyBrand = Color(0xFFA8C7FA)
val VeyBrandDeep = Color(0xFF7BAEFF)
val VeyDanger = Color(0xFFF87171)
val VeyOk = Color(0xFF34D399)

val LocalReducedMotion = staticCompositionLocalOf { false }
val LocalIsLightTheme = staticCompositionLocalOf { false }
val LocalAccentTint = staticCompositionLocalOf { Color(0xFF7BAEFF) }

object VeyMotion {
    // Material 3 Expressive spring set (md3.io / m3.material.io motion specs).
    // Spatial springs carry shape, position and size; effect springs carry color,
    // alpha and elevation with no bounce. Reduced motion collapses to short fades.
    fun <T> fastSpatial(reduced: Boolean) =
        if (reduced) tween<T>(durationMillis = 90)
        else spring<T>(dampingRatio = 0.6f, stiffness = 800f)

    fun <T> defaultSpatial(reduced: Boolean) =
        if (reduced) tween<T>(durationMillis = 150)
        else spring<T>(dampingRatio = 0.8f, stiffness = 380f)

    fun <T> slowSpatial(reduced: Boolean) =
        if (reduced) tween<T>(durationMillis = 190)
        else spring<T>(dampingRatio = 0.8f, stiffness = 200f)

    fun <T> fastEffects(reduced: Boolean) =
        if (reduced) tween<T>(durationMillis = 80)
        else spring<T>(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = 3800f)

    fun <T> defaultEffects(reduced: Boolean) =
        if (reduced) tween<T>(durationMillis = 120)
        else spring<T>(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = 1600f)

    fun <T> slowEffects(reduced: Boolean) =
        if (reduced) tween<T>(durationMillis = 180)
        else spring<T>(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = 800f)

    // md3.io loading-indicator morph spring: damping 0.6, stiffness 200.
    fun <T> expressiveMorph(reduced: Boolean) =
        if (reduced) tween<T>(durationMillis = 120)
        else spring<T>(dampingRatio = 0.6f, stiffness = 200f)

    // Emphasized easing curves for tween-driven transitions (md3.io motion styles).
    val emphasized: CubicBezierEasing = CubicBezierEasing(0.05f, 0.7f, 0.1f, 1f)
    val emphasizedAccelerate: CubicBezierEasing = CubicBezierEasing(0.3f, 0f, 0.8f, 0.15f)
    val standard: CubicBezierEasing = CubicBezierEasing(0.2f, 0f, 0f, 1f)

    // Smooth enter/exit tween pair for shared-axis content transitions.
    fun <T> enterTween(reduced: Boolean) =
        tween<T>(durationMillis = if (reduced) 0 else 300, easing = emphasized)

    fun <T> exitTween(reduced: Boolean) =
        tween<T>(durationMillis = if (reduced) 0 else 180, easing = emphasizedAccelerate)
}

// md3.io shape scale: xs 4, s 8, m 12, l 16, xl 28.
val VeyShapes = Shapes(
    extraSmall = RoundedCornerShape(4.dp),
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

// Expanded expressive shapes beyond the five MaterialTheme slots.
object VeyExpressiveShapes {
    val largeIncreased = RoundedCornerShape(20.dp)
    val extraLargeIncreased = RoundedCornerShape(32.dp)
    val extraExtraLarge = RoundedCornerShape(48.dp)
    val full = RoundedCornerShape(percent = 50)
}

// md3.io type scale: display 57/45/36, headline 32/28/24, title 22/16/14,
// body 16/14/12, label 14/12/11.
val VeyTypography = Typography(
    displayLarge = TextStyle(
        fontSize = 57.sp,
        lineHeight = 64.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = (-0.25).sp,
    ),
    displayMedium = TextStyle(
        fontSize = 45.sp,
        lineHeight = 52.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = 0.sp,
    ),
    displaySmall = TextStyle(
        fontSize = 36.sp,
        lineHeight = 44.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = 0.sp,
    ),
    headlineLarge = TextStyle(
        fontSize = 32.sp,
        lineHeight = 40.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = 0.sp,
    ),
    headlineMedium = TextStyle(
        fontSize = 28.sp,
        lineHeight = 36.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = 0.sp,
    ),
    headlineSmall = TextStyle(
        fontSize = 24.sp,
        lineHeight = 32.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 0.sp,
    ),
    titleLarge = TextStyle(
        fontSize = 22.sp,
        lineHeight = 28.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = 0.sp,
    ),
    titleMedium = TextStyle(
        fontSize = 16.sp,
        lineHeight = 24.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 0.15.sp,
    ),
    titleSmall = TextStyle(
        fontSize = 14.sp,
        lineHeight = 20.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 0.1.sp,
    ),
    bodyLarge = TextStyle(
        fontSize = 16.sp,
        lineHeight = 24.sp,
        fontWeight = FontWeight.Normal,
        letterSpacing = 0.5.sp,
    ),
    bodyMedium = TextStyle(
        fontSize = 14.sp,
        lineHeight = 20.sp,
        fontWeight = FontWeight.Normal,
        letterSpacing = 0.25.sp,
    ),
    bodySmall = TextStyle(
        fontSize = 12.sp,
        lineHeight = 16.sp,
        fontWeight = FontWeight.Normal,
        letterSpacing = 0.4.sp,
    ),
    labelLarge = TextStyle(
        fontSize = 14.sp,
        lineHeight = 20.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 0.1.sp,
    ),
    labelMedium = TextStyle(
        fontSize = 12.sp,
        lineHeight = 16.sp,
        fontWeight = FontWeight.Medium,
        letterSpacing = 0.5.sp,
    ),
    labelSmall = TextStyle(
        fontSize = 11.sp,
        lineHeight = 16.sp,
        fontWeight = FontWeight.Medium,
        letterSpacing = 0.5.sp,
    ),
)

// Preset color schemes matching vey-theme-engine/presets.json
val VeyObsidianScheme = darkColorScheme(
    primary = Color(0xFFA8C7FA),
    onPrimary = Color(0xFF062146),
    primaryContainer = Color(0xFF1A3A68),
    onPrimaryContainer = Color(0xFFD6E3FF),
    secondary = Color(0xFF7BAEFF),
    onSecondary = Color(0xFF071B36),
    secondaryContainer = Color(0xFF1D2C44),
    onSecondaryContainer = Color(0xFFD6E3FF),
    tertiary = Color(0xFFB5C7E8),
    onTertiary = Color(0xFF16243A),
    background = Color(0xFF000000),
    onBackground = Color(0xFFF5F5F5),
    surface = Color(0xFF0C0D12),
    onSurface = Color(0xFFF5F5F5),
    surfaceVariant = Color(0xFF171A23),
    onSurfaceVariant = Color(0xFFBDBDBD),
    surfaceContainerLowest = Color(0xFF000000),
    surfaceContainerLow = Color(0xFF0C0D12),
    surfaceContainer = Color(0xFF11131A),
    surfaceContainerHigh = Color(0xFF171A23),
    surfaceContainerHighest = Color(0xFF1F2330),
    outline = Color(0xFF475066),
    outlineVariant = Color(0xFF2B3040),
    error = Color(0xFFF87171),
    onError = Color(0xFF330606),
    errorContainer = Color(0xFF4C1515),
    onErrorContainer = Color(0xFFFECACA),
)

val VeyLimeScheme = darkColorScheme(
    primary = Color(0xFFBAFB20),
    onPrimary = Color(0xFF111E02),
    primaryContainer = Color(0xFF1E3606),
    onPrimaryContainer = Color(0xFFDCFF85),
    secondary = Color(0xFFA6E815),
    onSecondary = Color(0xFF142404),
    secondaryContainer = Color(0xFF1A2A10),
    onSecondaryContainer = Color(0xFFD4F588),
    tertiary = Color(0xFF68D391),
    onTertiary = Color(0xFF062413),
    background = Color(0xFF000000),
    onBackground = Color(0xFFF5F5F5),
    surface = Color(0xFF060A04),
    onSurface = Color(0xFFF5F5F5),
    surfaceVariant = Color(0xFF11190D),
    onSurfaceVariant = Color(0xFFBAC5B2),
    surfaceContainerLowest = Color(0xFF000000),
    surfaceContainerLow = Color(0xFF080D06),
    surfaceContainer = Color(0xFF0D140A),
    surfaceContainerHigh = Color(0xFF131D0F),
    surfaceContainerHighest = Color(0xFF1A2615),
    outline = Color(0xFF435438),
    outlineVariant = Color(0xFF26331E),
    error = Color(0xFFF87171),
    onError = Color(0xFF330606),
    errorContainer = Color(0xFF4C1515),
    onErrorContainer = Color(0xFFFECACA),
)

val VeySageScheme = darkColorScheme(
    primary = Color(0xFFB5D08A),
    onPrimary = Color(0xFF162409),
    primaryContainer = Color(0xFF344225),
    onPrimaryContainer = Color(0xFFDDEEC0),
    secondary = Color(0xFFCBE2A6),
    onSecondary = Color(0xFF1A280A),
    secondaryContainer = Color(0xFF26311E),
    onSecondaryContainer = Color(0xFFDCE9C5),
    tertiary = Color(0xFFA8C9B5),
    onTertiary = Color(0xFF11261C),
    background = Color(0xFF000000),
    onBackground = Color(0xFFF5F5F5),
    surface = Color(0xFF0C100B),
    onSurface = Color(0xFFF5F5F5),
    surfaceVariant = Color(0xFF181E16),
    onSurfaceVariant = Color(0xFFBDBDBD),
    surfaceContainerLowest = Color(0xFF000000),
    surfaceContainerLow = Color(0xFF0C100B),
    surfaceContainer = Color(0xFF10140F),
    surfaceContainerHigh = Color(0xFF181E16),
    surfaceContainerHighest = Color(0xFF222A1F),
    outline = Color(0xFF485543),
    outlineVariant = Color(0xFF2B3527),
    error = Color(0xFFF87171),
    onError = Color(0xFF330606),
    errorContainer = Color(0xFF4C1515),
    onErrorContainer = Color(0xFFFECACA),
)

val VeyFrostScheme = androidx.compose.material3.lightColorScheme(
    primary = Color(0xFF1B5EE3),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFD6E4FF),
    onPrimaryContainer = Color(0xFF0A255C),
    secondary = Color(0xFF3474EB),
    onSecondary = Color(0xFFFFFFFF),
    secondaryContainer = Color(0xFFE2ECFD),
    onSecondaryContainer = Color(0xFF15294E),
    tertiary = Color(0xFF4F46E5),
    onTertiary = Color(0xFFFFFFFF),
    background = Color(0xFFF4F7FC),
    onBackground = Color(0xFF0E131D),
    surface = Color(0xFFFFFFFF),
    onSurface = Color(0xFF0E131D),
    surfaceVariant = Color(0xFFEDF2FA),
    onSurfaceVariant = Color(0xFF4B5468),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFF9FBFF),
    surfaceContainer = Color(0xFFEEF3FB),
    surfaceContainerHigh = Color(0xFFE4ECF8),
    surfaceContainerHighest = Color(0xFFD8E3F4),
    outline = Color(0xFF8C96AA),
    outlineVariant = Color(0xFFD2DCEC),
    error = Color(0xFFDC2626),
    onError = Color(0xFFFFFFFF),
    errorContainer = Color(0xFFFEE2E2),
    onErrorContainer = Color(0xFF7F1D1D),
)

val VeyMonoScheme = darkColorScheme(
    primary = Color(0xFFF5F5F5),
    onPrimary = Color(0xFF000000),
    primaryContainer = Color(0xFF262626),
    onPrimaryContainer = Color(0xFFF5F5F5),
    secondary = Color(0xFFD4D4D4),
    onSecondary = Color(0xFF0F0F0F),
    secondaryContainer = Color(0xFF222222),
    onSecondaryContainer = Color(0xFFEEEEEE),
    tertiary = Color(0xFFA3A3A3),
    onTertiary = Color(0xFF141414),
    background = Color(0xFF000000),
    onBackground = Color(0xFFF5F5F5),
    surface = Color(0xFF0A0A0A),
    onSurface = Color(0xFFF5F5F5),
    surfaceVariant = Color(0xFF161616),
    onSurfaceVariant = Color(0xFFA3A3A3),
    surfaceContainerLowest = Color(0xFF000000),
    surfaceContainerLow = Color(0xFF0A0A0A),
    surfaceContainer = Color(0xFF111111),
    surfaceContainerHigh = Color(0xFF1B1B1B),
    surfaceContainerHighest = Color(0xFF262626),
    outline = Color(0xFF525252),
    outlineVariant = Color(0xFF2E2E2E),
    error = Color(0xFFF87171),
    onError = Color(0xFF330606),
    errorContainer = Color(0xFF4C1515),
    onErrorContainer = Color(0xFFFECACA),
)

fun contrastRatio(a: Color, b: Color): Float {
    val l1 = a.luminance()
    val l2 = b.luminance()
    val bright = max(l1, l2)
    val dark = min(l1, l2)
    return ((bright + 0.05f) / (dark + 0.05f))
}

fun extractSeedColor(bitmap: Bitmap): Color? {
    val scaled = try {
        Bitmap.createScaledBitmap(bitmap, 24, 24, true)
    } catch (_: Exception) {
        return null
    }
    var bestScore = -1f
    var bestColor: Color? = null
    val hsv = FloatArray(3)
    var rSum = 0L
    var gSum = 0L
    var bSum = 0L
    var count = 0

    for (y in 0 until scaled.height) {
        for (x in 0 until scaled.width) {
            val pixel = scaled.getPixel(x, y)
            val a = (pixel ushr 24) and 0xFF
            if (a < 180) continue
            val r = (pixel ushr 16) and 0xFF
            val g = (pixel ushr 8) and 0xFF
            val b = pixel and 0xFF
            rSum += r
            gSum += g
            bSum += b
            count++
            android.graphics.Color.RGBToHSV(r, g, b, hsv)
            val sat = hsv[1]
            val value = hsv[2]
            if (value < 0.16f || value > 0.96f) continue
            val score = sat * 2.2f + (1f - abs(value - 0.58f))
            if (score > bestScore && sat > 0.22f) {
                bestScore = score
                bestColor = Color(r, g, b)
            }
        }
    }
    if (scaled != bitmap) {
        try {
            scaled.recycle()
        } catch (_: Exception) {
        }
    }
    if (bestColor != null) return bestColor
    if (count == 0) return null
    return Color((rSum / count).toInt(), (gSum / count).toInt(), (bSum / count).toInt())
}

fun buildDynamicDarkSchemeFromSeed(seed: Color): ColorScheme {
    val hsv = FloatArray(3)
    android.graphics.Color.colorToHSV(seed.toArgb(), hsv)
    val hue = hsv[0]
    val sat = hsv[1].coerceIn(0.28f, 0.72f)

    fun hsl(h: Float, s: Float, l: Float): Color =
        Color.hsl(((h % 360f) + 360f) % 360f, s.coerceIn(0f, 1f), l.coerceIn(0f, 1f))

    var primary = hsl(hue, sat.coerceAtLeast(0.45f), 0.76f)
    val onPrimary = hsl(hue, sat.coerceAtLeast(0.4f), 0.10f)
    if (contrastRatio(primary, onPrimary) < 4.5f) {
        primary = hsl(hue, sat.coerceAtLeast(0.42f), 0.84f)
    }
    val secondary = hsl(hue + 22f, (sat * 0.75f).coerceAtLeast(0.24f), 0.74f)
    val tertiary = hsl(hue - 38f, (sat * 0.72f).coerceAtLeast(0.26f), 0.76f)
    val neutralSat = (sat * 0.22f).coerceIn(0.05f, 0.18f)

    return darkColorScheme(
        primary = primary,
        onPrimary = onPrimary,
        primaryContainer = hsl(hue, (sat * 0.78f).coerceIn(0.28f, 0.62f), 0.24f),
        onPrimaryContainer = hsl(hue, (sat * 0.8f).coerceIn(0.35f, 0.75f), 0.90f),
        secondary = secondary,
        onSecondary = hsl(hue + 22f, 0.35f, 0.12f),
        secondaryContainer = hsl(hue, neutralSat + 0.08f, 0.18f),
        onSecondaryContainer = hsl(hue, 0.35f, 0.90f),
        tertiary = tertiary,
        onTertiary = hsl(hue - 38f, 0.35f, 0.12f),
        background = hsl(hue, neutralSat, 0.02f),
        onBackground = Color(0xFFF3F4F8),
        surface = hsl(hue, neutralSat, 0.05f),
        onSurface = Color(0xFFF3F4F8),
        surfaceVariant = hsl(hue, neutralSat + 0.04f, 0.11f),
        onSurfaceVariant = Color(0xFFBDC3D1),
        surfaceContainerLowest = Color(0xFF000000),
        surfaceContainerLow = hsl(hue, neutralSat, 0.055f),
        surfaceContainer = hsl(hue, neutralSat + 0.02f, 0.08f),
        surfaceContainerHigh = hsl(hue, neutralSat + 0.03f, 0.12f),
        surfaceContainerHighest = hsl(hue, neutralSat + 0.04f, 0.16f),
        outline = hsl(hue, neutralSat + 0.06f, 0.36f),
        outlineVariant = hsl(hue, neutralSat + 0.05f, 0.20f),
        error = Color(0xFFF87171),
        onError = Color(0xFF330606),
        errorContainer = Color(0xFF4C1515),
        onErrorContainer = Color(0xFFFECACA),
    )
}

fun previewColorsFor(mode: ThemeMode, dynamicSeed: Color?): Triple<Color, Color, Color> = when (mode) {
    ThemeMode.DYNAMIC_ART -> {
        val scheme = dynamicSeed?.let(::buildDynamicDarkSchemeFromSeed) ?: VeyObsidianScheme
        Triple(scheme.background, scheme.surfaceContainerHigh, scheme.primary)
    }
    ThemeMode.LIME -> Triple(VeyLimeScheme.background, VeyLimeScheme.surfaceContainerHigh, VeyLimeScheme.primary)
    ThemeMode.SYSTEM -> Triple(Color(0xFF0D1117), Color(0xFF1F2633), Color(0xFF9AC5FF))
    ThemeMode.OBSIDIAN -> Triple(VeyObsidianScheme.background, VeyObsidianScheme.surfaceContainerHigh, VeyObsidianScheme.primary)
    ThemeMode.SAGE -> Triple(VeySageScheme.background, VeySageScheme.surfaceContainerHigh, VeySageScheme.primary)
    ThemeMode.FROST -> Triple(VeyFrostScheme.background, VeyFrostScheme.surfaceContainerHigh, VeyFrostScheme.primary)
    ThemeMode.MONO -> Triple(VeyMonoScheme.background, VeyMonoScheme.surfaceContainerHigh, VeyMonoScheme.primary)
}

@Composable
private fun animateScheme(target: ColorScheme, reducedMotion: Boolean): ColorScheme {
    val spec = VeyMotion.slowEffects<Color>(reducedMotion)
    return target.copy(
        primary = animateColorAsState(target.primary, spec, label = "primary").value,
        onPrimary = animateColorAsState(target.onPrimary, spec, label = "onPrimary").value,
        primaryContainer = animateColorAsState(target.primaryContainer, spec, label = "primaryContainer").value,
        onPrimaryContainer = animateColorAsState(target.onPrimaryContainer, spec, label = "onPrimaryContainer").value,
        secondary = animateColorAsState(target.secondary, spec, label = "secondary").value,
        onSecondary = animateColorAsState(target.onSecondary, spec, label = "onSecondary").value,
        secondaryContainer = animateColorAsState(target.secondaryContainer, spec, label = "secondaryContainer").value,
        onSecondaryContainer = animateColorAsState(target.onSecondaryContainer, spec, label = "onSecondaryContainer").value,
        tertiary = animateColorAsState(target.tertiary, spec, label = "tertiary").value,
        onTertiary = animateColorAsState(target.onTertiary, spec, label = "onTertiary").value,
        background = animateColorAsState(target.background, spec, label = "background").value,
        onBackground = animateColorAsState(target.onBackground, spec, label = "onBackground").value,
        surface = animateColorAsState(target.surface, spec, label = "surface").value,
        onSurface = animateColorAsState(target.onSurface, spec, label = "onSurface").value,
        surfaceVariant = animateColorAsState(target.surfaceVariant, spec, label = "surfaceVariant").value,
        onSurfaceVariant = animateColorAsState(target.onSurfaceVariant, spec, label = "onSurfaceVariant").value,
        surfaceContainerLowest = animateColorAsState(target.surfaceContainerLowest, spec, label = "surfaceContainerLowest").value,
        surfaceContainerLow = animateColorAsState(target.surfaceContainerLow, spec, label = "surfaceContainerLow").value,
        surfaceContainer = animateColorAsState(target.surfaceContainer, spec, label = "surfaceContainer").value,
        surfaceContainerHigh = animateColorAsState(target.surfaceContainerHigh, spec, label = "surfaceContainerHigh").value,
        surfaceContainerHighest = animateColorAsState(target.surfaceContainerHighest, spec, label = "surfaceContainerHighest").value,
        outline = animateColorAsState(target.outline, spec, label = "outline").value,
        outlineVariant = animateColorAsState(target.outlineVariant, spec, label = "outlineVariant").value,
        error = animateColorAsState(target.error, spec, label = "error").value,
        onError = animateColorAsState(target.onError, spec, label = "onError").value,
        errorContainer = animateColorAsState(target.errorContainer, spec, label = "errorContainer").value,
        onErrorContainer = animateColorAsState(target.onErrorContainer, spec, label = "onErrorContainer").value,
    )
}

@Composable
fun VeyTheme(
    mode: ThemeMode = ThemeMode.DYNAMIC_ART,
    dynamicSeedColor: Color? = null,
    reducedMotion: Boolean = false,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val baseScheme = when (mode) {
        ThemeMode.DYNAMIC_ART -> dynamicSeedColor?.let(::buildDynamicDarkSchemeFromSeed) ?: VeyObsidianScheme
        ThemeMode.LIME -> VeyLimeScheme
        ThemeMode.SYSTEM -> {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                dynamicDarkColorScheme(context)
            } else {
                VeyObsidianScheme
            }
        }
        ThemeMode.OBSIDIAN -> VeyObsidianScheme
        ThemeMode.SAGE -> VeySageScheme
        ThemeMode.FROST -> VeyFrostScheme
        ThemeMode.MONO -> VeyMonoScheme
    }

    val animated = animateScheme(baseScheme, reducedMotion)
    val accentTint = animateColorAsState(
        targetValue = baseScheme.primary,
        animationSpec = VeyMotion.slowEffects(reducedMotion),
        label = "accentTint",
    ).value

    CompositionLocalProvider(
        LocalReducedMotion provides reducedMotion,
        LocalIsLightTheme provides mode.isLight,
        LocalAccentTint provides accentTint,
    ) {
        MaterialTheme(
            colorScheme = animated,
            shapes = VeyShapes,
            typography = VeyTypography,
            content = content,
        )
    }
}

val isLightTheme: Boolean
    @Composable
    @ReadOnlyComposable
    get() = LocalIsLightTheme.current

val isReducedMotion: Boolean
    @Composable
    @ReadOnlyComposable
    get() = LocalReducedMotion.current
