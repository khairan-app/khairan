// What each button of the watch does, the phone near or far. The Swift twin is `WatchTests.swift`.
package app.khairan.wrist

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.io.IOException
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneId
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.TimeUnit

/** A microphone that hears what it is given. */
private class Given : Ear {
    var answer = "open"
    var opened = 0
    var hear: ((ShortArray) -> Unit)? = null
    lateinit var lost: (String) -> Unit

    override fun open(hear: (ShortArray) -> Unit, lost: (String) -> Unit): String {
        if (answer == "open") {
            opened++
            this.hear = hear
            this.lost = lost
        }
        return answer
    }

    override fun close() {
        hear = null
    }

    fun seconds(count: Int) = repeat(count) { hear?.invoke(ShortArray(RATE) { 3_000 }) }
}

/** A phone that writes down what it is asked. */
private class Desk : Link {
    override var near = true
    val asked = mutableListOf<JSONObject>()
    var state: JSONObject? = null
    var deaf = 0

    /** It does what it is asked. */
    var done = true

    /** Why no computer has what is asked of an AI. */
    var refuses: String? = null

    /** Its app is older: this is new to it. */
    var unknown: (JSONObject) -> Boolean = { false }

    override fun ask(text: String): String {
        val ask = JSONObject(text)
        if (deaf > 0) {
            deaf--
            throw IOException("no answer")
        }
        asked += ask
        if (unknown(ask)) return JSONObject().put("v", 1).put("app", "2.0.0").put("unknown", true).toString()
        if (ask.optString("do") == "ask") refuses?.let { state = answered(7, one(ask.getString("id"), "none", it)) }
        val reply = JSONObject().put("v", 1).put("app", "9.0.0").put("state", state ?: JSONObject.NULL)
        if (ask.getString("ask") == "do") reply.put("done", done)
        if (ask.getString("ask") == "head") {
            reply.put("told", JSONObject().put("id", ask.getJSONObject("head").getString("id")).put("have", JSONArray()).put("all", false).put("secret", false).put("full", true))
        }
        return reply.toString()
    }

    override fun send(file: File, text: String) = Unit

    fun did() = asked.filter { it.getString("ask") == "do" }.map { it.getString("do") }
}

private const val HUBLOT = "meeting:hublot"

private fun state(rev: Long, live: JSONObject? = null) = JSONObject().put("rev", rev).put("lang", "fr").put("mic", true).put("warn", true).put("live", live ?: JSONObject.NULL)
    .put("meetings", JSONArray()).put("until", 0).put("calendar", "granted").put("actions", JSONArray()).put("open", 0).put("report", JSONObject.NULL).put("secret", JSONArray())

/** It began five minutes before the time of these tests. */
private fun live(paused: Boolean = false) = JSONObject().put("key", HUBLOT).put("title", "Point Hublot").put("secret", false).put("paused", paused)
    .put("interrupted", JSONObject.NULL).put("recorded", 60).put("since", OffsetDateTime.parse("2026-12-25T14:00:00+01:00").toEpochSecond()).put("aside", false)

/** The phone records, and a computer answers what is asked about it. */
private fun answered(rev: Long, vararg asked: JSONObject, near: Boolean = true) =
    state(rev, live()).put("ask", JSONObject().put("by", "MacBook de Camille").put("near", near).put("agreed", true)).put("asked", JSONArray(asked))

private fun confidential(rev: Long) = state(rev, live().put("key", JSONObject.NULL).put("title", "").put("secret", true))

private fun one(id: String, state: String, answer: String? = null) = JSONObject().put("id", id).put("key", HUBLOT).put("text", "Qui apporte le plan ?")
    .put("state", state).put("answer", answer ?: JSONObject.NULL).put("more", false).put("at", JSONObject.NULL).put("who", JSONObject.NULL)

class WatchTest {
    @get:Rule
    val folder = TemporaryFolder()
    private val ear = Given()
    private val desk = Desk()
    private var room = 1L shl 30

    /** No system encoder on a computer: a frame is the count of its samples. */
    private class Silent : FrameMaker {
        override val skip = 0
        private var waiting = 0

        override fun add(samples: ShortArray): List<ByteArray> {
            waiting += samples.size
            return List(waiting / FRAME) { adts(8) + ByteArray(8) }.also { waiting %= FRAME }
        }

        /** Like the system's own, one comes even when nothing was heard. */
        override fun finish() = listOf(adts(8) + ByteArray(8))
    }

    private fun wrist() = Wrist(folder.root, ear, desk, "2.0.0", { room }, { true }, { OffsetDateTime.parse("2026-12-25T14:05:00+01:00") }) { Silent() }

