// What a watch records and sends, whatever happens on its way. A made-up sound, never a microphone. The Swift twin is
// `WristTests.swift`.
package app.khairan.wrist

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import kotlin.math.PI
import kotlin.math.sin

private const val DAY = "2026-12-25T14:05:00+01:00"

/** Frames that say which samples they hold, whole: what is lost or heard twice shows. Like the system's own, they come a little
 * late, and give silence before the sound. */
private class Plain : FrameMaker {
    override val skip = 2112
    private var waiting = ShortArray(2112)

    override fun add(samples: ShortArray): List<ByteArray> {
        waiting += samples
        return take(1_000)
    }

    override fun finish(): List<ByteArray> {
        waiting += ShortArray((FRAME - waiting.size % FRAME) % FRAME)
        return take(0)
    }

    private fun take(leaving: Int): List<ByteArray> {
        val frames = mutableListOf<ByteArray>()
        while (waiting.size >= FRAME + leaving) {
            val sound = ByteArray(FRAME * 2) { (waiting[it / 2].toInt() shr (8 * (it % 2))).toByte() }
            frames += adts(sound.size) + sound
            waiting = waiting.copyOfRange(FRAME, waiting.size)
        }
        return frames
    }
}

/** A sound that never repeats: each frame is its own. */
private fun sound(count: Int) = ShortArray(count) {
    val t = it.toDouble() / RATE
    (12_000 * sin(2 * PI * (200 * t + 15 * t * t))).toInt().toShort()
}

private fun List<ByteArray>.whole() = fold(ByteArray(0)) { all, one -> all + one }

/** The frames of one go, without any piece. */
private fun inOneGo(samples: ShortArray) = Plain().let { it.add(samples) + it.finish() }.whole()

private enum class Way { WELL, LOST, DAMAGED, DROPS }

/** The phone, on the other side of a link that does as it is told. */
private class Phone : Link {
    override var near = true
    var secret = false
    var full = false

    /** How the next pieces travel; well, once it is empty. */
    val ways = ArrayDeque<Way>()

    /** The answers that never come back. */
    var deaf = 0
    val heads = HashMap<String, Head>()
    val pieces = HashMap<String, java.util.TreeMap<Int, ByteArray>>()
    val sent = mutableListOf<Int>()
    var asked = 0

    override fun ask(text: String): String {
        asked++
        val head = Head.read(JSONObject(text).getJSONObject("head"))
        if ((heads[head.id]?.rev ?: 0) < head.rev) heads[head.id] = head
        if (deaf > 0) {
            deaf--
            throw IOException("no answer")
        }
        val known = heads.getValue(head.id)
        val have = pieces[head.id]?.keys?.toList().orEmpty()
        val all = known.over && (0 until known.pieces).all { it in have || it in known.lost }
        val told = JSONObject().put("v", 1).put("id", head.id).put("have", JSONArray(have)).put("all", all).put("secret", secret).put("full", full)
        return JSONObject().put("v", 1).put("app", "2.0.0").put("told", told).toString()
    }

    override fun send(file: File, text: String) {
        val about = JSONObject(text)
        val n = about.getInt("n")
        sent += n
        val bytes = file.readBytes()
        when (ways.removeFirstOrNull() ?: Way.WELL) {
            Way.WELL -> {}
            Way.LOST -> return
            Way.DAMAGED -> bytes[bytes.size / 2] = (bytes[bytes.size / 2] + 1).toByte()
            Way.DROPS -> {
                near = false
                throw IOException("away")
            }
        }
        val sum = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
        if (sum == about.getString("sum") && bytes.size == about.getInt("bytes")) pieces.getOrPut(about.getString("id")) { java.util.TreeMap() }[n] = bytes
    }

    fun whole(id: String) = pieces[id]?.values?.toList().orEmpty().whole()
}

class WristTest {
    @get:Rule
    val folder = TemporaryFolder()

    private fun store(lately: Boolean = true) = Store(folder.root) { lately }

    private fun recorder(store: Store) = go(store, store.begin("meeting", "meeting:cygne", "Point Cygne", "Salle Pléiade"))

    private fun go(store: Store, id: String, day: String = DAY) = Recorder(store, id, { day }, 10) { Plain() }

    private fun sender(store: Store, phone: Phone) = Sender(store, Asks(File(folder.root, "asks.json")), phone, "2.0.0")

