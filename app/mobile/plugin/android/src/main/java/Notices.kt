// The notifications told once: short enough for any wrist, and nothing in them needs a button.
package app.khairan.phone

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import app.tauri.annotation.InvokeArg
import java.util.UUID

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

    /** Without a sound: the microphone would hear it. */
    var quiet: Boolean = false
}

/** Each by the `meeting` it was told with. */
@InvokeArg
class TakenBackArgs {
    var all: List<String> = listOf()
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

    /** The user wants them, though there may be none for now. */
    var on: Boolean = false
}

/** What a touch opens, as `Opened` in Rust, and the meeting or the note. */
internal const val OPEN = "khairan.open"
internal const val ABOUT = "khairan.about"

internal object Notices {
    /**
     * `locked`: the only words of a locked screen that hides what is sensitive, no name in them; empty, it says none.
     * `leaves`: for how long it may stay, in milliseconds. `at`: when it happened, if it is told late. `quiet`: a channel of its
     * own, with a short vibration and no sound.
     */
    fun tell(
        context: Context, title: String, locked: String, body: String, meeting: String, before: String? = null, leaves: Long = 0,
        at: Long? = null, quiet: Boolean = false,
    ) {
        val system = context.getSystemService(NotificationManager::class.java)
        val channel = if (quiet) "answers" else "notices"
        val words = context.getString(if (quiet) R.string.khairan_answers else R.string.khairan_notices)
        val made = NotificationChannel(channel, words, NotificationManager.IMPORTANCE_HIGH)
        if (quiet) {
            made.setSound(null, null)
            made.vibrationPattern = longArrayOf(0, 60)
        }
        system.createNotificationChannel(made)
        val lock = Lock.on(context)
        val said = Said.of(lock, title, locked, body)
        val touched = openApp(context, { putExtra(OPEN, if (before != null) "before" else "meeting").putExtra(ABOUT, (before ?: meeting).ifEmpty { null }) }, meeting.hashCode())
        fun says(words: String?) = Notification.Builder(context, channel)
            .setSmallIcon(R.drawable.khairan_microphone)
            .setContentTitle(words)
            .setContentIntent(touched)
            .setAutoCancel(true)
            .setTimeoutAfter(leaves)
            .apply { if (at != null) setWhen(at).setShowWhen(true) }
        val notification = says(said.title)
            .setContentText(said.body)
            .setStyle(said.body?.let { Notification.BigTextStyle().bigText(it) })
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(says(if (lock) said.title else locked.ifEmpty { null }).build())
        system.notify(named(meeting), 2, notification.build())
    }

    /** The lock was just switched on: what still shows is replaced by its own words for a locked screen, without a sound. */
    fun hush(context: Context) {
        val system = context.getSystemService(NotificationManager::class.java)
        system.activeNotifications.filter { it.id == 2 }.forEach { shown ->
            val discreet = shown.notification.publicVersion ?: return@forEach
            system.notify(shown.tag, shown.id, Notification.Builder.recoverBuilder(context, discreet).setOnlyAlertOnce(true).build())
        }
    }

    fun takeBack(context: Context, all: List<String>) {
        val system = context.getSystemService(NotificationManager::class.java)
        all.forEach { system.cancel(named(it), 2) }
    }

    /** The apps that may read notifications also read this name, and the meeting's own is made from its title. */
    private fun named(meeting: String) = UUID.nameUUIDFromBytes(meeting.toByteArray()).toString()
}