    /** What stops by itself does so on a thread of its own. */
    private fun until(what: () -> Boolean) {
        val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(20)
        while (!what()) {
            assertTrue("never", System.nanoTime() < end)
            Thread.sleep(5)
        }
    }

    private val atelier = Coming("meeting:cygne", 0, 0, "Point Cygne", null, null)

    @Test
    fun theMicrophoneOpensOnDemarrerAndNotBefore() {
        val wrist = wrist()
        wrist.pass()
        assertEquals(0, ear.opened)
        assertEquals(Started.Yes, wrist.start(atelier, "Réunion"))
        assertEquals(1, ear.opened)
        assertEquals("a round minute has its seconds", "2026-12-25T14:05:00+01:00", wrist.store.recordings.single().head.stretches.single().day)
        ear.seconds(3)
        assertEquals(listOf(true, "Point Cygne", null, 3.0), wrist.run.let { listOf(it?.own, it?.title, it?.paused, wrist.seconds()) })
        assertTrue(wrist.levels.isNotEmpty())
        val run = checkNotNull(wrist.run)
        assertEquals("one at a time", Started.Busy, wrist.start(null, "Réunion"))
        wrist.stop(run)
        assertNull(wrist.run)
        assertEquals(3.0, wrist.store.waiting.seconds, 0.0)
        // Touched twice, and the phone records too: its own goes on.
        wrist.told(state(2, live()))
        wrist.stop(run)
        assertEquals(listOf<String>(), desk.did())
    }

    @Test
    fun aMicrophoneThatDoesNotOpenLeavesNoRecording() {
        val wrist = wrist()
        for ((answer, started) in listOf("denied" to Started.Denied, "call" to Started.Busy)) {
            ear.answer = answer
            assertEquals(started, wrist.start(null, "Réunion"))
        }
        room = 1_000
        ear.answer = "open"
        assertEquals(Started.NoRoom, wrist.start(null, "Réunion"))
        assertEquals(0, ear.opened)
        assertTrue(wrist.store.recordings.isEmpty() && wrist.run == null)
    }

    @Test
    fun aCallPausesAndOnlyTheUserGoesOn() {
        val wrist = wrist()
        val news = mutableListOf<News>()
        wrist.news = { news += it }
        wrist.start(null, "Réunion")
        ear.seconds(2)
        ear.lost("call")
        until { news.isNotEmpty() }
        assertEquals(listOf(News.Interrupted), news)
        assertEquals("call", wrist.run?.paused)
        assertEquals(1, ear.opened)
        // Still in the call: it stays in pause.
        ear.answer = "call"
        assertFalse(wrist.resume(checkNotNull(wrist.run)))
        assertEquals("call", wrist.run?.paused)
        assertEquals("nothing was heard", 1 to 1, wrist.store.recordings.first().head.run { stretches.size to pieces })
        ear.answer = "open"
        assertTrue(wrist.resume(checkNotNull(wrist.run)))
        ear.seconds(1)
        assertEquals(null to 3.0, wrist.run?.paused to wrist.seconds())
    }

    @Test
    fun aRecordingFoundAfterTheAppWasStoppedWaitsForTheUser() {
        wrist().start(atelier, "Réunion")
        ear.seconds(70)
        ear.close()
        val wrist = wrist()
        val run = checkNotNull(wrist.run)
        assertEquals("killed", run.paused)
        assertEquals(1, ear.opened)
        wrist.mark(run)
        assertTrue(wrist.resume(run))
        ear.seconds(1)
        wrist.stop(run)
        val head = wrist.store.recordings.single().head
        assertEquals(listOf(true, 2, 1), listOf(head.over, head.stretches.size, head.marks.size))
    }

    @Test
    fun anEmptyBatteryAndAFullWatchStopItAndSayWhy() {
        val wrist = wrist()
        val news = mutableListOf<News>()
        wrist.news = { news += it }
        wrist.battery(5, false)
        wrist.start(null, "Réunion")
        ear.seconds(1)
        for (left in listOf(11, 10, 9, 4)) wrist.battery(left, false)
        assertEquals("said once", listOf(News.Battery), news)
        wrist.battery(3, true)
        assertEquals(1, news.size)
        wrist.battery(3, false)
        wrist.start(null, "Réunion")
        ear.seconds(1)
        wrist.space()
        room = 1_000
        wrist.space()
        assertEquals(listOf(News.Battery, News.BatteryStop, News.SpaceStop), news)
        assertEquals(listOf("battery", "space"), wrist.store.recordings.map { it.head.why }.sortedBy { it })
    }

