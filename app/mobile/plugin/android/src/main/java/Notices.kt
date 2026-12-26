// The notifications told once: short enough for any wrist, and nothing in them needs a button.
package app.khairan.phone

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import app.tauri.annotation.InvokeArg
import java.util.UUID
import java.util.concurrent.TimeUnit

@InvokeArg
class NoticeArgs {
    lateinit var title: String
    lateinit var body: String
    lateinit var meeting: String

    /** All a locked screen says, for who hides there what is sensitive. */
    var locked: String = ""

    /** A touch opens « Avant » for that meeting; empty, for the one of this hour. */
    var before: String? = null

    /** Also while Khairan is on the screen. Android makes the sound the user chose for all of them. */
    var sound: Boolean = false
}

@InvokeArg
class MeetingArgs {
    lateinit var meeting: String
}

@InvokeArg
class ReminderArgs {
    lateinit var id: String
    var at: Long = 0
    lateinit var title: String
    var locked: String = ""
    lateinit var body: String
}

@InvokeArg
class RemindersArgs {
    var all: List<ReminderArgs> = listOf()
}

/** What a touch opens, as `Opened` in Rust, and the meeting or the note. */
internal const val OPEN = "khairan.open"
internal const val ABOUT = "khairan.about"

internal object Notices {
    /**
     * `locked`: the only words of a locked screen that hides what is sensitive, no name in them; empty, it says none.
     * `leaves`: for how long it may stay, in milliseconds. `at`: when it happened, if it is told late.
     */
    fun tell(context: Context, title: String, locked: String, body: String, meeting: String, before: String? = null, leaves: Long = 0, at: Long? = null) {
        val system = context.getSystemService(NotificationManager::class.java)
        system.createNotificationChannel(NotificationChannel("notices", context.getString(R.string.khairan_notices), NotificationManager.IMPORTANCE_HIGH))
        val touched = openApp(context, { putExtra(OPEN, if (before != null) "before" else "meeting").putExtra(ABOUT, (before ?: meeting).ifEmpty { null }) }, meeting.hashCode())
        fun says(words: String?) = Notification.Builder(context, "notices")
            .setSmallIcon(R.drawable.khairan_microphone)
            .setContentTitle(words)
            .setContentIntent(touched)
            .apply { if (at != null) setWhen(at).setShowWhen(true) }
        val notification = says(title)
            .setContentText(body)
            .setStyle(Notification.BigTextStyle().bigText(body))
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(says(locked.ifEmpty { null }).build())
            .setAutoCancel(true)
            .setTimeoutAfter(leaves)
        system.notify(named(meeting), 2, notification.build())
    }

    fun takeBack(context: Context, meeting: String) = context.getSystemService(NotificationManager::class.java).cancel(named(meeting), 2)

    /** The apps that may read notifications also read this name, and the meeting's own is made from its title. */
    private fun named(meeting: String) = UUID.nameUUIDFromBytes(meeting.toByteArray()).toString()

    /** The reminders to come: these, and no other. */
    fun remind(context: Context, all: List<ReminderArgs>) {
        val kept = context.getSharedPreferences("reminders", Context.MODE_PRIVATE)
        val alarms = context.getSystemService(AlarmManager::class.java)
        kept.getStringSet("ids", null).orEmpty().forEach { id -> alarms.cancel(alarm(context, id) {}) }
        all.forEach {
            // Android keeps the exact minute for the apps of clocks: it may choose within ten, so the title says how many
            // are left when it shows.
            val from = it.at - TimeUnit.MINUTES.toMillis(11)
            alarms.setWindow(AlarmManager.RTC_WAKEUP, from, TimeUnit.MINUTES.toMillis(10), alarm(context, it.id) {
                putExtra("at", it.at).putExtra("title", it.title).putExtra("locked", it.locked).putExtra("body", it.body)
            })
        }
        kept.edit().putStringSet("ids", all.map { it.id }.toSet()).apply()
    }

    private fun alarm(context: Context, id: String, fill: Intent.() -> Unit): PendingIntent {
        val intent = Intent(context, ReminderReceiver::class.java).setAction(id).apply(fill)
        return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
}

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val until = intent.getLongExtra("at", 0) - System.currentTimeMillis()
        val left = TimeUnit.MILLISECONDS.toMinutes(until + 30_000)
        val (title, body, id) = Triple(intent.getStringExtra("title"), intent.getStringExtra("body"), intent.action)
        if (left < 1 || title == null || body == null || id == null) return
        val locked = intent.getStringExtra("locked").orEmpty().replace("{n}", left.toString())
        Notices.tell(context, title.replace("{n}", left.toString()), locked, body, id, id, until + TimeUnit.MINUTES.toMillis(10))
    }
}
