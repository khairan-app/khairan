// The colours and the shapes of the watch: black, light words, one green (`app/ui/src/mobile`, in the dark).
package app.khairan.wrist

import android.view.accessibility.AccessibilityManager
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.traversalIndex
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.wear.compose.material3.ButtonDefaults
import androidx.wear.compose.material3.ColorScheme
import androidx.wear.compose.material3.Icon
import androidx.wear.compose.material3.Text
import kotlin.math.cos
import kotlin.math.sin
import kotlinx.coroutines.delay

object Look {
    val text = Color(0xFFF3F7F4)
    val soft = Color(0xFFB4C2BB)
    val card = Color(0xFF1C2320)
    val raised = Color(0xFF2A332F)
    val accent = Color(0xFF84DAB6)
    val button = Color(0xFF1D7055)
    val amber = Color(0xFFFFBE55)
    val live = Color(0xFFFF6A70)
    val liveText = Color(0xFFFF8187)
    val stop = Color(0xFF3E2023)
    val stopText = Color(0xFFFF9DA2)
    val pause = Color(0xFF3B2F1B)
    val seal = Color(0xFF17302A)
    val dim = Color(0xFFA4B0AA)

    val scheme = ColorScheme(
        primary = button, primaryDim = button, primaryContainer = button, onPrimary = Color.White, onPrimaryContainer = Color.White,
        surfaceContainerLow = card, surfaceContainer = card, surfaceContainerHigh = raised, onSurface = text, onSurfaceVariant = soft, onBackground = text,
    )

    @Composable
    fun quiet() = ButtonDefaults.buttonColors(containerColor = card, contentColor = text, secondaryContentColor = soft, iconColor = accent)
}

object Icons {
    private fun of(path: String, filled: Boolean = false) = ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        .addPath(
            addPathNodes(path), fill = if (filled) SolidColor(Color.White) else null, stroke = SolidColor(Color.White), strokeLineWidth = 1.9f,
            strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round,
        ).build()

    val microphone = of("M12 3.5a2.8 2.8 0 0 1 2.8 2.8v5.4a2.8 2.8 0 0 1-5.6 0V6.3A2.8 2.8 0 0 1 12 3.5z M6.5 11.5a5.5 5.5 0 0 0 11 0 M12 17v3.5")
    val actions = of("M4.5 6.5l1.6 1.6 3-3 M4.5 13l1.6 1.6 3-3 M12 7h8 M12 13.5h8 M12 19.5h8 M5 19.5h2")
    val flag = of("M6 20.5v-16 M6 5h11.5l-2.5 4 2.5 4H6")
    val stop = of("M7 7h10v10H7z", filled = true)
    val pause = of("M8.5 6v12 M15.5 6v12")
    val pencil = of("M15.5 5l3.5 3.5L9 18.5H5.5V15z")
    val lock = of("M6.5 11h11v8.5h-11z M8.5 11V8a3.5 3.5 0 0 1 7 0v3")
    val more = of("M9 6l6 6-6 6")
    val check = of("M5 12.5l4.5 4.5L19 7.5")
    val file = of("M7 3.5h7l4 4v13H7z M14 3.5v4h4 M10 12.5h5 M10 16h5")
    val watch = of("M8 7h8v10H8z M9.5 7l.6-3.5h3.8l.6 3.5 M9.5 17l.6 3.5h3.8l.6-3.5")
    val phone = of("M7.5 3.5h9v17h-9z M11 18h2")
    val laptop = of("M5.5 6.5a1 1 0 0 1 1-1h11a1 1 0 0 1 1 1v8h-13z M3.5 14.5h17l.5 3h-18z")
    val ask = of("M12 3.5l1.8 4.7 4.7 1.8-4.7 1.8L12 16.5l-1.8-4.7L5.5 10l4.7-1.8z M18 16l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z")
    val send = of("M12 19V5 M6 11l6-6 6 6")
    val clock = of("M12 3.5a8.5 8.5 0 1 1 0 17 8.5 8.5 0 0 1 0-17z M12 7.5V12l3 2")
    val wave = of("M3 12h2l2-5 3 10 3-14 3 12 2-3h3")
    val alert = of("M12 5.5v8 M12 18.3v.1")
    val hand = of("M8 12.5V6.2a1.3 1.3 0 0 1 2.6 0V11 M10.6 11V4.8a1.3 1.3 0 0 1 2.6 0V11 M13.2 11V5.8a1.3 1.3 0 0 1 2.6 0V12 M15.8 9a1.3 1.3 0 0 1 2.6 0v5.5a6 6 0 0 1-6 6c-2.7 0-4-1-5.300-3.2L4.900 13.700a1.300 1.300 0 0 1 2.200-1.400L8 13.500")
}

