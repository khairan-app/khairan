// A meeting being recorded, with the watch's microphone or the phone's: 64 to 70, 82, 83 and 93 of the mockups.
package app.khairan.wrist

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.wear.compose.foundation.lazy.TransformingLazyColumn
import androidx.wear.compose.foundation.lazy.rememberTransformingLazyColumnState
import androidx.wear.compose.foundation.pager.VerticalPager
import androidx.wear.compose.foundation.pager.rememberPagerState
import androidx.wear.compose.material3.ScreenScaffold
import androidx.wear.compose.material3.VerticalPagerScaffold
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.delay

@Composable
fun Clock() = Box(Modifier.fillMaxSize().saidLast(), Alignment.TopCenter) {
    val now by produceState(hour()) {
        while (true) {
            value = hour()
            delay(1_000 - System.currentTimeMillis() % 1_000)
        }
    }
    // What is scrolled goes under it.
    Spacer(Modifier.fillMaxWidth().height(34.dp).background(Brush.verticalGradient(0f to Color.Black, 0.72f to Color.Black, 1f to Color.Transparent)))
    Line(now, Modifier.padding(top = 8.dp), size = 13, weight = FontWeight.Medium)
}

private fun hour(at: Instant = Instant.now()): String = DateTimeFormatter.ofPattern("HH:mm").format(at.atZone(ZoneId.systemDefault()))

/** The seconds and the levels, eight times a second while it is looked at. */
@Composable
fun heard(app: Khairan, count: Wrist.() -> Double = { seconds() }): Pair<Double, List<Float>> = produceState(app.wrist.count() to app.wrist.levels) {
    while (true) {
        value = app.wrist.count() to app.wrist.levels
        delay(125)
    }
}.value

@Composable
fun During(hands: Hands, seen: Seen, run: Run) {
    val words = seen.words
    var marked by remember { mutableStateOf<Double?>(null) }
    LaunchedEffect(marked) {
        if (marked != null) {
            delay(1_500)
            marked = null
        }
    }
    val mark = {
        marked = hands.wrist.mark(run)
        hands.app.vibrate(Khairan.LIGHT)
    }
    marked?.let {
        return Column(Modifier.fillMaxSize(), Arrangement.Center, Alignment.CenterHorizontally) {
            Seal(Icons.flag, 64.dp)
            Spacer(Modifier.size(8.dp))
            Line(words["marked"], size = 17, weight = FontWeight.SemiBold)
            Line(words.say("marked_at", "time" to words.clock(it)), Modifier.says(words.say("marked_at", "time" to words.spoken(it))), Look.soft, 14)
        }
    }
    if (seen.news == News.Battery) return Battery(hands, words)
    if (run.paused != null) return Paused(hands, seen, run)
    // A screen reader goes from one line to the next, and turns no page by itself: the controls come under the rest.
    if (explored()) {
        val state = rememberTransformingLazyColumnState()
        val page = Modifier.fillMaxWidth().height(LocalConfiguration.current.screenHeightDp.dp)
        return ScreenScaffold(state, contentPadding = PaddingValues()) {
            TransformingLazyColumn(Modifier.fillMaxSize(), state, it) {
                item { Box(page) { Recording(hands, seen, run, mark) } }
                item { Box(page) { Controls(hands, seen, run) } }
            }
        }
    }
    val pages = rememberPagerState { 2 }
    VerticalPagerScaffold(pages) {
        VerticalPager(pages) { page -> if (page == 0) Recording(hands, seen, run, mark) else Controls(hands, seen, run) }
    }
}

@Composable
private fun Top(color: Color, words: String, modifier: Modifier = Modifier) = Row(modifier.padding(top = 9.dp), Arrangement.spacedBy(5.dp), Alignment.CenterVertically) {
    Dot(color)
    Line(words, size = 13, weight = FontWeight.Medium)
}

@Composable
private fun Recording(hands: Hands, seen: Seen, run: Run, mark: () -> Unit) {
    val words = seen.words
    val (seconds, levels) = heard(hands.app)
    val away = !run.own && !seen.near
    Box(Modifier.fillMaxSize()) {
        if (run.own) Ring(levels)
        Column(Modifier.align(Alignment.TopCenter)) { Top(Look.live, hour(), Modifier.saidLast()) }
        // The ring of what is heard takes some of the sides; away, there is none.
        val sides = if (away) 16.dp else 30.dp
        val large = LocalDensity.current.fontScale > 1.1f
        Column(Modifier.fillMaxSize().padding(start = sides, end = sides, top = 30.dp, bottom = 60.dp), Arrangement.Center, Alignment.CenterHorizontally) {
            if (away) {
                // What matters least gives way on a small watch or with large words.
                Fitted(words["away"], Modifier, 15, FontWeight.SemiBold, 2)
                if (!large && LocalConfiguration.current.screenHeightDp >= 220) Line(words["goes_on"], color = Look.soft, size = 13)
                Line(words.long(seconds), color = Look.dim, size = 26, weight = FontWeight.Light)
                if (!large) Line(words["marks_later"], color = Look.soft, size = 13)
            } else {
                Row(Modifier, Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                    if (run.secret) Drawing(Icons.lock, Look.text, 15.dp)
                    Line(shownTitle(run, words), weight = FontWeight.Medium, lines = if (large && run.aside) 1 else 2)
                }
                // As large as what is above and below leaves, with the largest text too: the page of the controls says the microphone.
                Fitted(words.clock(seconds), Modifier.weight(1f, fill = false).says(words.spoken(seconds)), if (seconds < 3_600) 42 else 34, FontWeight.Light, 1)
                if (run.aside) Line(words["aside_on"], color = Look.amber, size = 13, weight = FontWeight.Medium) else if (!run.own && !large) Line(words["with_mic_phone"], color = Look.soft, size = 13)
            }
        }
        Box(Modifier.align(Alignment.BottomCenter)) { Bottom(words["mark"], Icons.flag, touched = mark) }
    }
}

