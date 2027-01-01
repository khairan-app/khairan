package app.khairan.phone

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.time.LocalDate
import java.time.ZoneId
import java.util.Locale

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

    /** With the patterns Android gives for a day: French says « 1er », for the first only, and a name or an hour stays as it is. */
    @Test
    fun theFirstOfAMonthIsWrittenAsPeopleDo() {
        fun said(pattern: String, locale: Locale) = listOf(1, 2, 11, 21).map { LocalDate.of(2027, 1, it).inWords(pattern, locale) }
        for (locale in listOf(Locale.FRANCE, Locale.CANADA_FRENCH, Locale.forLanguageTag("fr-US"))) {
            assertEquals(listOf("1er janvier 2027", "2 janvier 2027", "11 janvier 2027", "21 janvier 2027"), said("d MMMM y", locale))
            assertEquals(listOf("vendredi", "samedi", "lundi", "jeudi"), said("EEEE", locale))
        }
        assertEquals(listOf("1er janv.", "2 janv.", "11 janv.", "21 janv."), said("d MMM", Locale.FRANCE))
        assertEquals(listOf("ven. 1er janv.", "sam. 2 janv.", "lun. 11 janv.", "jeu. 21 janv."), said("EEE d MMM", Locale.FRANCE))
        assertEquals(listOf("Jan 1", "Jan 2", "Jan 11", "Jan 21"), said("MMM d", Locale.US))
        assertEquals(listOf("Fri 1 Jan", "Sat 2 Jan", "Mon 11 Jan", "Thu 21 Jan"), said("EEE d MMM", Locale.UK))
    }
}