/** Whether a screen reader takes the touches, and goes from one thing to the next. */
@Composable
fun explored(): Boolean {
    val readers = LocalContext.current.getSystemService(AccessibilityManager::class.java)
    return produceState(readers.isTouchExplorationEnabled) {
        val told = AccessibilityManager.TouchExplorationStateChangeListener { value = it }
        readers.addTouchExplorationStateChangeListener(told)
        value = readers.isTouchExplorationEnabled
        awaitDispose { readers.removeTouchExplorationStateChangeListener(told) }
    }.value
}

/** What a screen reader says instead of what is written; with no words, it does not stop there. */
fun Modifier.says(words: String = "") = clearAndSetSemantics { if (words.isNotEmpty()) contentDescription = words }

/**
 * A screen reader says it after the rest: a page starts with what it is for, not with the hour. When a page takes the place of another,
 * the reader may take what is nearest to the top, whatever the order: it is told of the hour once it has found the page.
 */
@Composable
fun Modifier.saidLast(): Modifier {
    val there by produceState(false) {
        delay(500)
        value = true
    }
    return if (there) semantics { isTraversalGroup = true; traversalIndex = 1f } else says()
}

/** What a page tells: a screen reader says it when the page comes, and as soon as it changes. */
fun Modifier.tells(words: String) = semantics { paneTitle = words }

/** Not said by a screen reader: the words beside it say the same. */
@Composable
fun Drawing(of: ImageVector, color: Color, size: Dp = 20.dp, modifier: Modifier = Modifier) = Icon(of, contentDescription = null, tint = color, modifier = modifier.size(size))

@Composable
fun Line(
    words: String, modifier: Modifier = Modifier, color: Color = Look.text, size: Int = 15, weight: FontWeight = FontWeight.Normal, lines: Int = Int.MAX_VALUE,
    align: TextAlign = TextAlign.Center,
) = Text(words, modifier, color = color, fontSize = size.sp, lineHeight = (size * 1.22).sp, fontWeight = weight, maxLines = lines, overflow = TextOverflow.Ellipsis, textAlign = align)

/** As large as the room left for it, up to [size]: with the largest text, nothing is cut. */
@Composable
fun Fitted(words: String, modifier: Modifier, size: Int, weight: FontWeight, lines: Int) = BasicText(
    words, modifier, TextStyle(Look.text, fontWeight = weight, textAlign = TextAlign.Center, fontFeatureSettings = "tnum", lineHeight = 1.2.em),
    overflow = if (lines > 1) TextOverflow.Ellipsis else TextOverflow.Clip, softWrap = lines > 1, maxLines = lines, autoSize = TextAutoSize.StepBased(11.sp, size.sp, 0.5.sp),
)

@Composable
fun Dot(color: Color = Look.live, size: Dp = 7.dp) = Spacer(Modifier.size(size).clip(CircleShape).background(color))

/** What the watch hears, around the screen: the newest beside the time, on both sides. */
@Composable
fun Ring(levels: List<Float>) = Canvas(Modifier.fillMaxSize()) {
    val outer = size.minDimension / 2 - 3.dp.toPx()
    for (i in 0 until TICKS) {
        val level = levels.getOrElse(levels.size - 1 - i) { 0.05f }
        val inner = outer - (3.5f + 9f * level).dp.toPx()
        for (side in listOf(-1, 1)) {
            val angle = Math.toRadians(FROM + i * STEP) * side
            val (x, y) = sin(angle).toFloat() to -cos(angle).toFloat()
            drawLine(Look.live, center + Offset(x * inner, y * inner), center + Offset(x * outer, y * outer), 2.2.dp.toPx(), StrokeCap.Round)
        }
    }
}

private const val TICKS = 26
private const val FROM = 27.0
private const val STEP = 3.7
