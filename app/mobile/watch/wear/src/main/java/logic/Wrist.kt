// The watch, without its screen: what is under way, whichever microphone hears it, and what each button does. The Swift twin is
// `Wrist.swift`: same rules, same tests.
package app.khairan.wrist

import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.time.OffsetDateTime
import java.time.temporal.ChronoUnit
import kotlin.concurrent.thread
import kotlin.math.log10
import kotlin.math.sqrt

/** The watch's own microphone. */
interface Ear {
    /** `open`, `denied`, or what else has it: `call`, `app`, `microphone`. [hear]: what it hears, on a thread of its own. [lost]: it was
     * taken away; it stays closed. */
    fun open(hear: (ShortArray) -> Unit, lost: (String) -> Unit): String

    /** Nothing more is heard once it returns. */
    fun close()
}

/** A recording that is not over. */
data class Run(
    /** With the watch's microphone; otherwise the phone's. */
    val own: Boolean,
    val title: String,
    val secret: Boolean,
    /** `null`: it records. `user`, `call`, `app`, `microphone`, `killed`. */
    val paused: String?,
    val aside: Boolean,
)

/** What is said once, with a vibration. */
enum class News { Interrupted, Battery, BatteryStop, SpaceStop }

/** How a touch on « Démarrer » ended. */
enum class Started { Yes, Denied, Busy, NoRoom, Away, Touch }

/** Where a question put from the wrist is. */
enum class Stands {
    /** On its way to the phone; here until the phone is beside the watch, or has room. */
    Leaves, Kept, Full,

    /** The phone writes its text. */
    Writes,

    /** The computer is out of reach. */
    Waits,
    Searches,

    /** The phone has it, and is out of reach. */
    Away,

    /** Nothing more comes: [Asked] says what came. */
    Over,
}

/** A question put from the wrist, as its page shows it. */
data class Shown(
    val id: String,
    val asked: Asked?,
    val stands: Stands,
    /** Its answer came while its user was looking. */
    val felt: Boolean = false,
)

