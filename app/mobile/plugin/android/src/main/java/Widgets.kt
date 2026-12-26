// The widgets of the home screen: when they are drawn, and with what. The file they read is chosen and written in Rust
// (`widgets.rs`); Android starts the process of the app to draw them, without the app itself.
package app.khairan.phone

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.util.SizeF
import android.widget.RemoteViews
import app.tauri.annotation.InvokeArg
import java.io.File
import java.io.IOException
import java.time.ZoneId

@InvokeArg
class PartsArgs {
    /** `meetings`, `actions`, `notes` or `look`. */
    var parts: List<String> = listOf()
}

internal object Widgets {
    /** Tells the core that something was ticked, or that the calendar changed. `null`: the app is closed. */
    var news: ((String) -> Unit)? = null

    fun folder(context: Context) = File(context.filesDir, "widgets")
    private fun ticks(context: Context) = File(folder(context), "ticks")

    fun make(context: Context): File {
        if (!ticks(context).run { isDirectory || mkdirs() }) throw IOException("no folder for the widgets")
        return folder(context)
    }

    fun read(context: Context, now: Long = System.currentTimeMillis() / 1000): What = try {
        Glance.read(File(folder(context), "glance.json").readText())?.let { if (Lock.on(context)) it.hidden() else it }?.let { What.Shown(Seen(it, ticked(context), now, ZoneId.systemDefault())) } ?: What.Never
    } catch (_: IOException) {
        What.Never
    }

    /** The app renames one while it takes it in. Ticked again meanwhile, the last one counts. */
    private fun ticked(context: Context): Map<Long, Tick> =
        ticks(context).listFiles().orEmpty().filter { it.extension == "taken" || it.extension.isEmpty() }.sortedBy { it.extension.isEmpty() }.mapNotNull { file ->
            val id = file.nameWithoutExtension.toLongOrNull() ?: return@mapNotNull null
            try {
                Tick.read(file.readText())?.let { id to it }
            } catch (_: IOException) {
                null
            }
        }.toMap()

    /** Only the core writes: one small file says what was ticked, and the app takes it in when it runs, before anything else. */
    fun tick(context: Context, action: Long, done: Boolean) {
        val ticks = File(make(context), "ticks")
        val new = File(ticks, "$action.new")
        new.writeText(Tick(done, System.currentTimeMillis() / 1000).toString())
        if (!new.renameTo(File(ticks, "$action"))) throw IOException("the tick is not kept")
        news?.invoke("ticks")
    }

    private val all = mapOf(
        NextWidget::class.java to setOf("meetings"),
        TodayWidget::class.java to setOf("meetings"),
        ToDoWidget::class.java to setOf("actions"),
        CountWidget::class.java to setOf("actions"),
        NotesWidget::class.java to setOf("notes"),
        WriteWidget::class.java to setOf(),
    )

    private fun ids(context: Context, widget: Class<out KhairanWidget>) =
        AppWidgetManager.getInstance(context)?.getAppWidgetIds(ComponentName(context, widget)) ?: intArrayOf()

    fun showsMeetings(context: Context) = all.any { (widget, parts) -> "meetings" in parts && ids(context, widget).isNotEmpty() }

    /** `parts`: those of the file that changed. */
    fun draw(context: Context, parts: Collection<String>) {
        val what = read(context)
        all.filterValues { "look" in parts || it.any(parts::contains) }.keys.forEach { widget ->
            val ids = ids(context, widget)
            if (ids.isNotEmpty()) widget.getDeclaredConstructor().newInstance().draw(context, what, ids)
        }
        lookAgain(context, what)
    }

    /** At the next moment when something drawn is no longer true. The phone is not woken for it. */
    fun lookAgain(context: Context, what: What = read(context)) {
        val alarms = context.getSystemService(AlarmManager::class.java)
        val then = PendingIntent.getBroadcast(context, 0, WidgetReceiver.intent(context, WidgetReceiver.MOMENT), PendingIntent.FLAG_IMMUTABLE)
        val change = (what as? What.Shown)?.seen?.changes?.firstOrNull()
        if (change == null || all.keys.all { ids(context, it).isEmpty() }) return alarms.cancel(then)
        alarms.set(AlarmManager.RTC, Seen.look(System.currentTimeMillis(), change * 1000), then)
    }
}

