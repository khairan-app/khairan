// How the widgets look. They draw what the app wrote for them, and start nothing: a touch opens the app where it says, ticks an
// action, or stops the recording that is there.
package app.khairan.phone

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Paint
import android.graphics.Typeface
import android.os.Build
import android.os.SystemClock
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import android.text.format.DateFormat
import android.util.DisplayMetrics
import android.util.TypedValue
import android.view.View
import android.widget.RemoteViews
import java.time.Instant
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

/** What there is to draw. */
internal sealed interface What {
    class Shown(val seen: Seen) : What

    /** The app was never opened, or not since it was updated. */
    object Never : What
}

/** A text of a layout, to be measured: its size is that of `styles.xml`. */
private class Words(val id: Int, val text: String, val sp: Float, val bold: Boolean = false, val lines: Int = 1, val less: Float = 0f)

/** The colours of the app's own setting. Following the phone, they are those of its light or its dark, chosen where they are drawn. */
private class Look(theme: String?) {
    private class Colors(val text: Int, val soft: Int, val accent: Int, val late: Int, val rule: Int, val card: Int, val pill: Int, val row: Int, val open: Int)

    private val follows = theme != "light" && theme != "dark"
    private val c = when (theme) {
        "light" -> Colors(
            R.color.khairan_light_text, R.color.khairan_light_soft, R.color.khairan_light_accent, R.color.khairan_light_late, R.color.khairan_light_rule,
            R.drawable.khairan_card_light, R.drawable.khairan_pill_light, R.drawable.khairan_row_light, R.drawable.khairan_open_light,
        )
        "dark" -> Colors(
            R.color.khairan_dark_text, R.color.khairan_dark_soft, R.color.khairan_dark_accent, R.color.khairan_dark_late, R.color.khairan_dark_rule,
            R.drawable.khairan_card_dark, R.drawable.khairan_pill_dark, R.drawable.khairan_row_dark, R.drawable.khairan_open_dark,
        )
        else -> Colors(
            R.color.khairan_text, R.color.khairan_soft, R.color.khairan_accent, R.color.khairan_late, R.color.khairan_rule,
            R.drawable.khairan_card, R.drawable.khairan_pill, R.drawable.khairan_row, R.drawable.khairan_open,
        )
    }

    val open get() = c.open

    fun paint(
        context: Context, views: RemoteViews, text: List<Int> = listOf(), soft: List<Int> = listOf(), accent: List<Int> = listOf(), late: List<Int> = listOf(),
    ) = listOf(text to c.text, soft to c.soft, accent to c.accent, late to c.late).forEach { (ids, color) ->
        ids.forEach { color(context, views, it, "setTextColor", color) }
    }

    fun tint(context: Context, views: RemoteViews, id: Int) = color(context, views, id, "setColorFilter", c.accent)
    fun mark(context: Context, views: RemoteViews) = color(context, views, R.id.mark, "setColorFilter", c.late)

    fun card(views: RemoteViews) = back(views, android.R.id.background, c.card)
    fun pill(views: RemoteViews) = back(views, android.R.id.background, c.pill)
    fun row(views: RemoteViews) = back(views, R.id.row, c.row)
    fun rule(views: RemoteViews) = back(views, R.id.rule, c.rule)

    private fun back(views: RemoteViews, id: Int, what: Int) = views.setInt(id, "setBackgroundResource", what)

    private fun color(context: Context, views: RemoteViews, id: Int, how: String, color: Int) = when {
        Build.VERSION.SDK_INT >= 31 -> views.setColor(id, how, color)
        // Before Android 12, only the layout follows the phone.
        follows -> Unit
        else -> views.setInt(id, how, context.getColor(color))
    }
}

/** The largest text with which nothing is cut, up to the size of the user. */
private class Sizes(private val context: Context, most: Float) {
    private val user = context.resources.configuration.fontScale
    private val scales = (listOf(user) + STEPS.filter { it < user }).filter { it <= most }.ifEmpty { listOf(most) }

