// The screens before and after a recording: 61 to 63, 74, 75, 78 to 81, 84, 94 and 95 of the mockups. Those of a question are in
// `Questions.kt`.
package app.khairan.wrist

import android.Manifest
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.GenericShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.wear.compose.foundation.lazy.TransformingLazyColumn
import androidx.wear.compose.foundation.lazy.TransformingLazyColumnScope
import androidx.wear.compose.foundation.lazy.items
import androidx.wear.compose.foundation.lazy.rememberTransformingLazyColumnState
import androidx.wear.compose.material3.AppScaffold
import androidx.wear.compose.material3.Button
import androidx.wear.compose.material3.MaterialTheme
import androidx.wear.compose.material3.ScreenScaffold
import androidx.wear.compose.material3.SwipeToDismissBox
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Where the user is. */
sealed interface Place {
    data object Home : Place
    data class Before(val meeting: Coming?) : Place
    data class Microphones(val before: Before) : Place

    /** The phone waits to be touched. */
    data class Touch(val meeting: Coming?) : Place
    data object Note : Place

    /** What to ask about the meeting that the phone records. */
    data object Ask : Place

    /** The question being said. */
    data object Question : Place

    /** What became of one. */
    data class Answer(val question: String) : Place
    data object ToDo : Place
    data object Report : Place

    /** Something was recorded: is it on the phone? */
    data class Sent(val id: String, val note: Boolean, val why: String? = null) : Place
    data class Said(val words: String) : Place
}

/** What the screens do, out of the way of drawing. */
class Hands(val app: Khairan, private val run: (suspend () -> Unit) -> Unit, private val allowed: ((Boolean) -> Unit) -> Unit) {
    val stack = mutableStateListOf<Place>(Place.Home)
    val wrist get() = app.wrist

    init {
        // The screen was made again while its user speaks.
        if (wrist.saying == "question") stack += Place.Question
    }

    private val words get() = app.seen.value.words

    /** The recording goes on, the user looks at something else. */
    var left by mutableStateOf(false)
    var busy by mutableStateOf(false)

    fun open(place: Place) {
        if (stack.last() != place) stack += place
    }

    fun back() {
        if (stack.size > 1) stack.removeAt(stack.lastIndex)
    }

    fun home(then: Place? = null) {
        while (stack.size > 1) stack.removeAt(stack.lastIndex)
        then?.let { stack += it }
    }

    /** What [page] was about is over. Its user may be on another one already. */
    fun close(page: Place) {
        if (stack.last() == page) home()
    }

    /** Off the main thread, one at a time. */
    private fun <T> off(what: () -> T, then: (T) -> Unit) {
        if (busy) return
        busy = true
        run {
            val done = withContext(Dispatchers.IO) { what() }
            busy = false
            then(done)
        }
    }

    /** With the watch's own microphone: the user touched the button of this page. */
    fun start(meeting: Coming?) = record({ wrist.start(meeting, "") }) {
        left = false
        home()
    }

    fun note() = record({ wrist.startNote() }) { home(Place.Note) }

    private fun record(how: () -> Started, then: () -> Unit) = allowed { yes ->
        if (!yes) return@allowed home(Place.Said(words["denied"]))
        off({ app.record(how) }) {
            when (it) {
                Started.Yes -> then()
                Started.Denied -> home(Place.Said(words["denied"]))
                Started.NoRoom -> home(Place.Said(words["no_room"]))
                else -> home(Place.Said(words["busy"]))
            }
        }
    }

    fun startOnPhone(meeting: Coming?) = off({ wrist.startOnPhone(meeting?.key) }) {
        when (it) {
            Started.Yes -> home()
            Started.Touch -> open(Place.Touch(meeting))
            else -> open(Place.Said(words["no_answer"]))
        }
    }

    fun forgetStart(then: () -> Unit) = off({ wrist.forgetStart() }) { then() }

    fun resume(run: Run) = if (run.own) record({ if (wrist.resume(run)) Started.Yes else Started.Busy }) { left = false } else ask { wrist.resume(run) }

