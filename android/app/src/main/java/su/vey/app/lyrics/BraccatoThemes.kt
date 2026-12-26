package su.vey.app.lyrics

/**
 * Port of `braccato-themes` (`vey/third-party/braccato-rust/crates/themes/src/lib.rs`)
 * and `braccato-highlight` (`vey/third-party/braccato-rust/crates/highlight/src/lib.rs`).
 *
 * Provides native presets (Standard, Sustain, Lucid, Karaoke, Stage) + a RICS parser.
 */
data class WobbleTransform(
    val xEm: Float = 0f,
    val yEm: Float = 0f,
    val scaleX: Float = 1f,
    val scaleY: Float = 1f,
)

data class BraccatoTheme(
    val id: String = "sustain",
    val label: String = "Sustain",
    val fontSizeSp: Float = 26f,
    val lineSpacing: Float = 1.35f,
    val activeScale: Float = 1.0f,
    val inactiveScale: Float = 0.94f,
    val targetScrollPosRatio: Float = 0.36f,
    val longWordThresholdMs: Float = 1500f,
    val wordWobble: Boolean = true,
    val wobbleDurationMs: Float = 1000f,
    val wobblePeak: WobbleTransform = WobbleTransform(xEm = 0.05f, scaleX = 1.025f),
    val letterWave: Boolean = true,
    val letterWaveYEm: Float = -0.055f,
    val letterWaveEmphasisScale: Float = 1.09f,
    val letterWaveDurationMs: Float = 900f,
    val highlightSwipe: Boolean = true,
    val highlightGlow: Boolean = true,
    val highlightFadeInMs: Float = 330f,
    val highlightFadeOutMs: Float = 500f,
    val swipeLeadRatio: Float = 0.1f,
    val swipeDurationRatio: Float = 1.6f,
    val animateLineScale: Boolean = true,
    val animateInstrumental: Boolean = true,
    val sustainBlur: Boolean = true,
    val lucidFocus: Boolean = false,
    val inactiveBlurDp: Float = 1.2f,
    val backgroundFontScale: Float = 0.72f,
) {
    companion object {
        val Presets: List<BraccatoTheme> = listOf(
            BraccatoTheme(
                id = "sustain",
                label = "Sustain",
                fontSizeSp = 27f,
                wordWobble = true,
                letterWave = true,
                highlightSwipe = true,
                highlightGlow = true,
                sustainBlur = true,
                lucidFocus = false,
                inactiveBlurDp = 1.0f,
            ),
            BraccatoTheme(
                id = "lucid",
                label = "Lucid",
                fontSizeSp = 29f,
                wordWobble = false,
                letterWave = true,
                highlightSwipe = true,
                highlightGlow = true,
                sustainBlur = true,
                lucidFocus = true,
                inactiveBlurDp = 2.4f,
                backgroundFontScale = 0.65f,
            ),
            BraccatoTheme(
                id = "karaoke",
                label = "Karaoke",
                fontSizeSp = 26f,
                wordWobble = false,
                letterWave = false,
                highlightSwipe = true,
                highlightGlow = false,
                animateLineScale = false,
                sustainBlur = false,
                lucidFocus = false,
                inactiveBlurDp = 0f,
            ),
            BraccatoTheme(
                id = "stage",
                label = "Stage",
                fontSizeSp = 31f,
                inactiveScale = 0.88f,
                wordWobble = true,
                letterWave = true,
                highlightSwipe = true,
                highlightGlow = true,
                sustainBlur = true,
                lucidFocus = true,
                inactiveBlurDp = 2.8f,
            ),
        )

        fun byId(id: String): BraccatoTheme =
            Presets.firstOrNull { it.id.equals(id, ignoreCase = true) } ?: Presets.first()
    }
}

/**
 * Port of `braccato-highlight`: lightweight lexical tokenizer for LRC/enhanced lyrics.
 * Concatenated token texts always reconstruct the exact input string.
 */
object BraccatoHighlight {
    enum class TokenKind {
        TIMESTAMP,
        TAG,
        TIMING,
        PUNCTUATION,
        TEXT,
    }

    data class Token(val kind: TokenKind, val text: String)

    fun tokenize(input: String): List<Token> {
        val tokens = ArrayList<Token>()
        var cursor = 0
        while (cursor < input.length) {
            val ch = input[cursor]
            val candidate: Pair<Int, TokenKind>? = when (ch) {
                '[' -> input.indexOf(']', cursor + 1).takeIf { it >= 0 }?.let { (it + 1) to TokenKind.TIMESTAMP }
                '<' -> input.indexOf('>', cursor + 1).takeIf { it >= 0 }?.let { (it + 1) to TokenKind.TIMING }
                '(' -> input.indexOf(')', cursor + 1).takeIf { it >= 0 }?.let { (it + 1) to TokenKind.TIMING }
                else -> null
            }
            if (candidate != null) {
                val (end, kind) = candidate
                tokens.add(Token(kind, input.substring(cursor, end)))
                cursor = end
                continue
            }
            var next = cursor + 1
            while (next < input.length && input[next] != '[' && input[next] != '<' && input[next] != '(') {
                next++
            }
            val kind = if (ch == ':' || ch == ',') TokenKind.PUNCTUATION else TokenKind.TEXT
            tokens.add(Token(kind, input.substring(cursor, next)))
            cursor = next
        }
        return tokens
    }
}