/** One of the widgets. */
abstract class KhairanWidget : AppWidgetProvider() {
    internal abstract fun of(tile: Tile): RemoteViews

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val what = Widgets.read(context)
        draw(context, what, ids)
        Widgets.lookAgain(context, what)
        CalendarJob.wait(context)
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) =
        draw(context, Widgets.read(context), intArrayOf(id))

    internal fun draw(context: Context, what: What, ids: IntArray) {
        val manager = AppWidgetManager.getInstance(context)
        ids.forEach { id -> manager.updateAppWidget(id, sized(manager.getAppWidgetOptions(id)) { w, h -> of(Tile(context, what, w, h)) }) }
    }

    private fun sized(options: Bundle, tile: (Float, Float) -> RemoteViews): RemoteViews {
        if (Build.VERSION.SDK_INT >= 31) {
            val sizes = if (Build.VERSION.SDK_INT >= 33) {
                options.getParcelableArrayList(AppWidgetManager.OPTION_APPWIDGET_SIZES, SizeF::class.java)
            } else {
                @Suppress("DEPRECATION") options.getParcelableArrayList(AppWidgetManager.OPTION_APPWIDGET_SIZES)
            }
            if (!sizes.isNullOrEmpty()) return RemoteViews(sizes.distinct().take(MOST).associateWith { tile(it.width, it.height) })
        }
        // Not placed yet: the smallest it may be.
        fun of(name: String) = options.getInt(name).takeIf { it > 0 }?.toFloat() ?: 110f
        val lying = tile(of(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH), of(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT))
        return RemoteViews(lying, tile(of(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH), of(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)))
    }

    private companion object {
        /** What Android takes at once. */
        const val MOST = 16
    }
}

class NextWidget : KhairanWidget() {
    override fun of(tile: Tile) = tile.next()
}

class TodayWidget : KhairanWidget() {
    override fun of(tile: Tile) = tile.today()
}

class ToDoWidget : KhairanWidget() {
    override fun of(tile: Tile) = tile.todo()
}

class CountWidget : KhairanWidget() {
    override fun of(tile: Tile) = tile.count()
}

class NotesWidget : KhairanWidget() {
    override fun of(tile: Tile) = tile.notes()
}

class WriteWidget : KhairanWidget() {
    override fun of(tile: Tile) = tile.write()
}

/** What the widgets wait for: a line ticked, and the moments when they say something else. */
class WidgetReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        try {
            if (intent.action == TICK) {
                Widgets.tick(context, intent.getLongExtra(ACTION, 0), intent.getBooleanExtra(DONE, true))
                return Widgets.draw(context, listOf("actions"))
            }
            // The clock, the time zone or the language of the phone changed, it started again, the app was updated, or a moment has come.
            Ended.tell(context)
            if (intent.action != MOMENT) {
                // Android forgot them if the phone started again; the calendar may have changed meanwhile.
                Reminders.arm(context)
                if (Reminders.on(context)) CalendarJob.soon(context)
            }
            Widgets.draw(context, listOf("look"))
            CalendarJob.wait(context)
            CalendarJob.goOn(context)
        } catch (e: IOException) {
            Log.w("khairan", "a widget is not drawn", e)
        }
    }

    internal companion object {
        const val MOMENT = "app.khairan.phone.MOMENT"
        private const val TICK = "app.khairan.phone.TICK"
        private const val ACTION = "action"
        private const val DONE = "done"

        fun intent(context: Context, what: String): Intent = Intent(context, WidgetReceiver::class.java).setAction(what)

        fun tick(context: Context, action: Long, done: Boolean): PendingIntent = PendingIntent.getBroadcast(
            context, 0, intent(context, TICK).setIdentifier("$action $done").putExtra(ACTION, action).putExtra(DONE, done),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }
}