    /** As a microphone gives it: a tenth of a second at a time. */
    private fun Recorder.hear(samples: ShortArray) = samples.toList().chunked(1_600).forEach { add(it.toShortArray()) }

    private fun Store.files(id: String) = File(folder, id).list().orEmpty().filter { !it.endsWith("json") }.sorted()

    private fun Store.kept(id: String) = checkNotNull(recording(id))

    @Test
    fun theSoundOfThreePiecesOneOfThemLostIsThatOfOneGo() {
        val phone = Phone()
        val all = sound(28_000)
        val store = store()
        val rec = recorder(store)
        val sender = sender(store, phone)
        rec.open()
        rec.hear(all.copyOf(16_000))
        assertEquals("a piece is whole every ten frames here", listOf("0.aac", "1.part"), store.files(rec.id))
        phone.ways += Way.LOST
        sender.pass()
        assertEquals("lost, and sent again", listOf(0, 0), phone.sent)
        assertEquals("erased once the phone has it", listOf("1.part"), store.files(rec.id))
        rec.mark()
        rec.hear(all.copyOfRange(16_000, 28_000))
        rec.stop("user")
        sender.pass()
        val head = phone.heads.getValue(rec.id)
        assertEquals(listOf(3, true, "user", 1.75, listOf(1.0)), listOf(head.pieces, head.over, head.why, head.seconds, head.marks))
        assertEquals(listOf(Stretch(DAY, 0, 2112, 28_000)), head.stretches)
        assertArrayEquals("nothing lost nor heard twice", inOneGo(all), phone.whole(rec.id))
        assertTrue(store.recordings.isEmpty() && store.files(rec.id).isEmpty())
    }

    @Test
    fun aPieceDamagedOnItsWayStaysOnTheWatchUntilItIsWell() {
        val phone = Phone()
        val store = store()
        val rec = recorder(store)
        rec.open()
        rec.hear(sound(5_000))
        rec.stop("user")
        phone.ways += listOf(Way.DAMAGED, Way.DAMAGED, Way.DAMAGED)
        val sender = sender(store, phone)
        sender.pass()
        assertEquals("not for ever", listOf(0, 0, 0), phone.sent)
        assertEquals(listOf("0.aac"), store.files(rec.id))
        sender.pass()
        assertArrayEquals(inOneGo(sound(5_000)), phone.whole(rec.id))
        assertTrue(store.recordings.isEmpty())
    }

    @Test
    fun nothingLeavesWithoutThePhoneAndAllOfItOnceItIsBack() {
        val phone = Phone()
        phone.near = false
        val store = store()
        val rec = recorder(store)
        val sender = sender(store, phone)
        rec.open()
        rec.hear(sound(40_000))
        rec.stop("user")
        sender.pass()
        assertEquals(0, phone.asked)
        assertEquals(2.5, store.waiting.seconds, 0.0)
        // Back, away in the middle, back.
        phone.near = true
        phone.ways += listOf(Way.WELL, Way.DROPS)
        sender.pass()
        assertEquals(listOf(0, 1), phone.sent)
        assertEquals(listOf("1.aac", "2.aac", "3.aac", "4.aac"), store.files(rec.id))
        phone.near = true
        // The answer is lost once: it is asked for again.
        phone.deaf = 1
        sender.pass()
        sender.pass()
        assertArrayEquals(inOneGo(sound(40_000)), phone.whole(rec.id))
        assertTrue(store.recordings.isEmpty())
    }

    @Test
    fun anAppStoppedWhileItRecordsKeepsAllButTheLastFrames() {
        val phone = Phone()
        val id = recorder(store()).run {
            open()
            hear(sound(24_000))
            aside(true)
            id
        }
        // In the middle of a frame.
        File(folder.root, "$id/2.part").appendBytes(adts(200) + ByteArray(50))
        val again = store()
        val kept = again.kept(id)
        // 2112 samples come before the sound.
        val samples = 24 * 1024 - 2112
        val seconds = samples / 16_000.0
        assertEquals(listOf(3, false, "killed"), listOf(kept.head.pieces, kept.head.over, kept.own.paused))
        assertEquals(listOf(samples, seconds, listOf(Aside(seconds, seconds))), listOf(kept.head.stretches[0].samples, kept.head.seconds, kept.head.asides))
        // The user goes on, then stops.
        val rec = go(again, id, "2026-12-25T14:06+01:00")
        rec.open()
        assertNull(again.kept(id).own.paused)
        rec.hear(sound(3_000))
        rec.mark()
        rec.stop("user")
        sender(again, phone).pass()
        val head = phone.heads.getValue(id)
        assertEquals(listOf(0 to samples, 3 to 3_000), head.stretches.map { it.piece to it.samples })
        assertEquals(listOf((samples + 3_000) / 16_000.0), head.marks)
        val all = phone.whole(id)
        assertArrayEquals(inOneGo(sound(24_000)).copyOf(all.size / 2), all.copyOf(all.size / 2))
        assertTrue(again.recordings.isEmpty())
    }

