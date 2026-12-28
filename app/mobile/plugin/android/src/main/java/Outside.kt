// What a recording shows outside the app: a notification that stays, with its buttons, and keeps the app running with the
// screen locked. What it says is decided in Rust (`outside.rs`), which leaves out what is confidential.
package app.khairan.phone

import android.app.ForegroundServiceStartNotAllowedException
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import app.tauri.annotation.InvokeArg

@InvokeArg
class OutsideArgs {
    lateinit var stage: String
    lateinit var title: String

    /** Stands for the title on a locked screen that hides what is sensitive. */
    lateinit var locked: String
    lateinit var line: String
    var recorded: Double = 0.0
    var share: Double? = null
    lateinit var mark: String
    lateinit var pause: String
    lateinit var resume: String
    lateinit var stop: String
    var ended: EndedArgs? = null
}

private const val CHANNEL = "recordings"
private const val ONE = 1
private const val GREEN = 0xFF1D6B4F.toInt()
private const val RED = 0xFFC8303A.toInt()

/** Longest the phone is kept awake without news of the text being written. */
private const val AWAKE_MS = 10 * 60_000L

/** The page of the app, as it was left. */
internal fun openApp(context: Context, fill: Intent.() -> Unit = {}, which: Int = 0): PendingIntent =
    PendingIntent.getActivity(context, which, launch(context).apply(fill), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

internal fun launch(context: Context): Intent = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: Intent()

/** A button of the recording: of its notification, or of a widget. */
internal fun touch(context: Context, button: String): PendingIntent =
    PendingIntent.getService(context, 0, Intent(context, RecordingService::class.java).setAction(button), PendingIntent.FLAG_IMMUTABLE)

internal object Outside {
    /** Told which button was touched. */
    var asked: ((String) -> Unit)? = null
    var now: OutsideArgs? = null
        private set

    fun show(context: Context, what: OutsideArgs) {
        val service = RecordingService.running
        now = what
        if (service != null) return service.show(what)
        try {
            context.startForegroundService(Intent(context, RecordingService::class.java))
        } catch (e: IllegalStateException) {
            // The app is not on the screen: Android lets it start nothing. The text goes on when it is back.
            if (Build.VERSION.SDK_INT < 31 || e !is ForegroundServiceStartNotAllowedException) throw e
            now = null
        }
    }

    fun hide() {
        now = null
        RecordingService.running?.over()
    }
}

class RecordingService : Service() {
    private var kind = 0
    private var shown: Notification? = null
    private val awake by lazy {
        getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "khairan:text").apply { setReferenceCounted(false) }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val button = intent?.action
        if (button != null) Outside.asked?.invoke(button)
        if (intent == null || button != null) {
            // The app is gone. Android brings back this, and nothing else, or a button it left was touched.
            if (running == null) {
                Ended.tell(this)
                stopSelf()
            }
            return comesBack()
        }
        running = this
        val what = Outside.now
        // Android wants a notification of a service that was started, even for nothing.
        if (what == null) {
            startForeground(ONE, Notification.Builder(this, channel()).setSmallIcon(R.drawable.khairan_microphone).build(), type("writing"))
            over()
        } else {
            what.ended?.let { Notices.takeBack(this, listOf(it.meeting)) }
            show(what)
        }
        return comesBack()
    }

    /** Ended while it records, to say so: only the user records again. */
    private fun comesBack() = if (running != null && Outside.now?.ended != null) START_STICKY else START_NOT_STICKY

    fun show(what: OutsideArgs) {
        Ended.keep(this, what.ended)
        val wanted = type(what.stage)
        val notification = draw(what)
        shown = notification
        if (kind != wanted) {
            kind = wanted
            startForeground(ONE, notification, wanted)
        } else {
            getSystemService(NotificationManager::class.java).notify(ONE, notification)
        }
        if (what.stage == "writing") awake.acquire(AWAKE_MS) else awake.release()
    }

    /** Android kept it aside until the user lets the app send notifications, which it asks once the recording goes on. It does not
     * bring it back by itself. */
    fun showAgain() {
        shown?.let { getSystemService(NotificationManager::class.java).notify(ONE, it) }
    }

    fun over() {
        Ended.keep(this, null)
        shown = null
        running = null
        kind = 0
        awake.release()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /** The hours Android gives in a day to what computes are used up: the text goes on when the app is opened. */
    override fun onTimeout(startId: Int, fgsType: Int) = over()

    override fun onDestroy() {
        if (running === this) running = null
        awake.release()
    }

    private fun type(stage: String) = when {
        stage != "writing" -> if (Build.VERSION.SDK_INT >= 30) ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else ServiceInfo.FOREGROUND_SERVICE_TYPE_MANIFEST
        Build.VERSION.SDK_INT >= 35 -> ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING
        else -> ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
    }

    private fun channel(): String {
        // Lower than this, a locked phone hides it and its buttons.
        val channel = NotificationChannel(CHANNEL, getString(R.string.khairan_recordings), NotificationManager.IMPORTANCE_DEFAULT)
        channel.setSound(null, null)
        channel.enableVibration(false)
        channel.setShowBadge(false)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        return CHANNEL
    }

    /** For a locked screen that hides what is sensitive: the same clock and buttons, without the title. With the lock on,
     * without the title everywhere. */
    private fun draw(what: OutsideArgs): Notification = shaped(what, Said.of(Lock.on(this), what.title, what.locked, what.line).title)
        .setVisibility(Notification.VISIBILITY_PRIVATE)
        .setPublicVersion(shaped(what, what.locked).build())
        .build()

    private fun shaped(what: OutsideArgs, title: String): Notification.Builder {
        val recording = what.stage == "recording"
        val clock = clock(what.recorded)
        val b = Notification.Builder(this, channel())
            .setSmallIcon(R.drawable.khairan_microphone)
            .setColor(if (recording) RED else GREEN)
            .setContentTitle(title)
            // The text being written says itself once.
            .setContentText(if (what.stage == "paused") "${what.line} · $clock" else what.line.takeIf { it != title })
            .setContentIntent(openApp(this))
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setUsesChronometer(recording)
            .setShowWhen(recording)
        if (recording) b.setWhen(System.currentTimeMillis() - (what.recorded * 1000).toLong())
        if (what.stage == "writing") b.setProgress(100, ((what.share ?: 0.0) * 100).toInt(), what.share == null)
        when (what.stage) {
            "recording" -> listOf("mark" to what.mark, "pause" to what.pause, "stop" to what.stop)
            "paused" -> listOf("resume" to what.resume, "stop" to what.stop)
            else -> listOf()
        }.forEach { (button, name) -> b.addAction(action(button, name)) }
        if (Build.VERSION.SDK_INT >= 31) b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        if (Build.VERSION.SDK_INT >= 36) {
            // In the bar at the top, over every app, where the phone has it.
            b.setExtras(android.os.Bundle().apply { putBoolean("android.requestPromotedOngoing", true) })
            if (what.stage == "paused") b.setShortCriticalText(clock)
        }
        return b
    }

    private fun action(button: String, name: String): Notification.Action =
        Notification.Action.Builder(null as Icon?, name, touch(this, button)).build()

    companion object {
        var running: RecordingService? = null
            private set
    }
}

/** « 24:18 », « 1:02:09 ». */
internal fun clock(seconds: Double): String {
    val s = seconds.toLong()
    val (h, m) = s / 3600 to s % 3600 / 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, s % 60) else "%02d:%02d".format(m, s % 60)
}
