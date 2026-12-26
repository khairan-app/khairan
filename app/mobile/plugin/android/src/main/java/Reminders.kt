// The reminders before a meeting. They are kept on the disk: Android forgets its alarms when the phone stops, and the calendar
// may change while the app is closed. When to wake is in `Reminding.kt`; which meetings, and in what words, in Rust
// (`reminders.rs`).
package app.khairan.phone

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

internal object Reminders {
    private fun kept(context: Context) = context.getSharedPreferences("reminders", Context.MODE_PRIVATE)

    /** The user wants them. Before 2.0, only the ids of those left with Android were kept. */
    fun on(context: Context) = kept(context).let { it.getBoolean("on", !it.getStringSet("ids", null).isNullOrEmpty()) }

    /** The ones to come: these, and no other. `ringing`: the one whose alarm is being looked at, not set again meanwhile. */
    @Synchronized
    fun keep(context: Context, all: List<ReminderArgs>, on: Boolean, ringing: String? = null) {
        val kept = kept(context)
        val alarms = context.getSystemService(AlarmManager::class.java)
        kept.getStringSet("ids", null).orEmpty().forEach { alarms.cancel(alarm(context, it)) }
        val told = kept.getStringSet("told", null).orEmpty().intersect(all.map(::key).toSet())
        val json = JSONArray(all.map { JSONObject().put("id", it.id).put("at", it.at).put("title", it.title).put("locked", it.locked).put("body", it.body) })
        kept.edit().putBoolean("on", on).putString("all", json.toString()).putStringSet("ids", all.map { it.id }.toSet()).putStringSet("told", told).apply()
        arm(context, ringing)
        CalendarJob.wait(context)
    }

    /** Leaves with Android the alarms of those that were not told. */
    @Synchronized
    fun arm(context: Context, but: String? = null) {
        val told = kept(context).getStringSet("told", null).orEmpty()
        all(context).orEmpty().filter { it.id != but && key(it) !in told }.forEach { set(context, it) }
    }

    /** `null`: nothing was kept by this version yet. */
    private fun all(context: Context): List<ReminderArgs>? = kept(context).getString("all", null)?.let { parse(it) }

    fun parse(json: String): List<ReminderArgs> = JSONArray(json).let { all ->
        (0 until all.length()).map { all.getJSONObject(it) }.map { one ->
            ReminderArgs().apply {
                id = one.getString("id")
                at = one.getLong("at")
                title = one.getString("title")
                locked = one.optString("locked")
                body = one.getString("body")
            }
        }
    }

    /** The same meeting at the same hour. */
    private fun key(one: ReminderArgs) = "${one.id}@${one.at}"

    /** A wake: tells the reminder if it is time, asks for a closer one if not. `set` before 2.0: what its alarm carries. */
    @Synchronized
    fun rings(context: Context, id: String, carried: ReminderArgs?) {
        val all = all(context)
        val one = if (all == null) carried else all.find { it.id == id }
        // Gone from the meetings: cancelled, or moved too far.
        if (one == null) return
        val kept = kept(context)
        val told = kept.getStringSet("told", null).orEmpty()
        if (key(one) in told) return
        val now = System.currentTimeMillis()
        if (!Reminding.due(now, one.at)) return set(context, one)
        val left = Reminding.left(now, one.at)
        if (left < 1) return
        fun said(words: String) = words.replace("{n}", left.toString())
        Notices.tell(context, said(one.title), said(one.locked), one.body, id, id, one.at - now + TimeUnit.MINUTES.toMillis(10))
        kept.edit().putStringSet("told", told + key(one)).apply()
    }

    fun due(context: Context, id: String, carried: ReminderArgs?): Boolean {
        val one = all(context)?.find { it.id == id } ?: carried
        return one != null && Reminding.due(System.currentTimeMillis(), one.at)
    }

    private fun set(context: Context, one: ReminderArgs) {
        context.getSystemService(AlarmManager::class.java)
            .setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, Reminding.wake(System.currentTimeMillis(), one.at), alarm(context, one.id))
    }

    private fun alarm(context: Context, id: String): PendingIntent {
        val intent = Intent(context, ReminderReceiver::class.java).setAction(id)
        return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    /** The list as Rust makes it from what the app last wrote and the calendar's events, empty when it may not be read. */
    external fun read(folder: String, events: String): String?
}

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.action ?: return
        // An alarm set by a version before 2.0 carries the words.
        val carried = intent.getStringExtra("title")?.let {
            ReminderArgs().apply {
                this.id = id
                at = intent.getLongExtra("at", 0)
                title = it
                body = intent.getStringExtra("body").orEmpty()
            }
        }
        val later = goAsync()
        thread {
            try {
                // The calendar is read again before anything is told: a meeting that moved or was cancelled since is not
                // announced at its old hour. An app that runs sees to that itself.
                if (Widgets.news == null && Reminders.due(context, id, carried)) CalendarJob.readReminders(context, id)
                Reminders.rings(context, id, carried)
            } finally {
                later.finish()
            }
        }
    }
}