    @Test
    fun aNoteEndsAfterTwoMinutes() {
        val wrist = wrist()
        assertEquals(Started.Yes, wrist.startNote())
        assertTrue(wrist.saying == "note" && wrist.run == null)
        ear.seconds(119)
        assertEquals("note" to 119.0, wrist.saying to wrist.said)
        ear.seconds(1)
        until { wrist.saying == null }
        assertEquals(1, wrist.store.waiting.notes)
        // Or when the user says so.
        wrist.startNote()
        ear.seconds(3)
        wrist.stopNote()
        assertEquals(2, wrist.store.waiting.notes)
    }

    @Test
    fun aQuestionLeavesOnlyWhenItsUserSendsIt() {
        val wrist = wrist()
        fun heads() = desk.asked.mapNotNull { it.optJSONObject("head") }
        assertEquals("nothing is recorded", Started.Busy to 0, wrist.startQuestion() to ear.opened)
        desk.state = answered(5)
        wrist.pass()
        assertEquals(Started.Yes to "question", wrist.startQuestion() to wrist.saying)
        ear.seconds(4)
        assertEquals("the meeting is still the phone's", listOf(false, 300.0, 4.0), listOf(wrist.run?.own, wrist.seconds(), wrist.said))
        wrist.pass()
        assertTrue("the phone hears nothing of it yet", heads().isEmpty())
        wrist.dropQuestion()
        assertTrue(wrist.saying == null && ear.hear == null && wrist.store.recordings.isEmpty())
        // Sent, about the meeting that was on: what comes after it changes nothing.
        wrist.startQuestion()
        ear.seconds(3)
        desk.state = state(6)
        wrist.pass()
        val id = checkNotNull(wrist.sendQuestion())
        assertEquals(Waiting(questions = 1), wrist.store.waiting)
        wrist.pass()
        assertEquals(listOf(id, "question", HUBLOT, true), listOf("id", "kind", "key", "over").map(heads().last()::get))
        // Sent before a word was said.
        desk.state = answered(7)
        wrist.pass()
        wrist.startQuestion()
        assertNull(wrist.sendQuestion())
        assertEquals(1 to null, wrist.store.waiting.questions to wrist.saying)
        // The meeting became confidential while it was being said.
        wrist.startQuestion()
        ear.seconds(2)
        wrist.told(confidential(8))
        assertTrue(wrist.saying == null && ear.hear == null && wrist.store.waiting.questions == 1)
    }

    @Test
    fun aQuestionIsHeardForAMinuteAndWaitsForItsUser() {
        val wrist = wrist()
        val news = CopyOnWriteArrayList<News>()
        wrist.news = { news += it }
        wrist.told(answered(5))
        wrist.startQuestion()
        ear.seconds(59)
        assertNull(wrist.cut)
        ear.seconds(1)
        until { wrist.cut == "long" && news.isNotEmpty() }
        assertEquals(listOf(null, listOf(News.Interrupted), "question", 60.0), listOf(ear.hear, news, wrist.saying, wrist.said))
        assertTrue(wrist.sendQuestion() != null && wrist.store.waiting.questions == 1)
        // Cut by a call: what was heard may still be sent, or not.
        wrist.startQuestion()
        ear.seconds(2)
        ear.lost("call")
        until { wrist.cut == "call" }
        assertEquals(Started.Busy, wrist.startNote())
        wrist.dropQuestion()
        assertEquals(1 to null, wrist.store.waiting.questions to wrist.saying)
        // Nor does an empty battery send it, or a full watch.
        val ends = listOf("battery" to { wrist.battery(3, false) }, "space" to { room = 1_000; wrist.space() })
        for ((why, end) in ends) {
            assertEquals(Started.Yes, wrist.startQuestion())
            ear.seconds(2)
            wrist.battery(9, false)
            end()
            until { wrist.cut == why }
            assertEquals(1 to 2.0, wrist.store.waiting.questions to wrist.said)
            wrist.dropQuestion()
        }
        assertEquals("nor is a battery that runs low said for so short a time", setOf(News.Interrupted), news.toSet())
    }

    @Test
    fun aQuestionThatWasBeingSaidWhenTheAppStoppedGoesToNobody() {
        wrist().run {
            told(answered(5))
            startQuestion()
        }
        ear.seconds(5)
        ear.close()
        val wrist = wrist()
        assertTrue(wrist.store.recordings.isEmpty() && wrist.saying == null)
        assertEquals("nor its sound", 0, wrist.store.folder.list()?.size)
    }

    @Test
    fun aProposedQuestionIsPutNowOrNotAtAll() {
        val wrist = wrist()
        assertNull("nothing is recorded", wrist.ask("five"))
        wrist.told(answered(5))
        desk.near = false
        assertNull(wrist.ask("five"))
        desk.near = true
        wrist.pass()
        assertEquals("it is not put later, about other words", listOf<String>(), desk.did())
        // One name, however many times the phone has to be asked.
        desk.deaf = 1
        val id = wrist.ask("open")
        val said = desk.asked.single { it.getString("ask") == "do" }
        assertEquals(listOf(id, "open", HUBLOT), listOf("id", "what", "key").map(said::get))
        // Refused: the phone says why, or nothing.
        desk.done = false
        assertNull(wrist.ask("open"))
        desk.refuses = "Trop de questions attendent déjà une réponse."
        assertEquals(desk.refuses, wrist.asked(checkNotNull(wrist.ask("five")))?.answer)
    }

