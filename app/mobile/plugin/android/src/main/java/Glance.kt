// What the widgets read of the app: one small file, chosen and written in Rust (`app/mobile/src/widgets.rs`), and what was
// ticked on a widget since. Nothing here draws. The same rules are in `Glance.swift` of the iPhone's widgets; the same cases
// check both (`app/mobile/widget-cases.json`).
package app.khairan.phone

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.time.DateTimeException
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale

/** The moments are in seconds since 1970. */
internal data class Glance(
    val lang: String,
    val theme: String,
    val live: Live?,
    val meetings: List<Meeting>,
    val until: Long,
    val calendar: String,
    val actions: List<Action>,
    val open: Int,
    val due: Map<String, Int>,
    val notes: List<Note>,
    val words: Map<String, String>,
    val tickedStays: Long,
    /** With the lock on: no title and no text is left in it (`Discreet.kt`). */
    val hidden: Boolean = false,
) {
    data class Live(val title: String, val paused: Boolean, val recorded: Long, val since: Long, val until: Long)

    data class Meeting(val key: String, val start: Long, val end: Long, val title: String, val place: String?, val call: String?)

    /** `done`: when it was ticked, for the app that took it in. */
    data class Action(val id: Long, val text: String, val due: String?, val done: Long?)

    data class Note(val id: Long, val title: String, val line: String, val made: Long, val at: Long)

    fun word(key: String, vararg fill: Pair<String, String>) =
        fill.fold(words[key].orEmpty()) { text, (name, value) -> text.replace("{$name}", value) }

    companion object {
        fun read(text: String): Glance? = try {
            JSONObject(text).takeIf { it.getInt("version") == 1 }?.let(::of)
        } catch (_: JSONException) {
            null
        }

        private fun of(o: JSONObject) = Glance(
            lang = o.getString("lang"),
            theme = o.getString("theme"),
            live = o.optJSONObject("live")?.let {
                Live(it.getString("title"), it.getBoolean("paused"), it.getLong("recorded"), it.getLong("since"), it.getLong("until"))
            },
            meetings = o.getJSONArray("meetings").all {
                Meeting(it.getString("key"), it.getLong("start"), it.getLong("end"), it.getString("title"), it.text("place"), it.text("call"))
            },
            until = o.getLong("until"),
            calendar = o.getString("calendar"),
            actions = o.getJSONArray("actions").all {
                Action(it.getLong("id"), it.getString("text"), it.text("due"), if (it.isNull("done")) null else it.getLong("done"))
            },
            open = o.getInt("open"),
            due = o.getJSONObject("due").let { due -> due.keys().asSequence().associateWith(due::getInt) },
            notes = o.getJSONArray("notes").all { Note(it.getLong("id"), it.getString("title"), it.getString("line"), it.optLong("made"), it.getLong("at")) },
            words = o.getJSONObject("words").let { words -> words.keys().asSequence().associateWith(words::getString) },
            tickedStays = o.getLong("ticked_stays"),
        )

        private fun <T> JSONArray.all(of: (JSONObject) -> T) = List(length()) { of(getJSONObject(it)) }

        private fun JSONObject.text(name: String) = if (isNull(name)) null else getString(name)
    }
}

/** Ticked on a widget, and not taken in by the app yet. */
internal data class Tick(val done: Boolean, val at: Long) {
    override fun toString() = "${if (done) "done" else "open"} $at"

    companion object {
        /** « done 1795699800 » or « open 1795699800 ». */
        fun read(text: String): Tick? {
            val (what, at) = text.trim().split(' ').takeIf { it.size == 2 } ?: return null
            return if (what == "done" || what == "open") at.toLongOrNull()?.let { Tick(what == "done", it) } else null
        }
    }
}

/** The place of a day next to today. */
internal sealed interface Day {
    object Today : Day
    object Tomorrow : Day
    object Yesterday : Day

    /** In the six days before or after: its name is enough. */
    data class Near(val date: LocalDate) : Day
    data class Far(val date: LocalDate) : Day
}

/** A day as `pattern` writes it, which the phone gives. French says « 1er janv. », as the app does, and the phone « 1 janv. ». */
internal fun LocalDate.inWords(pattern: String, locale: Locale): String {
    val first = locale.language == "fr" && dayOfMonth == 1
    return DateTimeFormatter.ofPattern(if (first) pattern.replace(Regex("d+"), "d'er'") else pattern, locale).format(this)
}