@Composable
private fun Controls(hands: Hands, seen: Seen, run: Run) {
    val words = seen.words
    val (seconds, _) = heard(hands.app)
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(Look.live, words.clock(seconds), Modifier.says(words.spoken(seconds)))
        Column(Modifier.weight(1f), Arrangement.spacedBy(5.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Row(Modifier, Arrangement.spacedBy(8.dp)) {
                Control(Icons.pause, words["pause"], Look.amber, Look.pause, !hands.busy) { hands.ask { hands.wrist.pause(run) } }
                Control(Icons.stop, words["stop"], Look.stopText, Look.stop, !hands.busy) { hands.stop(run) }
            }
            Row(Modifier, Arrangement.spacedBy(8.dp)) {
                Control(Icons.hand, words["aside"], if (run.aside) Color.Black else Look.text, if (run.aside) Look.amber else Look.raised, !hands.busy) {
                    hands.ask { hands.wrist.aside(run, !run.aside) }
                }
                if (hands.wrist.mayAsk) Control(Icons.ask, words["ask"], Look.accent, Look.seal, !hands.busy) { hands.open(Place.Ask) }
            }
            // The screen is narrow there: only which one, when the text is large.
            val short = LocalDensity.current.fontScale > 1.1f
            Line(words[if (run.own) if (short) "watch" else "with_mic_watch" else if (short) "with_mic_phone_short" else "with_mic_phone"], color = Look.soft, size = 13, lines = 1)
        }
        Spacer(Modifier.size(8.dp))
    }
}

/** Its word is under it, and part of what is touched. */
@Composable
private fun Control(icon: ImageVector, words: String, color: Color, on: Color, enabled: Boolean, touched: () -> Unit) = Column(
    Modifier.width(72.dp).clickable(remember { MutableInteractionSource() }, null, enabled, words, Role.Button, touched), horizontalAlignment = Alignment.CenterHorizontally,
) {
    Box(Modifier.size(64.dp, 40.dp).clip(CircleShape).background(on), Alignment.Center) { Drawing(icon, color) }
    Fitted(words, Modifier, 13, FontWeight.Normal, 1)
}

/** By the user, or because something took the microphone, 68: only the user goes on. */
@Composable
private fun Paused(hands: Hands, seen: Seen, run: Run) {
    val words = seen.words
    val cut = run.paused.takeIf { it != "user" }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.align(Alignment.TopCenter)) { Top(Look.amber, hour(), Modifier.saidLast()) }
        Column(Modifier.fillMaxSize().padding(start = 22.dp, end = 22.dp, top = 28.dp, bottom = 58.dp), Arrangement.Center, Alignment.CenterHorizontally) {
            Fitted(if (cut == null) shownTitle(run, words) else words.cut(cut), Modifier.weight(1f, fill = false), 15, FontWeight.SemiBold, 2)
            Line(words[if (cut == null) "paused" else "is_kept"], color = if (cut == null) Look.amber else Look.soft, size = 13)
            Row(Modifier.padding(top = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Line(words.clock(hands.wrist.seconds()), Modifier.says(words.spoken(hands.wrist.seconds())), Look.amber, 28, FontWeight.Light)
                Box(
                    Modifier.size(48.dp).clip(CircleShape).background(Look.stop).clickable(enabled = !hands.busy, onClickLabel = words["stop"], role = Role.Button) { hands.stop(run) }
                        .says(words["stop"]),
                    Alignment.Center,
                ) { Drawing(Icons.stop, Look.stopText) }
            }
        }
        Box(Modifier.align(Alignment.BottomCenter)) { Bottom(words["resume"], Icons.microphone, !hands.busy) { hands.resume(run) } }
    }
}

@Composable
private fun Battery(hands: Hands, words: Words) = Box(Modifier.fillMaxSize()) {
    Column(Modifier.fillMaxSize().padding(start = 24.dp, end = 24.dp, bottom = 40.dp), Arrangement.Center, Alignment.CenterHorizontally) { Line(words["battery"], color = Look.amber) }
    Box(Modifier.align(Alignment.BottomCenter)) { Bottom(words["ok"], quiet = true) { hands.app.heard() } }
}

/** The wrist is down, 67: the minutes, in grey. */
@Composable
fun Dim(app: Khairan, seen: Seen, run: Run?, at: Long) = Column(Modifier.fillMaxSize().background(Color.Black), Arrangement.Center, Alignment.CenterHorizontally) {
    Line(hour(Instant.ofEpochMilli(at)), color = Look.dim, size = 14)
    if (run == null) return@Column
    Spacer(Modifier.size(14.dp))
    Dot(if (run.paused == null) Color(0xFFB04A4F) else Color(0xFF8F6C34), 9.dp)
    Line(seen.words.long(app.wrist.seconds()), color = Look.dim, size = 32, weight = FontWeight.Light)
    if (run.paused != null) Line(seen.words["paused"], color = Look.dim, size = 14)
}

/** The sound of a note, on a line: the newest on the right. */
@Composable
fun Wave(levels: List<Float>, color: Color) = Canvas(Modifier.padding(top = 4.dp).size(126.dp, 34.dp)) {
    val count = 28
    for (i in 0 until count) {
        val level = levels.getOrElse(levels.size - count + i) { 0.05f }
        val (x, half) = size.width * (i + 0.5f) / count to size.height / 2 * level
        drawLine(color, Offset(x, center.y - half), Offset(x, center.y + half), 2.4.dp.toPx(), StrokeCap.Round)
    }
}