    @Test
    fun thePageOfAQuestionSaysWhereItIs() {
        val wrist = wrist()
        wrist.told(answered(5))
        wrist.startQuestion()
        ear.seconds(3)
        val id = checkNotNull(wrist.sendQuestion())
        assertEquals(listOf(Stands.Leaves, Stands.Kept), listOf(true, false).map { wrist.stands(id, it) })
        wrist.pass()
        assertEquals("the phone of this test has no room", Stands.Full, wrist.stands(id, near = true))
        var rev = 5L
        fun page(state: String, computer: Boolean): Stands {
            wrist.told(answered(++rev, one(id, state, "Thomas."), near = computer))
            return wrist.stands(id, near = true)
        }
        assertEquals(Stands.Writes, page("writes", true))
        assertEquals("about to leave", Stands.Searches, page("waits", true))
        assertEquals(Stands.Waits, page("waits", false))
        assertEquals("a word of a later phone", listOf(Stands.Searches, Stands.Searches), listOf(page("runs", false), page("dances", true)))
        assertEquals(Stands.Away, wrist.stands(id, near = false))
        for (over in listOf("done", "none", "nothing")) {
            page(over, true)
            assertEquals("what came stays, the phone near or far", listOf(Stands.Over, Stands.Over), listOf(true, false).map { wrist.stands(id, it) })
        }
        // The recording is over: the phone no longer says which computer.
        wrist.told(state(90).put("asked", JSONArray(listOf(one(id, "waits")))))
        assertEquals(Stands.Waits, wrist.stands(id, near = true))
        // It is here, or the phone says where it is; or neither: its page has nothing to wait for.
        assertFalse(wrist.isMissing(id))
        wrist.told(state(91))
        assertEquals(false to Stands.Full, wrist.isMissing(id) to wrist.stands(id, near = true))
        wrist.store.told(Told(id, listOf(0), all = true, secret = false, full = false))
        assertEquals(true to Stands.Leaves, wrist.isMissing(id) to wrist.stands(id, near = true))
    }

    @Test
    fun anAnswerIsFeltOnceAndGoesWithItsMeeting() {
        val wrist = wrist()
        fun page(id: String, before: Shown?, looked: Boolean = true) = wrist.shown(id, before, near = true, looked)
        wrist.told(answered(5, one("a", "runs")))
        var shown = page("a", null)
        assertEquals(Stands.Searches to false, shown?.stands to shown?.felt)
        // It comes while its user looks: felt once, and the phone need not announce it.
        wrist.told(answered(6, one("a", "done", "Thomas.")))
        shown = page("a", shown)
        assertEquals(listOf("Thomas.", Stands.Over, true), listOf(shown?.asked?.answer, shown?.stands, shown?.felt))
        shown = page("a", shown)
        assertEquals(false, shown?.felt)
        wrist.pass()
        assertEquals(listOf("read"), desk.did())
        assertEquals("a", desk.asked.last { it.has("do") }.getString("question"))
        assertEquals("opened again later", false, page("a", null)?.felt)
        // The app is not on the screen: it is left to the phone, which announces it.
        wrist.told(answered(7, one("b", "runs")))
        val left = page("b", null)
        wrist.pass()
        wrist.told(answered(8, one("b", "done", "Karim.")))
        assertEquals(left, page("b", left, looked = false))
        wrist.pass()
        assertEquals("b was not read", setOf("a"), desk.asked.filter { it.has("do") }.map { it.getString("question") }.toSet())
        // The meeting became confidential: nothing of it is left on the wrist, looked at or not, nor of one that the phone did not hear of.
        wrist.told(confidential(9))
        for (looked in listOf(true, false)) for (id in listOf("b", "c")) assertNull(page(id, left.takeIf { id == "b" }, looked))
    }

    @Test
    fun whatMayBeAskedIsWhatThePhoneSays() {
        val wrist = wrist()
        fun may() = wrist.mayAsk to wrist.proposes
        assertEquals(false to false, may())
        wrist.told(answered(5))
        assertEquals("five minutes are there", true to true, may())
        val young = live().run { put("since", getLong("since") + 1) }
        wrist.told(answered(6).put("live", young))
        assertEquals(true to false, may())
        // Without the watch's microphone there is nothing to ask yet.
        wrist.told(answered(7).put("live", young).put("mic", false))
        assertEquals(false to false, may())
        // Confidential, an older phone, a computer that does not answer.
        val none = listOf(confidential(8), answered(9).put("live", live().put("key", JSONObject.NULL)), answered(10).put("ask", JSONObject.NULL))
        for (state in none) {
            wrist.told(state)
            assertEquals(false to Started.Busy, wrist.mayAsk to wrist.startQuestion())
        }
        // The watch records by itself: the phone's AI knows nothing of it.
        wrist.told(answered(11))
        wrist.start(null, "Réunion")
        assertEquals(false to false, may())
    }