    /** What the phone may not answer. */
    fun ask(what: () -> Boolean) = off(what) { if (!it) open(Place.Said(words["no_answer"])) }

    fun stop(run: Run) {
        val id = if (run.own) wrist.store.recordings.lastOrNull { !it.head.over }?.head?.id else null
        off({ wrist.stop(run) }) {
            if (!it) open(Place.Said(words["no_answer"])) else if (id != null) home(Place.Sent(id, note = false))
        }
    }

    fun finishNote() {
        val id = wrist.store.recordings.lastOrNull { !it.head.over && it.head.kind == "note" }?.head?.id ?: return home()
        off({ wrist.stopNote() }) { home(Place.Sent(id, note = true)) }
    }

    // A question.

    fun show(question: String) {
        app.opens(question)
        home(Place.Answer(question))
    }

    /** One of those that the watch proposes. */
    fun propose(what: String) = off({ wrist.ask(what) }) {
        // The page says it when it is for the user to agree first.
        if (it != null) show(it) else if (stack.last() == Place.Ask && wrist.state.ask?.agreed == true) open(Place.Said(words["no_answer"]))
    }

    fun question() {
        if (wrist.state.askable != null) record({ wrist.startQuestion() }) { home(Place.Question) }
    }

    fun sendQuestion() = off({ wrist.sendQuestion() }) { if (it != null) show(it) else home(Place.Ask) }
}

