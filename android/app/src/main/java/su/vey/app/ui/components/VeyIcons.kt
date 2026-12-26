package su.vey.app.ui.components

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/**
 * Exact ports of Vey's original Lucide/desktop SVG icons from vey/assets/icons/.
 */
object VeyIcons {
    private const val STROKE = 1.9f

    val Play: ImageVector by lazy {
        ImageVector.Builder("VeyPlay", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = SolidColor(Color.White),
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(6f, 4.75f)
                curveTo(6f, 3.85f, 7.0f, 3.3f, 7.8f, 3.78f)
                lineTo(19.4f, 10.95f)
                curveTo(20.15f, 11.42f, 20.15f, 12.58f, 19.4f, 13.05f)
                lineTo(7.8f, 20.22f)
                curveTo(7.0f, 20.7f, 6f, 20.15f, 6f, 19.25f)
                close()
            }
        }.build()
    }

    val Pause: ImageVector by lazy {
        ImageVector.Builder("VeyPause", 24.dp, 24.dp, 24f, 24f).apply {
            path(fill = SolidColor(Color.White)) {
                moveTo(6.5f, 4f); lineTo(9.5f, 4f)
                arcTo(1.2f, 1.2f, 0f, false, true, 10.7f, 5.2f)
                lineTo(10.7f, 18.8f)
                arcTo(1.2f, 1.2f, 0f, false, true, 9.5f, 20f)
                lineTo(6.5f, 20f)
                arcTo(1.2f, 1.2f, 0f, false, true, 5.3f, 18.8f)
                lineTo(5.3f, 5.2f)
                arcTo(1.2f, 1.2f, 0f, false, true, 6.5f, 4f)
                close()
                moveTo(14.5f, 4f); lineTo(17.5f, 4f)
                arcTo(1.2f, 1.2f, 0f, false, true, 18.7f, 5.2f)
                lineTo(18.7f, 18.8f)
                arcTo(1.2f, 1.2f, 0f, false, true, 17.5f, 20f)
                lineTo(14.5f, 20f)
                arcTo(1.2f, 1.2f, 0f, false, true, 13.3f, 18.8f)
                lineTo(13.3f, 5.2f)
                arcTo(1.2f, 1.2f, 0f, false, true, 14.5f, 4f)
                close()
            }
        }.build()
    }

    val SkipForward: ImageVector by lazy {
        ImageVector.Builder("VeySkipForward", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(19f, 5f); lineTo(19f, 19f)
                moveTo(5.2f, 5.5f); lineTo(15.2f, 12f); lineTo(5.2f, 18.5f); close()
            }
        }.build()
    }

    val SkipBack: ImageVector by lazy {
        ImageVector.Builder("VeySkipBack", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(5f, 5f); lineTo(5f, 19f)
                moveTo(18.8f, 5.5f); lineTo(8.8f, 12f); lineTo(18.8f, 18.5f); close()
            }
        }.build()
    }

    val Shuffle: ImageVector by lazy {
        ImageVector.Builder("VeyShuffle", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(18f, 14f); lineTo(22f, 18f); lineTo(18f, 22f)
                moveTo(18f, 2f); lineTo(22f, 6f); lineTo(18f, 10f)
                moveTo(2f, 18f); lineTo(5f, 18f); lineTo(14f, 6f); lineTo(22f, 6f)
                moveTo(2f, 6f); lineTo(5f, 6f); lineTo(8.5f, 10.5f)
                moveTo(14f, 18f); lineTo(22f, 18f)
                moveTo(11.8f, 15f); lineTo(14f, 18f)
            }
        }.build()
    }

    val Repeat: ImageVector by lazy {
        ImageVector.Builder("VeyRepeat", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(17f, 2f); lineTo(21f, 6f); lineTo(17f, 10f)
                moveTo(3f, 11f); lineTo(3f, 10f); quadTo(3f, 6f, 7f, 6f); lineTo(21f, 6f)
                moveTo(7f, 22f); lineTo(3f, 18f); lineTo(7f, 14f)
                moveTo(21f, 13f); lineTo(21f, 14f); quadTo(21f, 18f, 17f, 18f); lineTo(3f, 18f)
            }
        }.build()
    }

    val Captions: ImageVector by lazy {
        ImageVector.Builder("VeyCaptions", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(5f, 5f); lineTo(19f, 5f)
                quadTo(21f, 5f, 21f, 7f); lineTo(21f, 17f)
                quadTo(21f, 19f, 19f, 19f); lineTo(5f, 19f)
                quadTo(3f, 19f, 3f, 17f); lineTo(3f, 7f)
                quadTo(3f, 5f, 5f, 5f); close()
                moveTo(7f, 15f); lineTo(11f, 15f)
                moveTo(15f, 15f); lineTo(17f, 15f)
                moveTo(7f, 11f); lineTo(9f, 11f)
                moveTo(13f, 11f); lineTo(17f, 11f)
            }
        }.build()
    }

    val ListMusic: ImageVector by lazy {
        ImageVector.Builder("VeyListMusic", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(16f, 5f); lineTo(3f, 5f)
                moveTo(11f, 12f); lineTo(3f, 12f)
                moveTo(11f, 19f); lineTo(3f, 19f)
                moveTo(21f, 16f); lineTo(21f, 5f)
                moveTo(21f, 16f)
                arcTo(3f, 3f, 0f, true, true, 15f, 16f)
                arcTo(3f, 3f, 0f, true, true, 21f, 16f)
            }
        }.build()
    }

    val Home: ImageVector by lazy {
        ImageVector.Builder("VeyHome", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(3f, 10f); lineTo(12f, 3f); lineTo(21f, 10f)
                lineTo(21f, 19f); quadTo(21f, 21f, 19f, 21f)
                lineTo(5f, 21f); quadTo(3f, 21f, 3f, 19f); close()
                moveTo(9f, 21f); lineTo(9f, 13f); lineTo(15f, 13f); lineTo(15f, 21f)
            }
        }.build()
    }

    val Search: ImageVector by lazy {
        ImageVector.Builder("VeySearch", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(21f, 21f); lineTo(16.66f, 16.66f)
                moveTo(19f, 11f)
                arcTo(8f, 8f, 0f, true, true, 3f, 11f)
                arcTo(8f, 8f, 0f, true, true, 19f, 11f)
            }
        }.build()
    }

    val Library: ImageVector by lazy {
        ImageVector.Builder("VeyLibrary", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(16f, 6f); lineTo(20f, 20f)
                moveTo(12f, 6f); lineTo(12f, 20f)
                moveTo(8f, 8f); lineTo(8f, 20f)
                moveTo(4f, 4f); lineTo(4f, 20f)
            }
        }.build()
    }

    val Settings: ImageVector by lazy {
        ImageVector.Builder("VeySettings", 24.dp, 24.dp, 24f, 24f).apply {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(9.671f, 4.136f)
                arcTo(2.34f, 2.34f, 0f, false, true, 14.33f, 4.136f)
                arcTo(2.34f, 2.34f, 0f, false, false, 17.649f, 6.051f)
                arcTo(2.34f, 2.34f, 0f, false, true, 19.979f, 10.084f)
                arcTo(2.34f, 2.34f, 0f, false, false, 19.979f, 13.915f)
                arcTo(2.34f, 2.34f, 0f, false, true, 17.649f, 17.948f)
                arcTo(2.34f, 2.34f, 0f, false, false, 14.33f, 19.863f)
                arcTo(2.34f, 2.34f, 0f, false, true, 9.671f, 19.863f)
                arcTo(2.34f, 2.34f, 0f, false, false, 6.351f, 17.948f)
                arcTo(2.34f, 2.34f, 0f, false, true, 4.021f, 13.915f)
                arcTo(2.34f, 2.34f, 0f, false, false, 4.021f, 10.084f)
                arcTo(2.34f, 2.34f, 0f, false, true, 6.35f, 6.051f)
                arcTo(2.34f, 2.34f, 0f, false, false, 9.669f, 4.136f)
                close()
                moveTo(15f, 12f)
                arcTo(3f, 3f, 0f, true, true, 9f, 12f)
                arcTo(3f, 3f, 0f, true, true, 15f, 12f)
            }
        }.build()
    }
}