    @Test
    fun thePhonesRecordingIsAskedAndMarksWaitForIt() {
        val wrist = wrist()
        desk.state = state(5, live())
        wrist.pass()
        val run = checkNotNull(wrist.run)
        assertEquals(listOf(false, "Point Hublot", 300.0), listOf(run.own, run.title, wrist.seconds()))
        desk.deaf = 1
        assertTrue("asked twice, with one id", wrist.pause(run))
        desk.state = state(6, live(paused = true))
        assertTrue(wrist.aside(run, true))
        assertEquals("user" to 60.0, wrist.run?.paused to wrist.seconds())
        desk.near = false
        assertFalse(wrist.stop(run))
        wrist.mark(run)
        assertEquals(1, wrist.asks.marks)
        wrist.pass()
        assertEquals(listOf("pause", "aside"), desk.did())
        // Kept if the app stops, said when the phone is back.
        desk.near = true
        wrist().pass()
        assertEquals(listOf("pause", "aside", "mark"), desk.did())
        assertEquals("2026-12-25T14:05:00+01:00", desk.asked.last { it.getString("ask") == "do" }.getString("at"))
        assertEquals(0, wrist().asks.marks)
    }

    @Test
    fun whatIsTickedStaysOnItsPageUntilItIsLeft() {
        val wrist = wrist()
        val all = (1L..3L).map { ToDo(it, "$it", null) }
        fun shown(rev: Long, actions: List<ToDo>, report: List<ToDo>): JSONObject {
            fun List<ToDo>.json() = JSONArray(map { JSONObject().put("id", it.id).put("text", it.text) })
            val last = JSONObject().put("title", "Point Cygne").put("minutes", 9).put("brief", "").put("actions", report.json())
            return state(rev).put("actions", actions.json()).put("open", actions.size).put("report", last)
        }
        wrist.told(shown(2, all, listOf(all[2])))
        // The phone answers with what is left.
        desk.state = shown(3, listOf(all[1]), listOf())
        wrist.tick(all[2], true)
        wrist.tick(all[0], true)
        wrist.pass()
        assertEquals(mapOf<Long, Boolean>() to listOf(all[1]), wrist.asks.ticks() to wrist.state.actions)
        assertEquals(all to listOf(all[2]), wrist.page.actions to wrist.page.report?.actions)
        assertEquals(mapOf(1L to true, 3L to true), wrist.ticks)
        wrist.tick(all[0], false)
        assertEquals(mapOf(1L to false, 3L to true), wrist.ticks)
        wrist.turned()
        assertEquals("said when the phone is back", listOf(all[1]) to mapOf(1L to false), wrist.page.actions to wrist.ticks)
    }

    @Test
    fun onlyTheLastWordOnAnActionIsSaid() {
        val wrist = wrist()
        desk.near = false
        val action = ToDo(4, "Prévenir le support", null)
        wrist.tick(action, true)
        wrist.tick(ToDo(5, "Relire la page", null), true)
        wrist.tick(action, false)
        assertEquals(mapOf(5L to true, 4L to false), wrist.asks.ticks())
        desk.near = true
        wrist.pass()
        assertEquals(listOf(5L to true, 4L to false), desk.asked.filter { it.getString("ask") == "do" }.map { it.getLong("action") to it.getBoolean("done") })
    }

    @Test
    fun whatAnOlderPhoneDoesNotKnowKeepsNothingElseBack() {
        val wrist = wrist()
        desk.near = false
        wrist.startNote()
        ear.seconds(1)
        wrist.stopNote()
        wrist.start(null, "Réunion")
        ear.seconds(1)
        wrist.stop(checkNotNull(wrist.run))
        wrist.asks.add(Asks.make("sing"))
        wrist.tick(ToDo(4, "Prévenir le support", null), true)
        desk.near = true
        desk.unknown = { it.optString("do") == "sing" || it.optJSONObject("head")?.getString("kind") == "note" }
        wrist.pass()
        assertEquals(listOf("sing", "tick"), desk.did())
        assertNull("not said for ever", wrist.asks.first)
        assertEquals("the sound stays until its app is updated", listOf("meeting", "note"), wrist.store.recordings.map { it.head.kind }.sorted())
        assertEquals(1, desk.asked.count { it.optJSONObject("head")?.getString("kind") == "meeting" })
    }