@Composable
fun Watch(app: Khairan, dim: Long?, opened: String?, seenIt: () -> Unit) {
    val scope = rememberCoroutineScope()
    var asking by remember { mutableStateOf<((Boolean) -> Unit)?>(null) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { given ->
        asking?.invoke(given[Manifest.permission.RECORD_AUDIO] == true)
        asking = null
    }
    val hands = remember {
        Hands(app, { scope.launch { it() } }) { then ->
            asking = then
            // The second one is for the recording to be seen on the watch face; it records without it.
            val all = listOf(Manifest.permission.RECORD_AUDIO) + if (Build.VERSION.SDK_INT >= 33) listOf(Manifest.permission.POST_NOTIFICATIONS) else listOf()
            permission.launch(all.toTypedArray())
        }
    }
    val seen by app.seen.collectAsState()
    val run = seen.run
    LaunchedEffect(run == null) { if (run == null) hands.left = false }
    LaunchedEffect(opened) {
        when (opened) {
            "record" -> if (run == null) hands.home(Place.Before(seen.state.next(System.currentTimeMillis() / 1000))) else hands.left = false
            "note" -> if (seen.saying != "note") hands.home(Place.Note)
            "actions" -> hands.home(Place.ToDo)
            "report" -> hands.home(Place.Report)
            else -> return@LaunchedEffect
        }
        if (opened != "record") hands.left = true
        seenIt()
    }
    // Another page than the one where it is said: the question goes to nobody. Here, as no page is drawn with the wrist down.
    val place = hands.stack.last()
    LaunchedEffect(place) {
        if (place !is Place.Answer) app.opens(null)
        if (place != Place.Question) withContext(Dispatchers.IO) { app.wrist.dropQuestion() }
    }
    // What stopped on its way leaves again while the screen is looked at; off it, `SendJob` does it.
    LaunchedEffect(seen.waiting.any, dim == null) {
        while (dim == null && app.seen.value.waiting.any) {
            delay(20_000)
            app.pass()
        }
    }
    // It ended without the user: they are told why.
    LaunchedEffect(seen.news) {
        val over = when (seen.news) {
            News.BatteryStop -> "battery"
            News.SpaceStop -> "space"
            else -> return@LaunchedEffect
        }
        app.wrist.store.recordings.lastOrNull { it.head.over }?.let { hands.home(Place.Sent(it.head.id, it.head.kind == "note", over)) }
        app.heard()
    }
    MaterialTheme(colorScheme = Look.scheme) {
        val now by produceState(System.currentTimeMillis() / 1000, dim) {
            while (true) {
                value = System.currentTimeMillis() / 1000
                // By itself once a minute with the wrist down.
                if (dim != null) return@produceState
                delay(1_000 - System.currentTimeMillis() % 1_000)
            }
        }
        // An answer is for its user.
        if (dim != null && (run != null || place is Place.Answer)) return@MaterialTheme Dim(app, seen, run, dim)
        // What is asked about it, and what did not work, are above it.
        val above = place == Place.Ask || place == Place.Question || place is Place.Answer || place is Place.Said
        val during = run != null && !hands.left && !above
        val leaves = {
            when {
                during -> hands.left = true
                place == Place.Note && seen.saying == "note" -> hands.finishNote()
                place is Place.Touch -> hands.forgetStart { hands.back() }
                else -> hands.back()
            }
        }
        // Some watches have a button for it.
        BackHandler(during || hands.stack.size > 1, leaves)
        AppScaffold(timeText = { if (!during) key(place) { Clock() } }) {
            SwipeToDismissBox(
                onDismissed = leaves,
                userSwipeEnabled = during || hands.stack.size > 1,
                backgroundKey = if (during) place else hands.stack.getOrElse(hands.stack.size - 2) { Place.Home },
                contentKey = if (during) "during" else place,
            ) { behind ->
                if (behind) return@SwipeToDismissBox Box(Modifier.fillMaxSize().background(Color.Black))
                if (during) During(hands, seen, run) else Page(hands, place, seen, now)
            }
        }
    }
}

@Composable
private fun Page(hands: Hands, place: Place, seen: Seen, now: Long) {
    when (place) {
        is Place.Home -> Home(hands, seen, now)
        is Place.Before -> Before(hands, place, seen)
        is Place.Microphones -> Microphones(hands, place.before.meeting, seen)
        is Place.Touch -> Touch(hands, place.meeting, seen)
        is Place.Note -> Note(hands, seen)
        is Place.Ask -> Proposals(hands, seen)
        is Place.Question -> Saying(hands, seen)
        is Place.Answer -> Reply(hands, place.question, seen)
        is Place.ToDo -> ToDo(hands, seen)
        is Place.Report -> Report(hands, seen)
        is Place.Sent -> Sent(hands, place, seen)
        is Place.Said -> Notice(seen, null, place.words, null, seen.words["ok"], touched = hands::back)
    }
}

/** A list that bends at its ends. Its button is always there: it never has to be looked for. */
@Composable
fun Bent(button: (@Composable () -> Unit)?, modifier: Modifier = Modifier, rows: TransformingLazyColumnScope.() -> Unit) = Box(modifier.fillMaxSize()) {
    val state = rememberTransformingLazyColumnState()
    ScreenScaffold(state, contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 30.dp, bottom = if (button == null) 34.dp else 56.dp)) {
        TransformingLazyColumn(Modifier.fillMaxSize(), state, contentPadding = it, verticalArrangement = Arrangement.spacedBy(4.dp), content = rows)
    }
    button?.let {
        Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(58.dp).background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black, Color.Black))))
        // The finger that scrolls may start on it.
        Box(Modifier.align(Alignment.BottomCenter).scrollable(state, Orientation.Vertical, reverseDirection = true)) { it() }
    }
}

