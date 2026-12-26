package app.khairan.phone

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.time.LocalDate
import java.time.ZoneId

/** The same cases as `GlanceTests.swift` of the iPhone's widgets. */
class GlanceTest {
    private val cases = JSONArray(File("../../widget-cases.json").readText()).let { all -> List(all.length(), all::getJSONObject) }

    private fun name(day: Day) = when (day) {
        Day.Today -> "today"
        Day.Tomorrow -> "tomorrow"
        Day.Yesterday -> "yesterday"
        is Day.Near -> "near ${day.date}"
        is Day.Far -> "far ${day.date}"
    }

    private fun JSONObject.texts(name: String) = optJSONArray(name)?.let { all -> List(all.length()) { all.get(it).toString() } }

    @Test
    fun drawsWhatIsTrue() {
        assertTrue(cases.size > 15)
        cases.forEach { one ->
            val (says, expected) = one.getString("name") to one.getJSONObject("expected")
            val glance = Glance.read(one.getJSONObject("glance").toString())
            if (glance == null) return@forEach assertEquals(says, expected.getString("top"), "never")
            val ticks = one.getJSONObject("ticks").let { all ->
                all.keys().asSequence().mapNotNull { id -> Tick.read(all.getString(id))?.let { id.toLong() to it } }.toMap()
            }
            val seen = Seen(glance, ticks, one.getLong("now"), ZoneId.of(one.getString("zone")))
            val top = seen.top
            val shown = when (top) {
                is Seen.Top.Live -> "live"
                is Seen.Top.Gone -> "gone"
                is Seen.Top.Meeting -> top.meeting.key
                Seen.Top.None -> "none"
                Seen.Top.Closed -> "closed"
                Seen.Top.Later -> "later"
            }
            assertEquals(says, expected.getString("top"), shown)
            val meeting = (top as? Seen.Top.Meeting)?.meeting
            val whenIs = meeting?.let { if (seen.hasBegun(it)) "now" else if (seen.isSoon(it)) "soon" else name(seen.day(seen.dayOf(it.start))) }
            assertEquals(says, expected.opt("when"), whenIs)
            if (expected.has("open")) assertEquals(says, expected.getInt("open"), seen.open)
            if (expected.has("late")) assertEquals(says, expected.getInt("late"), seen.late)
            expected.texts("lines")?.let { assertEquals(says, it, seen.lines.map { l -> "${l.action.id} ${if (l.done) "done" else "open"}" }) }
            expected.texts("changes")?.let { assertEquals(says, it, seen.changes.map(Long::toString)) }
            expected.texts("days")?.let { days ->
                assertEquals(says, days, glance.actions.map { a ->
                    (seen.date(a.due)?.let { name(seen.day(it)) } ?: if (a.due == null) "" else "words") + if (seen.isLate(a)) " late" else ""
                })
            }
        }
    }

    @Test
    fun aTickIsWrittenAsTheAppReadsIt() {
        val tick = Tick(true, 1_795_699_800)
        assertEquals("done 1795699800", tick.toString())
        assertEquals(tick, Tick.read("$tick\n"))
        assertEquals(null, Tick.read("done"))
    }

    /** As late as Android may be each time, the change is drawn at its minute. */
    @Test
    fun aLateAlarmIsNeverLateForWhatItDraws() {
        for (left in listOf(1_000L, 25 * 60_000L, 100 * 60_000L, 9 * 3_600_000L, 30 * 3_600_000L)) {
            var (now, times) = 0L to 0
            while (now < left) {
                val asked = Seen.look(now, left)
                now = asked + if (asked - now < 10_000) 0 else minOf((asked - now) * 3 / 4, 3_600_000)
                times++
            }
            assertTrue("$left: $now", now - left < 1_000)
            assertTrue("$left: $times times", times <= 12)
        }
    }

    @Test
    fun theDayIsTheOneOfThePhone() {
        val glance = Glance("fr", "system", null, listOf(), 0, "granted", listOf(), 0, mapOf(), listOf(), mapOf("late" to "dont {n} en retard"), 300)
        assertEquals(LocalDate.of(2026, 11, 27), Seen(glance, mapOf(), 1_795_734_000, ZoneId.of("Europe/Paris")).today)
        assertEquals("dont 2 en retard", glance.word("late", "n" to "2"))
    }
}