    @Test
    fun aRecordingLeftForLongIsOverWhenTheAppComesBack() {
        val rec = recorder(store())
        rec.open()
        rec.hear(sound(5_000))
        rec.pause("call")
        val kept = store(lately = false).kept(rec.id)
        assertEquals(listOf(true, "killed", null, 1), listOf(kept.head.over, kept.head.why, kept.own.paused, kept.head.pieces))
        assertEquals("read again, it says the same", kept, store().kept(rec.id))
    }

    @Test
    fun anAppStoppedBeforeTheFirstSoundLeavesNothing() {
        val rec = recorder(store())
        rec.open()
        rec.hear(sound(800))
        val again = store()
        val kept = again.kept(rec.id)
        assertTrue(kept.head.over && kept.head.stretches.isEmpty())
        sender(again, Phone()).pass()
        assertTrue(again.recordings.isEmpty())
    }

    @Test
    fun aPauseClosesAPieceAndTheTimeIsTheTimeRecorded() {
        val store = store()
        val rec = recorder(store)
        rec.open()
        rec.hear(sound(8_000))
        rec.pause("call")
        assertEquals("call", store.kept(rec.id).own.paused)
        assertEquals(listOf("0.aac"), store.files(rec.id))
        // What still comes from a microphone that is closing is not of the recording.
        rec.add(sound(1_600))
        assertEquals(0.5, rec.seconds, 0.0)
        rec.open()
        rec.aside(true)
        rec.hear(sound(16_000))
        rec.aside(false)
        rec.aside(false)
        assertEquals(listOf(Aside(0.5, 1.5)), store.kept(rec.id).head.asides)
        rec.aside(true)
        rec.stop("battery")
        val head = store.kept(rec.id).head
        assertEquals(listOf(8_000, 16_000), head.stretches.map { it.samples })
        assertEquals(listOf(Aside(0.5, 1.5), Aside(1.5, 1.5)) to "battery", head.asides to head.why)
    }

    @Test
    fun whatBecameConfidentialLeavesTheWatchBeforeAnythingElse() {
        val phone = Phone()
        val store = store()
        val rec = recorder(store)
        rec.open()
        rec.hear(sound(12_000))
        phone.secret = true
        phone.ways += Way.DROPS
        sender(store, phone).pass()
        assertEquals(Own("", null, secret = true), store.kept(rec.id).own)
        val kept = File(folder.root, "${rec.id}/own.json").readText()
        assertFalse(kept.contains("Cygne") || kept.contains("Pléiade"))
    }

    @Test
    fun aPhoneWithoutRoomIsNotSentMore() {
        val phone = Phone()
        phone.full = true
        val store = store()
        val rec = recorder(store)
        rec.open()
        rec.hear(sound(12_000))
        sender(store, phone).pass()
        assertTrue(phone.sent.isEmpty() && "0.aac" in store.files(rec.id) && store.waiting.full)
        phone.full = false
        sender(store, phone).pass()
        assertTrue(phone.sent.isNotEmpty() && !store.waiting.full)
    }

    @Test
    fun aPieceThatIsGoneFromTheWatchIsSaidToBe() {
        val phone = Phone()
        val store = store()
        val rec = recorder(store)
        rec.open()
        rec.hear(sound(24_000))
        rec.stop("user")
        File(folder.root, "${rec.id}/1.aac").delete()
        val sender = sender(store, phone)
        sender.pass()
        sender.pass()
        assertEquals(listOf(1), phone.heads.getValue(rec.id).lost)
        assertTrue(store.recordings.isEmpty())
    }
}