/** What the page is for, along the edge of the screen. */
@Composable
fun Bottom(words: String, icon: ImageVector? = null, enabled: Boolean = true, quiet: Boolean = false, touched: () -> Unit) {
    val screen = LocalConfiguration.current
    val color by animateColorAsState((if (quiet) Look.raised else Look.button).copy(alpha = if (enabled) 1f else 0.5f))
    Row(
        Modifier.padding(bottom = 3.dp).size((screen.screenWidthDp * 0.74f).dp, 50.dp).clip(edge(screen.screenWidthDp.dp, screen.isScreenRound)).background(color)
            .clickable(enabled = enabled, role = Role.Button, onClick = touched).padding(horizontal = 14.dp).padding(bottom = 4.dp),
        Arrangement.spacedBy(5.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        // With the largest text, the words alone, made smaller rather than cut.
        icon?.takeIf { LocalDensity.current.fontScale <= 1.1f }?.let { Drawing(it, Color.White, 18.dp) }
        BasicText(
            words, style = TextStyle(Color.White, fontWeight = FontWeight.SemiBold), maxLines = 1, softWrap = false,
            autoSize = TextAutoSize.StepBased(minFontSize = 10.sp, maxFontSize = 15.sp, stepSize = 0.5.sp),
        )
    }
}

/** Round at the top, and the screen's own circle at the bottom. */
private fun edge(screen: Dp, round: Boolean) = GenericShape { size, _ ->
    val corner = CornerRadius(size.height / 2)
    val button = Path().apply { addRoundRect(RoundRect(Rect(Offset.Zero, size), corner)) }
    if (!round) return@GenericShape addPath(button)
    val radius = size.height / 50 * (screen.value / 2 - 3)
    val circle = Path().apply { addOval(Rect(Offset(size.width / 2, size.height - radius), radius)) }
    val upper = Path().apply { addRoundRect(RoundRect(Rect(Offset.Zero, Size(size.width, size.height * 2)), corner)) }
    op(upper, circle, PathOperation.Intersect)
}

private val zone get() = ZoneId.systemDefault()

// Home, 81.

@Composable
private fun Home(hands: Hands, seen: Seen, now: Long) {
    val (words, state) = seen.words to seen.state
    val next = state.next(now)
    val announced = state.announced(now)
    val record: @Composable () -> Unit = {
        Bottom(words["record"], Icons.microphone) { if (seen.run == null) hands.open(Place.Before(next)) else hands.left = false }
    }
    Bent(record) {
        seen.run?.let { run ->
            item {
                Row2(if (run.paused == null) words["recording"] else words["paused"], shownTitle(run, words), color = if (run.paused == null) Look.liveText else Look.amber) { hands.left = false }
            }
        }
        if (seen.run == null) announced?.let { meeting ->
            item {
                val title = if (meeting.secret) words["secret_meeting"] else meeting.title
                Row2(words.at(meeting, now, zone, short = true), title, meeting.place) { hands.open(Place.Before(meeting)) }
            }
        }
        if (state.rev == 0L) item { Line(words["never"], Modifier.padding(horizontal = 12.dp, vertical = 6.dp), Look.soft, 13) }
        if (state.actions != null && state.rev != 0L) {
            item { Choice(Icons.actions, if (state.open == 0) words["nothing"] else words.say("to_do_many", "n" to state.open)) { hands.open(Place.ToDo) } }
        }
        if (state.mic && seen.saying == null && seen.run == null) item { Choice(Icons.pencil, words["say_note"]) { hands.note() } }
        if (state.report != null) item { Choice(Icons.file, words["last_report"]) { hands.open(Place.Report) } }
        words.waiting(seen.waiting)?.let { item { Line(it, Modifier.padding(4.dp), Look.soft, 13) } }
    }
}

@Composable
private fun Choice(icon: ImageVector, words: String, touched: () -> Unit) =
    Button(touched, Modifier.fillMaxWidth(), colors = Look.quiet(), icon = { Drawing(icon, Look.accent) }) { Line(words, align = TextAlign.Start, lines = 2) }

/** Three lines in the middle: when, what, where. */
@Composable
fun Row2(above: String, title: String, under: String? = null, color: Color = Look.accent, touched: () -> Unit) =
    Button(touched, Modifier.fillMaxWidth(), colors = Look.quiet(), contentPadding = PaddingValues(horizontal = 14.dp, vertical = 9.dp)) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            Line(above, color = color, size = 13, weight = FontWeight.Medium)
            Line(title, weight = FontWeight.SemiBold, lines = 2)
            under?.let { Line(it, color = Look.soft, size = 13, lines = 1) }
        }
    }

fun shownTitle(run: Run, words: Words) = if (run.secret) words["secret"] else run.title.ifEmpty { words["meeting"] }

// Before, 62, 78 and 94.

/** With the watch's microphone, or the phone's: the user's last choice, when there is one to make. */
@Composable
private fun own(hands: Hands, meeting: Coming?, seen: Seen) = when {
    meeting?.secret == true || !seen.state.mic -> false
    !seen.near -> true
    else -> hands.app.own
}

