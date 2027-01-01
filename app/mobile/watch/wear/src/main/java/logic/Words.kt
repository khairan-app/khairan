// The words of the watch, the same on both systems (`words.json`), and what the clock and the calendar make of them. The Swift
// twin is `Words.swift`.
package app.khairan.wrist

import org.json.JSONObject
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.time.temporal.ChronoUnit
import java.util.Locale

/** The due day of an action, in words. */
class Due(val text: String, val late: Boolean)

class Words(json: String, val lang: String) {
    private val all: Map<String, String> = JSONObject(json).getJSONObject(lang).let { of ->
        val words = of.getJSONObject("words")
        val here = of.getJSONObject("wear")
        words.keys().asSequence().associateWith { key -> here.keys().asSequence().fold(words.getString(key)) { text, name -> text.replace("{$name}", here.getString(name)) } }
    }
    private val locale = if (lang == "fr") Locale.FRANCE else Locale.UK

    operator fun get(key: String) = all.getValue(key)

    /** Why the sound stopped. One that this version does not know is still said. */
    fun cut(why: String) = all["cut_$why"] ?: all["${why}_stop"] ?: get("cut_microphone")

    fun say(key: String, vararg with: Pair<String, Any>) = with.fold(get(key)) { text, (name, value) -> text.replace("{$name}", value.toString()) }

    /** Of a recording: « 24:18 », « 1:02:03 ». */
    fun clock(seconds: Double): String {
        val s = seconds.toLong()
        return if (s < 3_600) "%d:%02d".format(s / 60, s % 60) else "%d:%02d:%02d".format(s / 3_600, s / 60 % 60, s % 60)
    }

    /** The same for a screen reader, which takes « 24:18 » for a time of the day: « 24 min 18 s », « 1 h 02 ». */
    fun spoken(seconds: Double): String {
        val s = seconds.toLong()
        if (s >= 3_600) return say("hours", "h" to s / 3_600, "m" to "%02d".format(s / 60 % 60))
        return listOfNotNull(say("minutes", "n" to s / 60).takeIf { s >= 60 }, "${s % 60} s".takeIf { s < 60 || s % 60 > 0 }).joinToString(" ")
    }

    /** « 42 min », « 1 h 05 »: at least a minute. */
    fun long(seconds: Double): String {
        val minutes = maxOf(1L, Math.round(seconds / 60))
        return if (minutes < 60) say("minutes", "n" to minutes) else say("hours", "h" to minutes / 60, "m" to "%02d".format(minutes % 60))
    }

    /** « dans 6 min », « 16:00 »; one that has begun shows its hour: « En cours » is said of a recording. Only what comes within the hour is counted in minutes. */
    fun at(meeting: Coming, now: Long, zone: ZoneId, short: Boolean = false): String {
        val left = (meeting.start - now + 59) / 60
        return if (left in 1..60) say(if (short) "in_short" else "in", "n" to left) else hour(meeting.start, zone)
    }

    fun hour(at: Long, zone: ZoneId): String = DateTimeFormatter.ofPattern("HH:mm").format(Instant.ofEpochSecond(at).atZone(zone))

    /** « 14:30, Salle Pléiade ». */
    fun where(meeting: Coming, zone: ZoneId) = listOfNotNull(hour(meeting.start, zone), meeting.place).joinToString(", ")

    fun due(due: String?, today: LocalDate): Due? {
        due ?: return null
        val day = try {
            LocalDate.parse(due)
        } catch (_: DateTimeParseException) {
            return Due(due, false)
        }
        val away = ChronoUnit.DAYS.between(today, day)
        // French says « 1er janv. », and the system « 1 janv. ».
        val far = if (lang != "fr") "MMM d" else if (day.dayOfMonth == 1) "d'er' MMM" else "d MMM"
        val near = DateTimeFormatter.ofPattern(if (away in -6..6) "EEEE" else far, locale).format(day)
        return when {
            away == -1L -> Due(say("late", "day" to get("yesterday")), true)
            away < 0 -> Due(say("late", "day" to near), true)
            away == 0L -> Due(get("today"), false)
            away == 1L -> Due(get("tomorrow"), false)
            else -> Due(near.replaceFirstChar { it.titlecase(locale) }, false)
        }
    }

    /** What waits here for the phone; `null`: nothing. */
    fun waiting(waiting: Waiting): String? = when {
        waiting.full && waiting.any -> get("phone_full")
        waiting.seconds > 0 -> say("to_send", "time" to long(waiting.seconds))
        waiting.notes > 0 -> many("to_send_note", waiting.notes)
        waiting.questions > 0 -> many("to_send_question", waiting.questions)
        else -> null
    }

    private fun many(what: String, count: Int) = if (count == 1) get(what) else say("${what}s", "n" to count)

    companion object {
        /** The phone's language, or the watch's until it said one. */
        fun choose(said: String, system: String) = when (val lang = said.ifEmpty { system.take(2).lowercase() }) {
            "fr", "en" -> lang
            else -> "en"
        }
    }
}