    class Size(private val metrics: DisplayMetrics, private val asIs: Boolean) {
        private fun paint(words: Words) = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
            textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, words.sp, metrics)
            typeface = if (words.bold) MEDIUM else Typeface.DEFAULT
        }

        fun width(words: Words) = paint(words).measureText(words.text) / metrics.density

        /** In `dp`, as a `TextView` of this width draws it. `null`: a word is longer than the line. */
        fun height(words: Words, width: Float): Float? {
            val (paint, room) = paint(words) to (width - words.less) * metrics.density
            if (room <= 0 || words.lines > 1 && words.text.split(' ').any { paint.measureText(it) > room }) return null
            return StaticLayout.Builder.obtain(words.text, 0, words.text.length, paint, room.toInt())
                .setMaxLines(words.lines).setEllipsize(TextUtils.TruncateAt.END).build().height / metrics.density
        }

        /** At the size of the user, the phone keeps it right by itself. */
        fun set(views: RemoteViews, all: List<Words>) = all.forEach {
            if (asIs) views.setTextViewTextSize(it.id, TypedValue.COMPLEX_UNIT_SP, it.sp)
            else views.setTextViewTextSize(it.id, TypedValue.COMPLEX_UNIT_PX, paint(it).textSize)
        }
    }

    /** The first size, from the user's down, that `fits`; the smallest when none does. */
    fun <T : Any> first(fits: (Size) -> T?): Pair<Size, T?> {
        val sizes = scales.asSequence().map { scale ->
            val scaled = context.createConfigurationContext(Configuration().apply { fontScale = scale })
            Size(scaled.resources.displayMetrics, scale == user)
        }
        var last: Size? = null
        sizes.forEach { size -> fits(size)?.let { return size to it } ?: run { last = size } }
        return checkNotNull(last) to null
    }

    private companion object {
        val STEPS = listOf(1.8f, 1.5f, 1.3f, 1.15f, 1f, 0.9f, 0.8f)
        val MEDIUM: Typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    }
}

/** One drawing of one widget, `width` × `height` in `dp`. */
internal class Tile(private val context: Context, private val what: What, private val width: Float, private val height: Float) {
    private val seen = (what as? What.Shown)?.seen
    private val look = Look(seen?.glance?.theme)
    private val views get() = checkNotNull(drawn)
    private var drawn: RemoteViews? = null
    private val locale: Locale = seen?.let { Locale.Builder().setLanguage(it.glance.lang).setRegion(Locale.getDefault().country).build() } ?: Locale.getDefault()

    private fun word(key: String, vararg fill: Pair<String, String>) = seen?.glance?.word(key, *fill).orEmpty()

    /** `may`: what is there at times only. Android draws over what was there before. */
    private fun start(layout: Int, vararg may: Int) {
        drawn = RemoteViews(context.packageName, layout)
        may.forEach { show(it, false) }
    }

    // MARK: Days and hours