class Wrist(
    folder: File,
    private val ear: Ear,
    private val link: Link,
    app: String,
    /** Bytes the watch may still write. */
    private val free: () -> Long,
    lately: (File) -> Boolean = Store::lately,
    private val now: () -> OffsetDateTime = { OffsetDateTime.now().truncatedTo(ChronoUnit.SECONDS) },
    private val encoder: () -> FrameMaker,
) {
    val store = Store(File(folder, "recordings"), lately)
    val asks = Asks(File(folder, "asks.json"))
    private val stateFile = File(folder, "state.json")
    private val sender = Sender(store, asks, link, app, ::answered)
    private var recorder: Recorder? = null
    private var warned = false
    private val heard = ArrayDeque<Float>()

    /** What is shown changed. */
    @Volatile
    var changed: () -> Unit = {}

    /** To be said once, with a vibration. */
    @Volatile
    var news: (News) -> Unit = {}

    /** Something may leave: [pass] is called, on a thread that may wait. */
    @Volatile
    var leaves: () -> Unit = {}

    @Volatile
    var state: State = runCatching { State.read(stateFile.readText()) }.getOrNull() ?: State()
        private set

    init {
        // What the last one kept for a note is over with the app, and leaves by itself.
        store.changed = {
            changed()
            leaves()
        }
    }

    // What is there.

    private val own get() = store.recordings.lastOrNull { !it.head.over }

    val run: Run?
        get() {
            own?.takeIf { it.head.kind == "meeting" }?.let { kept ->
                return Run(true, kept.own.title, kept.own.secret, kept.own.paused, kept.head.asides.lastOrNull()?.to == null && kept.head.asides.isNotEmpty())
            }
            val live = state.live ?: return null
            return Run(false, live.title, live.secret, if (live.paused) live.interrupted ?: "user" else null, live.aside)
        }

    /** What is being said, `note` or `question`. The phone may record a meeting meanwhile. */
    val saying: String? get() = own?.head?.kind?.takeIf { it != "meeting" }

    /** Seconds of it. */
    val said: Double get() = own?.takeIf { it.head.kind != "meeting" }?.let(::seconds) ?: 0.0

    /** Why the microphone no longer hears the question being said: `long`, or what took it. Its user may still send it. */
    val cut: String? get() = own?.takeIf { it.head.kind == "question" }?.own?.paused

    /** Seconds recorded of the meeting: pauses do not count. */
    fun seconds(at: Long = now().toEpochSecond()): Double {
        own?.takeIf { it.head.kind == "meeting" }?.let { return seconds(it) }
        val live = state.live ?: return 0.0
        return if (live.paused) live.recorded.toDouble() else maxOf(0L, at - live.since).toDouble()
    }

    private fun seconds(of: Kept) = recorder?.takeIf { it.id == of.head.id }?.seconds ?: of.head.seconds

    /** The last levels heard by the watch, 0 to 1, about eight a second. */
    val levels: List<Float> get() = synchronized(heard) { heard.toList() }

    // Recording.

    /** With the watch's own microphone. Nothing of it was open before. */
    fun start(meeting: Coming?, untitled: String): Started = begin("meeting", meeting?.key, meeting?.title ?: untitled, meeting?.place)

    fun startNote(): Started = begin("note", null, "", null)

    /** A question about what the phone records. */
    fun startQuestion(): Started = state.askable?.let { begin("question", it, "", null) } ?: Started.Busy

    @Synchronized
    private fun begin(kind: String, key: String?, title: String, place: String?): Started {
        if (own != null) return Started.Busy
        if (free() < ROOM_TO_START) return Started.NoRoom
        val id = store.begin(kind, key, title, place)
        // A question is too short to say that power runs low.
        warned = kind == "question"
        val answer = open(Recorder(store, id, { dayOf(now()) }, encoder = encoder))
        if (answer != "open") {
            recorder = null
            store.forget(id)
        }
        return when (answer) {
            "open" -> Started.Yes
            "denied" -> Started.Denied
            else -> Started.Busy
        }
    }

    private fun open(with: Recorder): String {
        with.open()
        val answer = ear.open({ hear(with, it) }, { lost(with, it) })
        if (answer != "open") {
            with.pause(if (answer == "denied") "microphone" else answer)
            return answer
        }
        recorder = with
        changed()
        return answer
    }

    private fun hear(with: Recorder, sound: ShortArray) {
        try {
            with.add(sound)
        } catch (_: IOException) {
            return over(with, "space")
        }
        synchronized(heard) {
            sound.toList().chunked(RATE / 8).forEach { part ->
                val power = sqrt(part.sumOf { it.toDouble() * it } / part.size) / Short.MAX_VALUE
                heard += ((20 * log10(maxOf(power, 1e-4)) + 60) / 48).coerceIn(0.05, 1.0).toFloat()
            }
            while (heard.size > LEVELS) heard.removeFirst()
        }
        when (store.recording(with.id)?.head?.kind) {
            "note" -> if (with.seconds >= NOTE_LASTS) over(with, "user")
            "question" -> if (with.seconds >= QUESTION_LASTS) lost(with, "long")
        }
    }

    /** From the thread that hears: it may not wait for its own end. */
    private fun over(with: Recorder, why: String) {
        thread { if (why == "space") runsOut(with.id, why, News.SpaceStop) else stopOwn(with.id, why) }
    }

    /** No power or no room is left: what was recorded is kept. Of a question, it waits for its user, who alone sends it. */
    private fun runsOut(id: String, why: String, said: News) {
        if (store.recording(id)?.head?.kind == "question") lost(of(id), why) else if (stopOwn(id, why)) news(said)
    }

    private fun lost(with: Recorder, why: String) {
        thread {
            synchronized(this) {
                if (recorder !== with || store.recording(with.id)?.own?.paused != null) return@thread
                close(with, why)
            }
            if (store.recording(with.id)?.head?.kind == "note") stopOwn(with.id, "user") else news(News.Interrupted)
        }
    }

    /** What was heard is kept, even when the disk refuses its last words. */
    private fun close(with: Recorder, why: String) {
        ear.close()
        runCatching { with.pause(why) }
        synchronized(heard) { heard.clear() }
    }

    // Each of these is of the recording the user sees: the phone may record too.

    /** `false`: the phone did not answer. */
    fun pause(run: Run) = if (run.own) pauseOwn() else does("pause")

    @Synchronized
    private fun pauseOwn(): Boolean {
        val with = recorder ?: return true
        if (store.recording(with.id)?.own?.paused == null) close(with, "user")
        return true
    }

    /** Only the user goes on: never the end of a call. */
    fun resume(run: Run): Boolean = if (run.own) goOn() else does("resume")

    @Synchronized
    private fun goOn(): Boolean {
        val kept = own?.takeIf { it.own.paused != null } ?: return true
        return open(of(kept.head.id)) == "open"
    }

    /** After the app was stopped, none is there yet. */
    private fun of(id: String) = recorder?.takeIf { it.id == id } ?: Recorder(store, id, { dayOf(now()) }, encoder = encoder)

    /** The second it was at. */
    fun mark(run: Run): Double {
        val at = seconds()
        if (run.own) {
            own?.let { of(it.head.id).mark() }
        } else {
            asks.add(Asks.make("mark", "at" to dayOf(now())))
            leaves()
        }
        return at
    }

    fun aside(run: Run, on: Boolean): Boolean {
        if (!run.own) return does("aside", "on" to on)
        own?.let { of(it.head.id).aside(on) }
        return true
    }

    /** `false`: it goes on, the phone did not answer. */
    fun stop(run: Run): Boolean {
        if (!run.own) return does("stop")
        own?.let { stopOwn(it.head.id, "user") }
        return true
    }

    fun stopNote() {
        own?.takeIf { it.head.kind == "note" }?.let { stopOwn(it.head.id, "user") }
    }

    /** Its user sends what they said. `null`: they said nothing. */
    fun sendQuestion(): String? {
        val id = own?.head?.takeIf { it.kind == "question" }?.id ?: return null
        stopOwn(id, "user")
        if (store.recording(id)?.head?.pieces != 0) return id
        store.forget(id)
        return null
    }

    /** They do not: it goes to nobody. */
    @Synchronized
    fun dropQuestion() {
        val id = own?.head?.takeIf { it.kind == "question" }?.id ?: return
        ear.close()
        recorder = null
        synchronized(heard) { heard.clear() }
        store.forget(id)
    }

    /** `false`: it was over. */
    @Synchronized
    private fun stopOwn(id: String, why: String): Boolean {
        if (store.recording(id)?.head?.over != false) return false
        ear.close()
        val with = of(id)
        // The disk may be full: what is written stays, and the next start says that it is over.
        runCatching { with.stop(why) }.onFailure { runCatching { with.stop(why) } }
        recorder = null
        synchronized(heard) { heard.clear() }
        return true
    }

    /** Said once under ten percent. Near the end it stops by itself, while there is still power to write it. */
    fun battery(percent: Int, charging: Boolean) {
        val kept = own?.takeIf { it.own.paused == null } ?: return
        when {
            charging -> {}
            percent <= BATTERY_STOP -> runsOut(kept.head.id, "battery", News.BatteryStop)
            percent <= BATTERY_LOW && !warned -> {
                warned = true
                news(News.Battery)
            }
        }
    }

    /** To be called now and then while it records. */
    fun space() {
        if (free() >= ROOM_TO_GO_ON) return
        val kept = own?.takeIf { it.own.paused == null } ?: return
        runsOut(kept.head.id, "space", News.SpaceStop)
    }

    // The phone.

    /** Asks the phone to record with its own microphone: it starts if Khairan is on its screen, otherwise the user touches it there. */
    fun startOnPhone(key: String?): Started {
        val answer = answer(Asks.make("start", "key" to key)) ?: return Started.Away
        return if (answer.optBoolean("done")) Started.Yes else Started.Touch
    }

    /** They no longer want to. */
    fun forgetStart() {
        answer(Asks.make("forget"))
    }

    // The AI of the user's computer.

    /** Something may be asked now about what the phone records. */
    val mayAsk: Boolean get() = run?.own == false && state.askable != null && (state.mic || proposes)

    /** Enough of it was said for the questions that the watch proposes. */
    val proposes: Boolean get() = run?.own == false && state.askable != null && seconds() >= PROPOSES_FROM

    fun asked(id: String): Asked? = state.asked.firstOrNull { it.id == id }

    /** The phone has it, and says nothing of it. */
    fun isMissing(id: String) = asked(id) == null && store.recording(id) == null

    /** [near]: the phone was beside the watch a moment ago. To ask for it now may take a while. */
    fun stands(id: String, near: Boolean): Stands {
        val one = asked(id) ?: return when {
            store.recording(id) == null -> Stands.Leaves
            store.waiting.full -> Stands.Full
            else -> if (near) Stands.Leaves else Stands.Kept
        }
        return when {
            one.over -> Stands.Over
            !near -> Stands.Away
            one.state == "writes" -> Stands.Writes
            // Within reach, it is about to have it.
            one.state == "waits" && state.ask?.near != true -> Stands.Waits
            else -> Stands.Searches
        }
    }

    /** What the page of a question shows, after [before]. `null`: nothing of it is to be seen any more. [looked]: the app is on the
     * screen; otherwise the answer is left to the phone, which announces it. */
    fun shown(id: String, before: Shown?, near: Boolean, looked: Boolean = true): Shown? {
        val now = asked(id)
        // Its meeting became confidential, or it was given up on the phone: nothing of it stays here.
        if (now == null && (before?.asked != null || run?.secret == true)) return null
        if (!looked) return before
        val came = now?.over == true && before?.asked?.over != true
        if (came) read(id)
        return Shown(id, now, stands(id, near), felt = came && before != null)
    }

    /** Puts one of the questions that the watch proposes: now, or not at all, as it is about what was just said. `null`: no answer, or
     * the phone does not say why. */
    fun ask(proposed: String): String? {
        val about = state.askable ?: return null
        val ask = Asks.make("ask", "what" to proposed, "key" to about)
        val done = answer(ask)?.optBoolean("done") == true
        return ask.getString("id").takeIf { done || asked(it) != null }
    }

    /** The answer to [question] was shown here: the phone does not announce it. */
    private fun read(question: String) {
        asks.add(Asks.make("read", "question" to question))
        leaves()
    }

    /** What was ticked since the page was opened stays on it, to be read and taken back, though the phone no longer gives it. */
    private class Here(
        val action: ToDo,
        var done: Boolean,
        /** Where it was: in what is left to do, and in the last report; -1: not there. */
        val toDo: Int,
        val report: Int,
    )

    private val here = mutableListOf<Here>()

    /** The page « À faire » or the last report was left. */
    fun turned() {
        synchronized(here) { here.clear() }
        changed()
    }

    /** [state] for the pages, with what was ticked there. */
    val page: State
        get() = synchronized(here) {
            here.fold(state) { state, one ->
                state.copy(actions = state.actions?.with(one.action, one.toDo), report = state.report?.run { copy(actions = actions.with(one.action, one.report)) })
            }
        }

    private fun List<ToDo>.with(one: ToDo, at: Int) =
        if (at < 0 || any { it.id == one.id }) this else toMutableList().apply { add(at.coerceAtMost(size), one) }

    val ticks: Map<Long, Boolean> get() = synchronized(here) { here.associate { it.action.id to it.done } } + asks.ticks()

    fun tick(action: ToDo, done: Boolean) {
        val page = page
        synchronized(here) {
            val known = here.firstOrNull { it.action.id == action.id }
            if (known != null) {
                known.done = done
            } else {
                here += Here(action, done, page.actions.orEmpty().indexOf(action), page.report?.actions.orEmpty().indexOf(action))
                // The first of the page is put back first: each finds its place.
                here.sortBy { maxOf(it.toDo, it.report) }
            }
        }
        asks.add(Asks.make("tick", "action" to action.id, "done" to done, "at" to dayOf(now())))
        changed()
        leaves()
    }

    private fun does(what: String, vararg with: Pair<String, Any?>): Boolean = answer(Asks.make(what, *with))?.optBoolean("done") == true

    /** Twice, with the same id: the phone does it once. */
    private fun answer(ask: JSONObject): JSONObject? {
        repeat(2) {
            try {
                sender.does(ask)?.let { return it }
            } catch (_: IOException) {
                // Once more.
            }
        }
        return null
    }

    private fun answered(said: JSONObject) {
        said.optJSONObject("state")?.let(::told)
    }

    /** What the phone says now, asked or not. */
    fun told(said: JSONObject) {
        val new = runCatching { State.of(said) }.getOrNull() ?: return
        if (new.rev <= state.rev) return
        state = new
        // Before it is shown: a title that is no longer to be seen goes at once.
        for (id in new.secret) store.own(id) { it.copy(secret = true, title = "", place = null) }
        // Nor is anything asked about it.
        if (new.live?.secret == true) dropQuestion()
        runCatching { Store.whole(stateFile, said.toString().toByteArray()) }
        changed()
    }

    /** Says and sends all that can be, now. */
    fun pass() {
        try {
            sender.hello()
        } catch (_: IOException) {
            return
        }
        sender.pass()
        changed()
    }

    companion object {
        /** Two minutes, and one. */
        const val NOTE_LASTS = 120.0
        const val QUESTION_LASTS = 60.0

        /** Enough was said for a question that the watch proposes. */
        const val PROPOSES_FROM = 300.0
        const val BATTERY_LOW = 10
        const val BATTERY_STOP = 3
        private const val LEVELS = 48

        /** An hour and a half of sound, and an hour. */
        private const val ROOM_TO_START = 22L * 1024 * 1024
        private const val ROOM_TO_GO_ON = 14L * 1024 * 1024
    }
}
