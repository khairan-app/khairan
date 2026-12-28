// A question to the AI of the user's computer, about what the phone records: 76, 77 and 85 of the mockups.
package app.khairan.wrist

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.wear.compose.foundation.lazy.TransformingLazyColumnScope
import androidx.wear.compose.foundation.lazy.items
import androidx.wear.compose.material3.Button
import androidx.wear.compose.material3.Icon
import androidx.wear.compose.material3.Text
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

@Composable
private fun large() = LocalDensity.current.fontScale > 1.1f

/** What to ask, 76. */
@Composable
fun Proposals(hands: Hands, seen: Seen) {
    val (words, state) = seen.words to seen.state
    LaunchedEffect(state.askable) { if (hands.wrist.state.askable == null) hands.close(Place.Ask) }
    val by = state.ask ?: return
    // Large words need the room of the drawing.
    if (!by.agreed) return Notice(seen, Icons.phone.takeIf { !large() }, words["agree"], words["agree_more"], words["ok"]) { hands.back() }
    // The proposed ones come after five minutes.
    val proposes by produceState(hands.wrist.proposes) {
        while (true) {
            value = hands.wrist.proposes
            delay(5_000)
        }
    }
    // Those already put about it, from this wrist.
    val already = state.asked.filter { it.key == state.askable }
    val dictate: @Composable () -> Unit = { Bottom(words["dictate"], Icons.microphone, !hands.busy) { hands.question() } }
    Bent(dictate.takeIf { state.mic }) {
        item { Line(words["ask"], color = Look.accent, weight = FontWeight.SemiBold) }
        if (!seen.near) {
            item { Line(words["away"], Modifier.padding(horizontal = 2.dp), Look.amber, 13) }
        } else if (!by.near) {
            item { Line(words.say("computer_away", "name" to by.by), Modifier.padding(horizontal = 10.dp), Look.amber, 13) }
            item { Line(words["leaves_later"], Modifier.padding(horizontal = 10.dp), Look.soft, 13) }
        }
        if (proposes) {
            for (what in listOf("five", "open")) {
                item { Button({ hands.propose(what) }, Modifier.fillMaxWidth(), enabled = !hands.busy, colors = Look.quiet()) { Line(words["ask_$what"], Modifier.fillMaxWidth(), lines = 3) } }
            }
        } else if (already.isEmpty()) {
            item { Line(words["ask_about"], Modifier.padding(horizontal = 12.dp).padding(top = 12.dp), size = 16, weight = FontWeight.SemiBold) }
        }
        items(already, { it.id }) {
            val done = it.state == "done"
            Row2(words[if (done) "answer_ready" else if (it.over) "unanswered" else "searching"], it.text ?: words["question"], color = if (done) Look.accent else Look.soft) { hands.show(it.id) }
        }
    }
}

/** It is being said. Only « Envoyer » sends it: another page gives it up. */
@Composable
fun Saying(hands: Hands, seen: Seen) {
    // What it was about became confidential.
    LaunchedEffect(seen.saying, hands.busy) { if (hands.wrist.saying != "question" && !hands.busy) hands.close(Place.Question) }
    Heard(hands, seen, seen.words["question"], seen.saying == "question", seen.cut?.let(seen.words::cut)) {
        Bottom(seen.words["send"], Icons.send, !hands.busy) { hands.sendQuestion() }
    }
}

/** What became of a question, 77 and 85. */
@Composable
fun Reply(hands: Hands, id: String, seen: Seen) {
    LaunchedEffect(seen.question) { if (hands.app.seen.value.question?.id != id) hands.close(Place.Answer(id)) }
    val shown = seen.question?.takeIf { it.id == id } ?: return
    val (words, asked) = seen.words to shown.asked
    LaunchedEffect(shown.stands == Stands.Leaves) {
        // The phone has it, and says nothing of it: once asked again, there is nothing to show.
        while (shown.stands == Stands.Leaves) {
            delay(10_000)
            withContext(Dispatchers.IO) { hands.app.passNow() }
            if (hands.app.seen.value.near && hands.wrist.isMissing(id)) return@LaunchedEffect hands.close(Place.Answer(id))
        }
    }
    val button: @Composable () -> Unit = {
        when {
            shown.stands != Stands.Over || !hands.wrist.mayAsk -> Bottom(words["ok"], quiet = true) { hands.home() }
            // Nothing was heard: said again.
            asked?.state == "nothing" && seen.state.mic -> Bottom(words["dictate"], Icons.microphone, !hands.busy) { hands.question() }
            else -> Bottom(words["another"], quiet = true) { hands.home(Place.Ask) }
        }
    }
    val large = large()
    val answered = asked?.state == "done"
    val told = told(seen, shown, large)
    Bent(button, Modifier.tells(told)) {
        // Its user knows it: what became of it is what large words leave the room to.
        asked?.text?.let { item { Line(it, Modifier.padding(horizontal = 14.dp), Look.soft, 14, lines = if (large && answered) 1 else 2) } }
        if (answered) answer(words, asked, told) else under(seen, shown, large, told)
    }
}