    /** What the two apps say to each other, in this version, then in each released one: theirs is never written again
     * (`docs/contracts.md` §12, Between versions). */
    private fun examples(): List<JSONObject> {
        val fixtures = File("../../../../fixtures")
        val released = File(fixtures, "data-folders").listFiles().orEmpty().map { File(it, "wrist.json") }.filter { it.exists() }
        return (listOf(File(fixtures, "wrist/said.json")) + released).map { JSONObject(it.readText()) }
    }

    /** What it is made of, with a word for each kind of value; what is not there and nothing are the same. */
    private fun made(of: Any?): Any? = when (of) {
        null, JSONObject.NULL -> null
        is JSONObject -> of.keySet().associateWith { made(of.get(it)) }.filterValues { it != null }.toSortedMap()
        is JSONArray -> if (of.isEmpty) null else listOf(made(of.get(0)))
        is Number -> "number"
        is Boolean -> "yes or no"
        else -> "text"
    }

    @Test
    fun whatIsSaidIsWhatEachVersionOfThePhoneReads() {
        val wrist = wrist()
        desk.state = state(5, live())
        wrist.pass()
        val run = checkNotNull(wrist.run)
        wrist.mark(run)
        wrist.pause(run)
        wrist.resume(run)
        wrist.aside(run, true)
        wrist.stop(run)
        wrist.tick(ToDo(4, "Prévenir le support", null), true)
        wrist.startOnPhone("meeting:cygne")
        wrist.startOnPhone(null)
        wrist.forgetStart()
        desk.state = answered(6)
        wrist.pass()
        val asked = listOf("five", "open").map { checkNotNull(wrist.ask(it)) }
        wrist.told(answered(7, one(asked[0], "done", "Thomas.")))
        wrist.shown(asked[0], null, near = true)
        wrist.pass()
        val watch = examples().first().getJSONObject("watch")
        val expected = watch.keySet().filter { watch.getJSONObject(it).getString("ask") != "head" }.map { watch.getJSONObject(it) }
        for (one in expected) {
            val said = desk.asked.filter { it.getString("ask") == one.getString("ask") && it.optString("do") == one.optString("do") }
            assertTrue("$one", said.any { made(it) == made(one) })
        }
        assertEquals("nothing else is", expected.map { it.optString("do") }.toSet(), desk.asked.map { it.optString("do") }.toSet())
        for (name in listOf("head", "note", "question")) {
            val head = watch.getJSONObject(name).getJSONObject("head")
            assertTrue(name, Head.read(head).json().similar(head))
        }
    }

    @Test
    fun whatEachVersionOfThePhoneAnswersIsRead() {
        for (said in examples()) {
            val phone = said.getJSONObject("phone")
            fun state(name: String) = State.of(phone.getJSONObject(name).getJSONObject("state"))
            val meeting = Coming("event:cygne", 1_798_207_200, 1_798_210_800, "Point Cygne", "Salle Pléiade", "Teams")
            val report = Report("Atelier Brindille", 42, "Brindille", "Deux écrans de moins.", listOf(ToDo(5, "Relire la page", "vendredi")))
            val hublot = "meeting:2026-12-25-1400-hublot"
            val live = Live(hublot, "Point Hublot", secret = false, paused = true, interrupted = "call", recorded = 60, since = 1_798_203_840, aside = true)
            val id = "0c7d1f2e-5a3b-4c6d-8e9f-a0b1c2d3e4f5"
            val asked = Asked(
                "10000000-0000-4000-8000-00000000000b", hublot, "Qu’est-ce qui reste à trancher ?", "done",
                "Le nombre de sites.\nThomas demande à Karim d’ici lundi.", more = true, at = 1_400, who = "Thomas",
            )
            val whole = State(
                1_798_203_900_000, "fr", mic = true, warn = true, live, listOf(meeting), 1_798_808_700, listOf(ToDo(4, "Prévenir le support", "2026-12-26")), 3, report, listOf(id),
                Answerer("MacBook de Camille", near = true, agreed = true), listOf(asked),
            )
            assertEquals(whole, state("state"))
            assertEquals(State(1_798_203_900_001, "en", mic = false, warn = false, null, null, 1_798_808_700, null, 0, null, listOf()), state("nothing"))
            assertEquals(Told(id, listOf(0, 2), all = false, secret = false, full = false), Told.read(phone.getJSONObject("told").getJSONObject("told")))
            assertTrue(phone.getJSONObject("done").getBoolean("done") && phone.getJSONObject("unknown").getBoolean("unknown"))
        }
    }