    private fun said(pattern: String) = DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, pattern), locale)

    private fun said(day: LocalDate, pattern: String) = day.inWords(DateFormat.getBestDateTimePattern(locale, pattern), locale)

    private fun hour(at: Long, seen: Seen): String =
        said(if (DateFormat.is24HourFormat(context)) "Hm" else "hm").format(Instant.ofEpochSecond(at).atZone(seen.zone))

    private fun name(date: LocalDate, seen: Seen): String = when (val day = seen.day(date)) {
        Day.Today -> word("today")
        Day.Tomorrow -> word("tomorrow")
        Day.Yesterday -> word("yesterday")
        is Day.Near -> said("EEEE").format(day.date)
        is Day.Far -> said(day.date, "dMMM")
    }

    /** « lundi » at the head of a widget is « Lundi ». */
    private fun String.capital() = replaceFirstChar { it.titlecase(locale) }

    private fun place(m: Glance.Meeting) = m.call?.let { word("computer", "app" to it) } ?: m.place

    // MARK: Touches

    private fun opens(id: Int, open: String, about: String? = null) = views.setOnClickPendingIntent(id, open(context, open, about))

    private fun show(id: Int, shown: Boolean = true) = views.setViewVisibility(id, if (shown) View.VISIBLE else View.GONE)

    /** The microphone: « Avant » is shown, for this meeting or for the one of the hour. */
    private fun RemoteViews.records(m: Glance.Meeting?) {
        setViewVisibility(R.id.act, View.VISIBLE)
        setOnClickPendingIntent(R.id.act, open(context, "before", m?.key))
        setContentDescription(R.id.act, if (m == null) word("record") else word("record_this", "title" to m.title))
    }

    private fun put(words: List<Words>) = words.forEach {
        show(it.id)
        // The phone writes the clocks: their words are there to be measured.
        if (it.id != R.id.countdown && it.id != R.id.clock) views.setTextViewText(it.id, it.text)
    }

    // MARK: The next meeting

    fun next(): RemoteViews {
        start(R.layout.khairan_next, R.id.name, R.id.dot, R.id.countdown, R.id.clock, R.id.stopped, R.id.about, R.id.does, R.id.act)
        views.setInt(R.id.act, "setBackgroundResource", R.drawable.khairan_act)
        views.setImageViewResource(R.id.act, R.drawable.khairan_microphone)
        val top = seen?.top
        val name = Words(R.id.name, "", 13f, bold = true)
        var act = true
        val words = when (top) {
            is Seen.Top.Live -> live(top.live)
            is Seen.Top.Gone -> {
                act = false
                listOf(name.says(word("recording")), title(top.live.title), about(word("gone"), 4))
            }
            is Seen.Top.Meeting -> top.meeting.let { m ->
                // A phone does not hear a call: the computer records it.
                act = m.call == null
                if (act) views.records(m)
                listOf(whenIs(m, seen), title(m.title), about(listOfNotNull(hour(m.start, seen), place(m)).joinToString(", "), if (act) 1 else 2))
            }
            null -> {
                act = false
                listOf(name.says("Khairan"), title(context.getString(R.string.khairan_never), 4))
            }
            else -> {
                views.records(null)
                val says = title(word(if (top is Seen.Top.Later) "later" else "no_meeting"), 4)
                listOfNotNull(name.says(word("next")), says, if (top is Seen.Top.Closed) Words(R.id.does, word("calendar"), 13f, bold = true, lines = 2) else null)
            }
        }
        put(words)
        fit(words, height - 26 - 6 - if (act) 50 else 0)
        look.card(views)
        look.paint(
            context, views, text = listOf(R.id.title), soft = listOf(R.id.about, R.id.stopped), accent = listOf(R.id.name, R.id.countdown, R.id.does),
            late = listOf(R.id.clock),
        )
        when (top) {
            is Seen.Top.Live, is Seen.Top.Gone -> opens(android.R.id.background, "recording")
            is Seen.Top.Meeting -> opens(android.R.id.background, "meeting", top.meeting.key)
            is Seen.Top.Closed -> opens(android.R.id.background, "calendar")
            else -> opens(android.R.id.background, "today")
        }
        return views
    }

    private fun Words.says(text: String) = Words(id, text, sp, bold, lines, less)
    private fun title(text: String, lines: Int = 2) = Words(R.id.title, text, 18f, bold = true, lines = lines)
    private fun about(text: String, lines: Int = 1) = Words(R.id.about, text, 13f, lines = lines)

    private fun fit(words: List<Words>, room: Float) {
        val across = width - 28
        val (size) = Sizes(context, 2f).first { size ->
            val heights = words.map { size.height(it, across) ?: return@first null }
            Unit.takeIf { heights.sum() <= room }
        }
        size.set(views, words)
    }

    private fun whenIs(m: Glance.Meeting, seen: Seen): Words {
        val name = Words(R.id.name, "", 13f, bold = true)
        if (seen.hasBegun(m)) return name.says(word("now"))
        if (!seen.isSoon(m)) return name.says(name(seen.dayOf(m.start), seen).capital())
        val base = SystemClock.elapsedRealtime() + m.start * 1000 - System.currentTimeMillis()
        views.setChronometer(R.id.countdown, base, word("in", "time" to "%s"), true)
        return Words(R.id.countdown, word("in", "time" to clock((m.start - seen.now).toDouble())), 13f, bold = true)
    }

    private fun live(live: Glance.Live): List<Words> {
        val clock = if (live.paused) Words(R.id.stopped, clock(live.recorded.toDouble()), 13f) else {
            views.setChronometer(R.id.clock, SystemClock.elapsedRealtime() + live.since * 1000 - System.currentTimeMillis(), null, true)
            show(R.id.dot)
            Words(R.id.clock, "0:00:00", 13f, bold = true, less = 14f)
        }
        show(R.id.act)
        views.setInt(R.id.act, "setBackgroundResource", R.drawable.khairan_act_stop)
        views.setImageViewResource(R.id.act, R.drawable.khairan_stop)
        views.setContentDescription(R.id.act, word("stop"))
        views.setOnClickPendingIntent(R.id.act, touch(context, "stop"))
        return listOf(clock, title(live.title), about(word(if (live.paused) "paused" else "recording")))
    }

    // MARK: To do, in one figure

    fun count(): RemoteViews {
        start(R.layout.khairan_count, R.id.count, R.id.title, R.id.about)
        val (open, late) = (seen?.open ?: 0) to (seen?.late ?: 0)
        val name = Words(R.id.name, if (seen == null) "Khairan" else word("to_do"), 13f, bold = true)
        val words = when {
            seen == null -> listOf(name, title(context.getString(R.string.khairan_never), 4))
            open == 0 -> listOf(name, title(word("nothing"), 3))
            late == 0 -> listOf(name, Words(R.id.count, "$open", 46f))
            else -> listOf(name, Words(R.id.count, "$open", 46f), about(word("late", "n" to "$late"), 2))
        }
        put(words)
        fit(words, height - 26 - 4)
        look.card(views)
        look.paint(context, views, text = listOf(R.id.title, R.id.count), soft = listOf(R.id.about), accent = listOf(R.id.name))
        opens(android.R.id.background, "actions")
        return views
    }

    // MARK: Write a note

    fun write(): RemoteViews {
        start(R.layout.khairan_write)
        fun say(key: String, otherwise: Int) = word(key).ifEmpty { context.getString(otherwise) }
        val words = listOf(Words(R.id.title, say("write_note", R.string.khairan_write), 16f, lines = 2, less = 26f))
        put(words)
        val (size) = Sizes(context, 1.5f).first { size -> size.height(words[0], width - 112)?.takeIf { it <= 60 } }
        size.set(views, words)
        look.pill(views)
        look.paint(context, views, soft = listOf(R.id.title))
        look.tint(context, views, R.id.photo)
        opens(android.R.id.background, "new")
        opens(R.id.photo, "photo")
        views.setContentDescription(R.id.photo, say("photo", R.string.khairan_photo))
        opens(R.id.act, "before")
        views.setContentDescription(R.id.act, say("record", R.string.khairan_record))
        return views
    }

    // MARK: Lists

    /** `rows` as many as fit, from `draw`: the height of each, and how to add it. */
    private fun rows(count: Int, above: Float, head: List<Words>, draw: (Int, Sizes.Size) -> Pair<Float, () -> RemoteViews>?) {
        val room = height - above - 10
        val (size, all) = Sizes(context, 1.5f).first { size ->
            val top = head.maxOfOrNull { size.height(it, width) ?: 0f } ?: 0f
            var left = room - top
            generateSequence(0) { it + 1 }.take(count).map { draw(it, size) }.takeWhile { row ->
                left -= row?.first ?: Float.MAX_VALUE
                left >= 0
            }.toList().ifEmpty { null }
        }
        size.set(views, head)
        views.removeAllViews(R.id.rows)
        show(R.id.rows)
        all?.forEach { row -> row?.let { views.addView(R.id.rows, it.second()) } }
    }

    private fun alone(says: String, leads: String, head: List<Words>) {
        val words = listOf(Words(R.id.empty, says, 15f, lines = 3))
        put(head + words)
        val (size) = Sizes(context, 2f).first { size -> size.height(words[0], width - 32)?.takeIf { it <= height - 70 } }
        size.set(views, words)
        opens(android.R.id.background, leads)
    }

    private fun never(): RemoteViews {
        alone(context.getString(R.string.khairan_never), "today", listOf(Words(R.id.name, "Khairan", 13f, bold = true)))
        return views
    }

    fun todo(): RemoteViews {
        start(R.layout.khairan_todo, R.id.aside, R.id.rows, R.id.empty)
        look.card(views)
        val seen = seen ?: return never()
        look.paint(context, views, soft = listOf(R.id.aside, R.id.empty), accent = listOf(R.id.name))
        val lines = seen.lines
        val name = Words(R.id.name, word("to_do"), 13f, bold = true)
        // With the lock on, the widget says how many there are, not what they are.
        if (lines.isEmpty() || seen.glance.hidden && seen.open > 0) {
            val says = when (val open = if (seen.glance.hidden) seen.open else 0) {
                0 -> word("nothing")
                1 -> word("open_one")
                else -> word("open_many", "n" to "$open")
            }
            alone(says, "actions", listOf(name))
            return views
        }
        val head = listOf(name, Words(R.id.aside, if (seen.open == 1) word("open_one") else word("open_many", "n" to "${seen.open}"), 13f))
        put(head)
        rows(lines.size, 14f, head) { i, size ->
            val line = lines[i]
            val late = seen.isLate(line.action) && !line.done
            val due = due(line.action, seen)?.let { Words(if (late) R.id.late else R.id.due, it, 13f, bold = late) }
            val text = Words(R.id.title, line.action.text, 15f, lines = 2)
            val tall = size.height(text, width - 68 - (due?.let { size.width(it) + if (late) 25 else 9 } ?: 0f)) ?: return@rows null
            maxOf(48f, tall + 4) to { action(line, text, due, size) }
        }
        opens(android.R.id.background, "actions")
        return views
    }

    private fun action(line: Seen.Line, text: Words, due: Words?, size: Sizes.Size) = RemoteViews(context.packageName, R.layout.khairan_todo_row).apply {
        setTextViewText(text.id, text.text)
        setImageViewResource(R.id.box, if (line.done) R.drawable.khairan_done else look.open)
        if (line.done) setInt(R.id.title, "setPaintFlags", Paint.STRIKE_THRU_TEXT_FLAG or Paint.ANTI_ALIAS_FLAG)
        if (due != null) {
            setViewVisibility(due.id, View.VISIBLE)
            setTextViewText(due.id, due.text)
        }
        if (due?.id == R.id.late) {
            setViewVisibility(R.id.mark, View.VISIBLE)
            look.mark(context, this)
            setContentDescription(R.id.late, word("overdue", "day" to due.text).ifEmpty { due.text })
        }
        size.set(this, listOfNotNull(text, due))
        look.paint(context, this, text = if (line.done) listOf() else listOf(R.id.title), soft = listOf(R.id.due) + if (line.done) listOf(R.id.title) else listOf(), late = listOf(R.id.late))
        setContentDescription(R.id.box, "${word(if (line.done) "take_back" else "tick")}, ${line.action.text}")
        setOnClickPendingIntent(R.id.box, WidgetReceiver.tick(context, line.action.id, !line.done))
    }

    private fun due(action: Glance.Action, seen: Seen): String? {
        val date = seen.date(action.due) ?: return action.due?.take(18)
        return name(date, seen).let { if (seen.glance.lang == "fr") it.replaceFirstChar(Char::lowercase) else it }
    }

    fun today(): RemoteViews {
        start(R.layout.khairan_today, R.id.aside, R.id.rows, R.id.empty)
        look.card(views)
        val seen = seen ?: return never()
        look.paint(context, views, soft = listOf(R.id.aside, R.id.empty), accent = listOf(R.id.name))
        val meetings = seen.glance.meetings.filter { it.end > seen.now && seen.dayOf(it.start) <= seen.today }
        val head = listOf(Words(R.id.name, word("today"), 13f, bold = true), Words(R.id.aside, said(seen.today, "EEEdMMM"), 13f))
        if (meetings.isEmpty()) {
            val (says, leads) = when (seen.empty) {
                Seen.Top.Later -> word("later") to "today"
                Seen.Top.Closed -> word("calendar") to "calendar"
                else -> word("no_meeting_today") to "today"
            }
            alone(says, leads, head)
            return views
        }
        put(head)
        val next = (seen.top as? Seen.Top.Meeting)?.meeting
        rows(meetings.size, 14f, head) { i, size ->
            val m = meetings[i]
            val records = m == next && m.call == null
            val hour = Words(R.id.hour, hour(m.start, seen), 13f)
            val title = Words(R.id.title, m.title, 15f, bold = true, lines = 2)
            val about = (if (seen.hasBegun(m)) word("now") else place(m))?.let { Words(R.id.about, it, 13f) }
            val across = width - 24 - 18 - 20 - size.width(hour) - 1 - if (records) 48 else 0
            val tall = (size.height(title, across) ?: return@rows null) + (about?.let { size.height(it, across) } ?: 0f)
            maxOf(60f, tall + 12) + 8 to { meeting(m, listOfNotNull(hour, title, about), records, size) }
        }
        opens(android.R.id.background, "today")
        return views
    }

    private fun meeting(m: Glance.Meeting, words: List<Words>, records: Boolean, size: Sizes.Size) =
        RemoteViews(context.packageName, R.layout.khairan_today_row).apply {
            words.forEach { setTextViewText(it.id, it.text) }
            if (words.none { it.id == R.id.about }) setViewVisibility(R.id.about, View.GONE)
            size.set(this, words)
            look.row(this)
            look.paint(context, this, text = listOf(R.id.title), soft = listOf(R.id.hour, R.id.about))
            setOnClickPendingIntent(R.id.row, open(context, "meeting", m.key))
            if (records) records(m)
        }

    fun notes(): RemoteViews {
        start(R.layout.khairan_notes, R.id.rows, R.id.empty)
        opens(R.id.act, "new")
        views.setContentDescription(R.id.act, word("new_note").ifEmpty { context.getString(R.string.khairan_write) })
        look.card(views)
        val seen = seen ?: return never()
        look.paint(context, views, soft = listOf(R.id.empty), accent = listOf(R.id.name))
        val head = listOf(Words(R.id.name, word("notes"), 13f, bold = true))
        val notes = seen.glance.notes
        if (notes.isEmpty()) {
            alone(word("no_note"), "new", head)
            return views
        }
        put(head)
        // The button is taller than the name.
        rows(notes.size, 8f + 52f, listOf()) { i, size ->
            val n = notes[i]
            val day = seen.dayOf(n.at)
            val at = Words(R.id.hour, if (day == seen.today) hour(n.at, seen) else name(day, seen).capital(), 13f)
            val title = Words(R.id.title, n.title.ifEmpty { said(seen.dayOf(n.made), "dMMMMyyyy") }, 15f, bold = true, lines = 2, less = size.width(at) + 9)
            val about = n.line.ifEmpty { null }?.let { Words(R.id.about, it, 13f) }
            val tall = listOfNotNull(title, about).map { size.height(it, width - 32) ?: return@rows null }.sum()
            // As high as the finger wants it.
            maxOf(48f, tall + 18) to { note(n, listOfNotNull(title, at, about), size) }
        }
        opens(android.R.id.background, "notes")
        return views
    }

    private fun note(n: Glance.Note, words: List<Words>, size: Sizes.Size) = RemoteViews(context.packageName, R.layout.khairan_notes_row).apply {
        words.forEach { setTextViewText(it.id, it.text) }
        if (words.none { it.id == R.id.about }) setViewVisibility(R.id.about, View.GONE)
        size.set(this, words)
        look.rule(this)
        look.paint(context, this, text = listOf(R.id.title), soft = listOf(R.id.hour, R.id.about))
        setOnClickPendingIntent(R.id.row, open(context, "note", "${n.id}"))
    }

    companion object {
        /** Read by `PhonePlugin.opens`. Android tells two apart by their `identifier`. */
        fun open(context: Context, open: String, about: String?): PendingIntent = openApp(context, { asks(open, about) })

        /** The same, for what starts the app itself: the tile, before Android 14. */
        fun opening(context: Context, open: String, about: String?): Intent = launch(context).apply { asks(open, about) }

        private fun Intent.asks(open: String, about: String?) = setIdentifier("khairan $open $about").putExtra(OPEN, open).putExtra(ABOUT, about)
    }
}