/** What became of it, in one sentence: of an answer, the first line. */
private fun told(seen: Seen, shown: Shown, large: Boolean): String {
    val (words, asked) = seen.words to shown.asked
    return when (shown.stands) {
        Stands.Leaves -> words["sending"]
        Stands.Kept, Stands.Full -> words["question_kept"]
        Stands.Away -> words["away"]
        Stands.Writes -> words["question_writes"]
        Stands.Waits -> words.say("computer_away", "name" to (seen.state.ask?.by ?: words["computer"]))
        Stands.Searches -> words[if (large) "searching" else "searches"]
        Stands.Over -> when (asked?.state) {
            "done" -> asked.answer.orEmpty().substringBefore("\n")
            "nothing" -> words["nothing_heard"]
            else -> words["unanswered"]
        }
    }
}

/** Its first line in large: the answer itself. */
private fun TransformingLazyColumnScope.answer(words: Words, asked: Asked, told: String) {
    item { Line(told, Modifier.padding(horizontal = 6.dp), size = if (told.length > 70) 16 else 20, weight = FontWeight.SemiBold) }
    asked.answer.orEmpty().substringAfter("\n", "").ifEmpty { null }?.let { item { Line(it, Modifier.padding(horizontal = 4.dp)) } }
    asked.at?.let { at ->
        fun said(time: String) = asked.who?.let { words.say("said_by", "time" to time, "name" to it) } ?: words.say("said_at", "time" to time)
        item { Timed(said(words.clock(at.toDouble())), said(words.spoken(at.toDouble()))) }
    }
    if (asked.more) item { Line(words["answer_more"], Modifier.padding(horizontal = 10.dp), Look.soft, 13) }
}

/** When it was said, after a small clock that stays beside its words on several lines. */
@Composable
private fun Timed(words: String, spoken: String) = Text(
    buildAnnotatedString {
        appendInlineContent("clock", " ")
        append(" $words")
    },
    Modifier.says(spoken), color = Look.accent, fontSize = 13.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium, textAlign = TextAlign.Center,
    inlineContent = mapOf("clock" to InlineTextContent(Placeholder(13.sp, 13.sp, PlaceholderVerticalAlign.TextCenter)) { Icon(Icons.clock, null, Modifier.fillMaxSize(), Look.accent) }),
)

private fun TransformingLazyColumnScope.under(seen: Seen, shown: Shown, large: Boolean, told: String) {
    val (words, asked) = seen.words to shown.asked
    fun says(icon: ImageVector, more: String? = null) {
        // It leaves the room for the words.
        val under = asked?.text != null
        if (!large || !under && more == null) item { Seal(icon, if (under) 28.dp else 34.dp) }
        item { Line(told, Modifier.padding(horizontal = 10.dp), weight = FontWeight.SemiBold) }
        more?.let { item { Line(it, Modifier.padding(horizontal = 10.dp), Look.soft, 13) } }
    }
    when (shown.stands) {
        Stands.Leaves -> {
            item { Journey() }
            item { Line(told, Modifier.padding(horizontal = 10.dp), weight = FontWeight.SemiBold) }
        }
        Stands.Kept -> says(Icons.watch, words["note_kept_more"])
        Stands.Full -> says(Icons.watch, words["phone_full"])
        Stands.Away -> says(Icons.phone, words["answer_later"])
        Stands.Writes -> says(Icons.wave)
        Stands.Waits -> says(Icons.laptop, words["leaves_later"])
        Stands.Searches -> says(Icons.ask)
        Stands.Over -> if (asked?.state == "nothing") says(Icons.wave) else says(Icons.alert, asked?.answer)
    }
}
