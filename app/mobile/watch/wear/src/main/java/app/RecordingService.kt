// Keeps the recording going with the wrist down, and shows it on the watch face. Started by « Démarrer », with the app on the
// screen, and by nothing else.
package app.khairan.wrist

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.os.BatteryManager
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import androidx.core.content.LocusIdCompat
import androidx.wear.ongoing.OngoingActivity
import androidx.wear.ongoing.Status
import java.util.concurrent.TimeUnit

class RecordingService : Service() {
    private val app get() = Khairan.of(this)
    private val main = Handler(Looper.getMainLooper())
    private lateinit var awake: PowerManager.WakeLock
    private var drawn: Any? = null

    private val battery = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val (level, scale) = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, 100) to intent.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
            app.wrist.battery(level * 100 / maxOf(1, scale), intent.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0)
        }
    }

    /** The room left, and what the phone missed while it was away. */
    private val now = object : Runnable {
        override fun run() {
            app.wrist.space()
            app.pass()
            main.postDelayed(this, TimeUnit.SECONDS.toMillis(30))
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        awake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "khairan:recording")
        ContextCompat.registerReceiver(this, battery, IntentFilter(Intent.ACTION_BATTERY_CHANGED), ContextCompat.RECEIVER_NOT_EXPORTED)
        running = this
        main.post(now)
    }

    /** Not started again by the system: nothing records by itself. */
    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        startForeground(1, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
        draw()
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        running = null
        main.removeCallbacks(now)
        unregisterReceiver(battery)
        if (awake.isHeld) awake.release()
        super.onDestroy()
    }

    private fun draw() {
        val seen = app.seen.value
        val run = seen.run?.takeIf { it.own }
        if (run == null && !seen.note && !app.starting) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            return stopSelf()
        }
        val hears = run?.paused == null
        if (hears != awake.isHeld) if (hears) awake.acquire(TimeUnit.HOURS.toMillis(12)) else awake.release()
        val what = Triple(run, seen.note, seen.words.lang)
        if (drawn == what) return
        drawn = what
        getSystemService(NotificationManager::class.java).notify(1, notification())
    }

    private fun notification(): Notification {
        val seen = app.seen.value
        val (run, words) = seen.run to seen.words
        getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel("recording", getString(R.string.recording), NotificationManager.IMPORTANCE_LOW))
        val title = if (run == null) words["note"] else if (run.secret) words["secret_meeting"] else run.title.ifEmpty { words["meeting"] }
        val paused = run?.paused != null
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val made = NotificationCompat.Builder(this, "recording").setSmallIcon(R.drawable.microphone).setContentTitle(title)
            .setContentText(words[if (paused) "paused" else "recording"]).setContentIntent(open).setOngoing(true).setCategory(NotificationCompat.CATEGORY_STOPWATCH)
        val since = SystemClock.elapsedRealtime() - (app.wrist.seconds() * 1000).toLong()
        val clock = if (paused) Status.TextPart(words["paused"]) else Status.StopwatchPart(since)
        OngoingActivity.Builder(applicationContext, 1, made).setStaticIcon(R.drawable.microphone).setTouchIntent(open)
            .setStatus(Status.Builder().addTemplate("#clock#").addPart("clock", clock).build()).setLocusId(LocusIdCompat("recording")).build().apply(applicationContext)
        return made.build()
    }

    companion object {
        private var running: RecordingService? = null

        /** Before the microphone opens. */
        fun start(context: Context) = ContextCompat.startForegroundService(context, Intent(context, RecordingService::class.java))

        /** What it shows changed, or it has nothing left to do. */
        fun follow(context: Context) = ContextCompat.getMainExecutor(context).execute { running?.takeIf { it.drawn != null }?.draw() }
    }
}