    @Test
    fun whatEachVersionOfTheWatchKeptIsStillThere() {
        for (said in examples()) {
            val head = said.getJSONObject("watch").getJSONObject("note").getJSONObject("head")
            val at = folder.newFolder()
            File(at, head.getString("id")).run {
                mkdirs()
                File(this, "head.json").writeText(head.toString())
                File(this, "own.json").writeText(said.getJSONObject("kept").toString())
            }
            val kept = Store(at).recordings.single()
            assertTrue(kept.head.json().similar(head))
            assertEquals(Own("Point Cygne", "Salle Pléiade", secret = false, paused = "call"), kept.own)
        }
    }

    @Test
    fun aNoteStoppedAtOnceIsSaidWithoutAnySoundAndForgottenOnceThePhoneTookIt() {
        val said = examples().first()
        val wrist = wrist()
        desk.near = false
        wrist.startNote()
        wrist.stopNote()
        val head = wrist.store.recordings.single().head
        assertEquals(made(said.getJSONObject("watch").getJSONObject("nothing heard").getJSONObject("head")), made(head.json()))
        wrist.store.told(Told.read(said.getJSONObject("phone").getJSONObject("taken").getJSONObject("told")).copy(id = head.id))
        assertTrue(wrist.store.recordings.isEmpty())
    }

    @Test
    fun aStateThatComesLateSaysNothingAndASecretTitleGoesAtOnce() {
        val wrist = wrist()
        wrist.start(atelier, "Réunion")
        val id = wrist.store.recordings.single().head.id
        wrist.told(state(9).put("secret", JSONArray(listOf(id))))
        assertEquals(true to "", wrist.run?.secret to wrist.run?.title)
        wrist.told(state(8).put("lang", "en"))
        assertEquals("fr", wrist.state.lang)
        assertEquals("read again", 9L, wrist().state.rev)
        // From a later app: what is not understood is left alone.
        wrist.told(JSONObject().put("rev", 12))
        assertEquals(9L, wrist.state.rev)
    }

    @Test
    fun aWatchFaceTellsTheNextMeetingByTheMinuteAndNothingOfAConfidentialOne() {
        val noon = 1_800_000_000L
        val hidden = Coming("secret:1", noon + 600, noon + 1_200, "", null, null)
        val atelier = Coming("event:a", noon + 7_200, noon + 9_000, "Atelier", "Salle", null)
        val state = State(rev = 1, meetings = listOf(hidden, atelier))
        val moments = Faces.moments(state, noon + 30)
        assertTrue(moments.none { it.meeting == hidden })
        // One hour before, then every minute, then until its end, then nothing.
        assertEquals(Moment(noon + 30, noon + 3_600, atelier), moments[0])
        assertEquals((1..60).map { noon + 3_600 + it * 60 }, moments.subList(1, 61).map { it.to })
        assertEquals(listOf(Moment(noon + 7_200, noon + 9_000, atelier), Moment(noon + 9_000, Long.MAX_VALUE, null)), moments.drop(61))
        assertTrue(moments.zipWithNext().all { (one, next) -> one.to == next.from })
        val words = Words(File("../../watch/words/words.json").readText(), "fr")
        assertEquals(listOf("10:00", "Dans 60 min", "10:00"), listOf(0, 1, 61).map { words.at(atelier, moments[it].from, ZoneId.of("UTC"), short = true) })
        assertEquals(listOf(Moment(noon, Long.MAX_VALUE, null)), Faces.moments(State(rev = 1, meetings = listOf(hidden)), noon))
        assertEquals(listOf(Moment(noon, Long.MAX_VALUE, null)), Faces.moments(State(rev = 1, meetings = null), noon))
        val wrist = wrist()
        wrist.told(state(2, live()))
        assertEquals("Point Hublot", Faces.run(wrist.run)?.title)
        wrist.told(state(3, live().put("secret", true).put("title", "")))
        assertNull(Faces.run(wrist.run))
    }

    @Test
    fun aMeetingDaysAwayIsOnTheFaceADayBeforeIt() {
        val noon = 1_800_000_000L
        val soon = Coming("event:a", noon + 7_200, noon + 9_000, "Atelier", null, null)
        val later = Coming("event:b", noon + 3 * 86_400, noon + 3 * 86_400 + 1_800, "Point", null, null)
        // Friday evening, a meeting on Monday: nothing until the day before it, then the meeting as any other.
        val alone = Faces.moments(State(rev = 1, meetings = listOf(later)), noon)
        val dayBefore = later.start - 86_399
        assertEquals(listOf(Moment(noon, dayBefore, null), Moment(dayBefore, later.start - 3_600, later)), alone.take(2))
        assertEquals(listOf(Moment(later.start, later.end, later), Moment(later.end, Long.MAX_VALUE, null)), alone.takeLast(2))
        assertTrue(alone.zipWithNext().all { (one, next) -> one.to == next.from })
        // After a meeting of today too.
        val both = Faces.moments(State(rev = 1, meetings = listOf(soon, later)), noon)
        val gap = both.indexOfFirst { it.meeting == null }
        assertEquals(Moment(soon.end, dayBefore, null), both[gap])
        assertEquals(later, both[gap + 1].meeting)
    }