@Composable
private fun Before(hands: Hands, place: Place.Before, seen: Seen) {
    val (words, meeting) = seen.words to place.meeting
    val secret = meeting?.secret == true
    val large = LocalDensity.current.fontScale > 1.1f
    val (own, chooses) = own(hands, meeting, seen) to (seen.near && seen.state.mic && !secret)
    val start: @Composable () -> Unit = {
        Bottom(words["start"], enabled = !hands.busy && (own || seen.near)) { if (own) hands.start(meeting) else hands.startOnPhone(meeting) }
    }
    Bent(start) {
        item {
            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                val title = if (secret) words["secret_meeting"] else meeting?.title ?: words["new_meeting"]
                Line(title, Modifier.padding(horizontal = 14.dp), weight = FontWeight.SemiBold, lines = 2)
                // Before the choice of the microphone: it is the sentence of this page to be seen, whatever the title; right under it
                // when the words are large.
                if (large && seen.state.warn) Line(words["warn"], size = 13)
                if (!seen.near) Line(words["away"], color = Look.amber, size = 13) else meeting?.let { Line(words.where(it, zone), color = Look.soft, size = 13, lines = 2) }
                if (!large && seen.state.warn) Line(words["warn"], size = 13)
            }
        }
        if (secret || !seen.state.mic) {
            item { Line(words[if (secret) "secret_phone" else "phone_only"], Modifier.padding(horizontal = 10.dp, vertical = 4.dp), size = 14) }
        } else {
            item {
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(Look.card).clickable(chooses, role = Role.Button) { hands.open(Place.Microphones(place)) }
                        .heightIn(min = 48.dp).padding(horizontal = 14.dp),
                    Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
                ) {
                    Drawing(Icons.microphone, Look.accent, 18.dp)
                    Column(Modifier.weight(1f).padding(vertical = 4.dp)) {
                        Line(words["mic"], color = Look.soft, size = 13, align = TextAlign.Start)
                        Line(words[if (own) "watch" else "with_mic_phone_short"], align = TextAlign.Start, lines = 1)
                    }
                    // Far from the phone there is nothing to choose: it only says which one.
                    if (chooses) Drawing(Icons.more, Look.soft, 14.dp)
                }
            }
        }
        item {
            val text = when {
                own && seen.waiting.seconds > MUCH -> words.say("much_waits", "time" to words.long(seen.waiting.seconds))
                own && !seen.near -> words["nowhere_else"]
                else -> null
            }
            text?.let { Line(it, Modifier.fillMaxWidth().padding(horizontal = 10.dp), Look.soft, 13) }
        }
    }
}

@Composable
private fun Microphones(hands: Hands, meeting: Coming?, seen: Seen) {
    val words = seen.words
    val own = own(hands, meeting, seen)
    Bent(null, Modifier.tells(words["mic"])) {
        for (watch in listOf(true, false)) {
            item {
                Button(
                    {
                        hands.app.own = watch
                        hands.back()
                    },
                    Modifier.fillMaxWidth().semantics {
                        role = Role.RadioButton
                        selected = watch == own
                    },
                    colors = Look.quiet(), border = if (watch == own) BorderStroke(1.5.dp, Look.accent) else null,
                    icon = { Drawing(if (watch) Icons.watch else Icons.phone, Look.accent) },
                    secondaryLabel = { Line(words[if (watch) "watch_more" else "phone_more"], color = Look.soft, size = 13, align = TextAlign.Start) },
                ) { Line(words[if (watch) "watch" else "with_mic_phone_short"], weight = FontWeight.SemiBold, align = TextAlign.Start) }
            }
        }
    }
}

// The phone waits to be touched, 63.

@Composable
private fun Touch(hands: Hands, meeting: Coming?, seen: Seen) {
    val words = seen.words
    val own = seen.state.mic && meeting?.secret != true
    val cancel = { hands.forgetStart { hands.home() } }
    val bottom: @Composable () -> Unit = {
        if (own) Bottom(words["with_watch"], Icons.microphone) { hands.forgetStart { hands.start(meeting) } } else Bottom(words["cancel"], quiet = true, touched = cancel)
    }
    Bent(bottom) {
        item { Line(words["touch"], Modifier.padding(horizontal = 14.dp), weight = FontWeight.SemiBold) }
        item { Line(words["touch_more"], Modifier.padding(horizontal = 8.dp), Look.soft, 13) }
        if (own) item { Button(cancel, Modifier.fillMaxWidth(), colors = Look.quiet()) { Line(words["cancel"], Modifier.fillMaxWidth(), weight = FontWeight.SemiBold) } }
    }
}