/** The file as it is to be drawn at some moment. */
internal class Seen(val glance: Glance, val ticks: Map<Long, Tick>, val now: Long, val zone: ZoneId) {
    val today: LocalDate = dayOf(now)

    fun dayOf(at: Long): LocalDate = Instant.ofEpochSecond(at).atZone(zone).toLocalDate()

    sealed interface Top {
        data class Live(val live: Glance.Live) : Top

        /** It was recording, and the app says nothing any more. */
        data class Gone(val live: Glance.Live) : Top
        data class Meeting(val meeting: Glance.Meeting) : Top
        object None : Top

        /** The calendar is not read: there may be meetings. */
        object Closed : Top

        /** The app was not opened for so long that nothing is known. */
        object Later : Top
    }

    val top: Top = run {
        val next = comes.firstOrNull()
        when {
            glance.live != null -> if (now < glance.live.until) Top.Live(glance.live) else Top.Gone(glance.live)
            next != null -> Top.Meeting(next)
            else -> empty
        }
    }

    /** Why no meeting is shown. */
    val empty: Top get() = if (now >= glance.until) Top.Later else if (glance.calendar == "granted") Top.None else Top.Closed

    /** A meeting that has begun leaves its place to the next one after ten minutes. */
    val comes: List<Glance.Meeting> get() = glance.meetings.filter { it.start + BEGUN > now && it.end > now }

    fun hasBegun(m: Glance.Meeting) = m.start <= now

    /** « In 25 minutes », and no longer « today ». */
    fun isSoon(m: Glance.Meeting) = !hasBegun(m) && m.start - now <= SOON

    fun day(date: LocalDate): Day = when (val days = ChronoUnit.DAYS.between(today, date)) {
        0L -> Day.Today
        1L -> Day.Tomorrow
        -1L -> Day.Yesterday
        else -> if (days in -6..6) Day.Near(date) else Day.Far(date)
    }

    data class Line(val action: Glance.Action, val done: Boolean)

    /** Since when it is ticked. */
    private fun done(action: Glance.Action) = ticks[action.id].let { tick -> if (tick == null) action.done else tick.at.takeIf { tick.done } }

    /** Ticked, a line stays a while where it was. */
    val lines: List<Line>
        get() = glance.actions.mapNotNull { action ->
            val done = done(action)
            if (done != null && now >= done + glance.tickedStays) null else Line(action, done != null)
        }

    /** What was ticked since the app counted. */
    private fun since(which: (Glance.Action) -> Boolean) = glance.actions.filter(which).sumOf { action ->
        val tick = ticks[action.id]
        (if (tick == null || tick.done == (action.done != null)) 0 else if (tick.done) -1 else 1).toInt()
    }

    val open: Int get() = maxOf(0, glance.open + since { true })

    val late: Int get() = maxOf(0, glance.due.filterKeys { it < today.toString() }.values.sum() + since(::isLate))

    fun isLate(action: Glance.Action) = date(action.due)?.isBefore(today) == true

    /** `null`: words, as they were said in the meeting. */
    fun date(due: String?): LocalDate? = try {
        due?.takeIf { it.length == 10 }?.let(LocalDate::parse)
    } catch (_: DateTimeException) {
        null
    }

    /** When something drawn is no longer true, up to where the file knows. */
    val changes: List<Long>
        get() {
            val days = generateSequence(today.plusDays(1)) { it.plusDays(1) }.map { it.atStartOfDay(zone).toEpochSecond() }
            return (
                listOf(glance.until) + glance.meetings.flatMap { listOf(it.start - SOON, it.start, it.start + BEGUN, it.end) } +
                    days.takeWhile { it <= glance.until } + listOfNotNull(glance.live?.until) +
                    glance.actions.mapNotNull { done(it)?.plus(glance.tickedStays) }
                ).filter { it > now }.distinct().sorted()
        }

    companion object {
        const val BEGUN = 600L
        const val SOON = 3600L

        /**
         * When to look again, in milliseconds, for a change at `at`. Without a permission of clocks, Android is late by up to three
         * quarters of what is asked for, an hour at most: asked for this early, it is never late, and the last times are close.
         */
        fun look(now: Long, at: Long): Long {
            val left = at - now
            return when {
                left <= 10_000 -> at
                left > 140 * 60_000L -> at - 60 * 60_000L
                else -> now + left * 4 / 7
            }
        }
    }
}