    @Test
    fun theFaceAsksToBeDrawnAgainAtItsLastMoment() {
        val noon = 1_800_000_000L
        val atelier = Coming("event:a", noon + 7_200, noon + 9_000, "Atelier", null, null)
        val moments = Faces.moments(State(rev = 1, meetings = listOf(atelier)), noon)
        assertEquals(9_000L, Faces.again(moments, noon))
        // Nothing is known: only the app or the phone can bring something new.
        assertNull(Faces.again(Faces.moments(State(rev = 1), noon), noon))
        // More meetings than a face takes at once: the last moment kept is after the hourly asking of the complication.
        val many = (1..20).map { Coming("event:$it", noon + it * 1_800L, noon + it * 1_800L + 900, "Point $it", null, null) }
        val cut = Faces.moments(State(rev = 1, meetings = many), noon)
        assertEquals(100, cut.size)
        assertTrue(cut.last().from - noon > 3_600)
    }

    @Test
    fun theWordsAreThereInBothLanguagesAndSayTheTime() {
        val json = File("../../watch/words/words.json").readText()
        val all = JSONObject(json)
        fun keys(lang: String) = all.getJSONObject(lang).getJSONObject("words").keySet().toSortedSet()
        assertEquals(keys("fr"), keys("en"))
        val words = Words(json, "fr")
        assertTrue(keys("fr").none { "{" in Words(json, "en")[it].replace(Regex("\\{(n|h|m|day|name|time|title|when)}"), "") })
        assertEquals("Touchez votre téléphone", words["touch"])
        assertEquals(listOf("Un appel a pris le micro", "Le micro s’est arrêté", "Le micro s’est arrêté"), listOf("call", "", "rain").map(words::cut))
        assertEquals(listOf("Une minute au plus", "Batterie presque vide", "Plus de place sur la montre"), listOf("long", "battery", "space").map(words::cut))
        assertEquals(listOf("1 question à envoyer", "2 questions à envoyer", "1 note à envoyer"), listOf(Waiting(questions = 1), Waiting(questions = 2), Waiting(notes = 1, questions = 1)).map(words::waiting))
        assertEquals(listOf("0:07", "24:18", "1:02:03"), listOf(7.9, 1458.0, 3723.0).map(words::clock))
        assertEquals(listOf("1 min", "42 min", "1 h 05"), listOf(3.0, 2520.0, 3900.0).map(words::long))
        assertEquals(listOf("7 s", "8 min", "24 min 18 s", "1 h 02"), listOf(7.9, 480.0, 1458.0, 3723.0).map(words::spoken))
        val today = LocalDate.parse("2026-11-26")
        fun due(day: String?) = words.due(day, today)?.let { it.text to it.late }
        assertEquals(
            listOf(null, "quand il pourra" to false, "En retard, lundi" to true, "En retard, hier" to true, "Aujourd’hui" to false, "Demain" to false, "Samedi" to false, "8 déc." to false, "En retard, 2 nov." to true),
            listOf(null, "quand il pourra", "2026-11-23", "2026-11-25", "2026-11-26", "2026-11-27", "2026-11-28", "2026-12-08", "2026-11-02").map(::due),
        )
        // French writes « 1er », for the first only.
        val firsts = listOf("2027-01-01", "2027-01-02", "2027-01-11", "2027-01-21", "2026-11-01")
        assertEquals(listOf("1er janv.", "2 janv.", "11 janv.", "21 janv.", "En retard, 1er nov."), firsts.map { words.due(it, today)?.text })
        assertEquals(listOf("Jan 1", "Jan 2", "Jan 11", "Jan 21", "Overdue, Nov 1"), firsts.map { Words(json, "en").due(it, today)?.text })
        val zone = ZoneId.of("Europe/Paris")
        val start = OffsetDateTime.parse("2026-11-26T14:30:00+01:00").toEpochSecond()
        val meeting = Coming("event:a", start, start + 3_600, "Atelier Brindille", "Salle Pléiade", null)
        assertEquals(listOf("dans 60 min", "dans 6 min", "dans 1 min", "14:30", "14:30"), listOf(3_600, 341, 1, 0, 3_660).map { words.at(meeting, start - it, zone) })
        assertEquals("14:30, Salle Pléiade", words.where(meeting, zone))
        assertEquals("en" to "fr", Words.choose("", "de-DE") to Words.choose("", "fr-CA"))
    }
}