// A note, 80.

@Composable
private fun Note(hands: Hands, seen: Seen) {
    val words = seen.words
    // Two minutes went by: it ended by itself.
    var id by remember { mutableStateOf<String?>(null) }
    val on = seen.saying == "note"
    LaunchedEffect(on) {
        if (on) id = hands.wrist.store.recordings.lastOrNull { !it.head.over }?.head?.id else id?.let { hands.home(Place.Sent(it, note = true)) }
    }
    Heard(hands, seen, words["note"], on) {
        if (on) Bottom(words["finish"], Icons.check, !hands.busy) { hands.finishNote() } else Bottom(words["start"], Icons.microphone, !hands.busy) { hands.note() }
    }
}

/** How long the user has been speaking, and that they are heard; or [cut]: why they no longer are. */
@Composable
fun Heard(hands: Hands, seen: Seen, title: String, on: Boolean, cut: String? = null, button: @Composable () -> Unit) = Box(Modifier.fillMaxSize()) {
    val words = seen.words
    val (seconds, levels) = heard(hands.app) { said }
    Column(Modifier.fillMaxSize().padding(top = 32.dp, bottom = 62.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        Line(title, color = Look.accent, weight = FontWeight.SemiBold)
        // As large as what is above and below leaves, with the largest text too.
        val time = if (on) seconds else 0.0
        Fitted(words.clock(time), Modifier.weight(1f, fill = false).says(words.spoken(time)), 38, FontWeight.Light, 1)
        if (cut == null) Wave(if (on) levels else listOf(), Look.accent) else Line(cut, Modifier.padding(horizontal = 20.dp), Look.amber, 13, FontWeight.Medium, 2)
    }
    Box(Modifier.align(Alignment.BottomCenter)) { button() }
}

// What was recorded goes to the phone, 79 and 95.

@Composable
private fun Sent(hands: Hands, place: Place.Sent, seen: Seen) {
    val words = seen.words
    val kept = hands.wrist.store.recording(place.id)
    val gone = kept == null
    LaunchedEffect(gone) {
        if (gone) {
            hands.app.vibrate(Khairan.LIGHT)
            // Why it stopped by itself is left to read.
            if (place.why != null) return@LaunchedEffect
            delay(2_500)
            if (hands.stack.last() == place) hands.home()
        }
    }
    val why = place.why?.let { words["${it}_stop"] }
    val time = kept?.let { words.long(it.head.seconds) }.orEmpty()
    when {
        gone -> Notice(seen, Icons.check, words[if (place.note) "note_sent" else "sent"], why, words["ok"]) { hands.home() }
        seen.near && !seen.waiting.full -> Notice(seen, null, words["sending"], why ?: words["sending_more"], words["ok"], going = true) { hands.home() }
        place.note -> Notice(seen, Icons.watch, words["note_kept"], words[if (seen.near) "phone_full" else "note_kept_more"], words["ok"]) { hands.home() }
        else -> Notice(seen, Icons.watch, why ?: if (time.startsWith("1 min")) words["kept_one"] else words.say("kept", "time" to time), words[if (seen.near) "phone_full" else "kept_more"], words["ok"]) { hands.home() }
    }
}

@Composable
fun Notice(
    seen: Seen, icon: ImageVector?, title: String, more: String?, button: String, going: Boolean = false, touched: () -> Unit,
) = Bent({ Bottom(button, quiet = true, touched = touched) }) {
    if (going) item { Journey() }
    icon?.let { item { Seal(it) } }
    item { Line(title, Modifier.padding(horizontal = 10.dp), size = if (more == null && icon == null) 14 else 15, weight = if (more == null && icon == null) FontWeight.Normal else FontWeight.SemiBold) }
    more?.let { item { Line(it, Modifier.padding(horizontal = 8.dp), Look.soft, 13) } }
}

@Composable
fun Seal(icon: ImageVector, size: Dp = 34.dp) =
    Box(Modifier.size(size).clip(CircleShape).background(Look.seal), Alignment.Center) { Drawing(icon, Look.accent, size / 2) }

/** From the watch to the phone. */
@Composable
fun Journey() = Row(Modifier, Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
    Drawing(Icons.watch, Look.accent, 24.dp)
    Box(Modifier.size(38.dp, 4.dp).clip(CircleShape).background(Look.raised)) { Spacer(Modifier.size(24.dp, 4.dp).clip(CircleShape).background(Look.accent)) }
    Drawing(Icons.phone, Look.accent, 24.dp)
}

// Actions, 84, and the last report, 75.

@Composable
private fun ToDo(hands: Hands, seen: Seen) {
    val (words, actions) = seen.words to seen.state.actions
    DisposableEffect(Unit) { onDispose { hands.wrist.turned() } }
    Bent(null) {
        item { Line(words["to_do"], color = Look.accent, weight = FontWeight.SemiBold) }
        when {
            actions == null -> item { Line(words["off"], Modifier.padding(horizontal = 10.dp), Look.soft, 13) }
            actions.isEmpty() -> item { Line(words["nothing"], Modifier.padding(top = 20.dp), Look.soft) }
            else -> items(actions, { it.id }) { Action(hands, it, seen) }
        }
    }
}

@Composable
private fun Action(hands: Hands, action: ToDo, seen: Seen) {
    val words = seen.words
    val done = seen.ticks[action.id] == true
    val due = words.due(action.due, LocalDate.now())
    Button(
        {
            hands.wrist.tick(action, !done)
            hands.app.vibrate(Khairan.LIGHT)
        },
        Modifier.fillMaxWidth().semantics {
            role = Role.Checkbox
            toggleableState = ToggleableState(done)
            onClick(words[if (done) "take_back" else "tick"], null)
        },
        colors = Look.quiet(),
        icon = {
            Box(Modifier.size(22.dp).clip(CircleShape).background(if (done) Look.button else Color.Transparent).border(1.8.dp, if (done) Look.button else Look.soft, CircleShape), Alignment.Center) {
                if (done) Drawing(Icons.check, Color.White, 14.dp)
            }
        },
        secondaryLabel = due?.let { { Line(it.text, color = if (it.late) Look.liveText else Look.soft, size = 13, align = TextAlign.Start) } },
    ) { Line(action.text, color = if (done) Look.soft else Look.text, size = 14, weight = FontWeight.Medium, lines = 3, align = TextAlign.Start) }
}

@Composable
private fun Report(hands: Hands, seen: Seen) {
    val (words, report) = seen.words to seen.state.report
    DisposableEffect(Unit) { onDispose { hands.wrist.turned() } }
    Bent(null) {
        if (report == null) return@Bent item { Line(words[if (seen.state.meetings == null) "off" else "nothing_yet"], Modifier.padding(horizontal = 10.dp, vertical = 20.dp), Look.soft, 14) }
        item {
            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                Line(report.title, Modifier.padding(horizontal = 14.dp), weight = FontWeight.SemiBold, lines = 3)
                Line(listOfNotNull(words.long(report.minutes * 60.0), report.project?.let { words.say("project", "name" to it) }).joinToString(", "), color = Look.soft, size = 13)
            }
        }
        if (report.brief.isNotEmpty()) {
            item {
                Column(Modifier.fillMaxWidth().padding(horizontal = 6.dp)) {
                    Line(words["brief"], color = Look.accent, size = 13, weight = FontWeight.SemiBold)
                    Line(report.brief, size = 14, align = TextAlign.Start)
                }
            }
        }
        items(report.actions, { it.id }) { Action(hands, it, seen) }
        item { Spacer(Modifier.height(6.dp)) }
    }
}

/** More than this waits here: it is said before another one starts. */
private const val MUCH = 3 * 3_600.0
