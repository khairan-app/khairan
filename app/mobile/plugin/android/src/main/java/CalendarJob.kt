// The calendar changed while the app is closed: Android says so, and the meetings of the widgets and of the reminders are
// chosen again in Rust by the same rules as when the app runs (`widgets.rs`, `reminders.rs`). The app itself does not start.
// Also: while a summary or an answer is awaited, a look at the computer every quarter of an hour at most (`asked.rs`).
package app.khairan.phone

import android.Manifest
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.provider.CalendarContract
import android.provider.Settings
import android.util.Log
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import org.json.JSONObject

class CalendarJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        val news = Widgets.news
        // The app that runs does the waiting. It ended meanwhile: Android starts the job again, and the closed app looks.
        if (params.jobId == STAY && news != null) return true
        if (params.jobId == LOOK || params.jobId == STAY) return look(params, news)
        if (news != null) {
            news("calendar")
            over(params)
            return false
        }
        thread {
            try {
                val events = events(this)
                System.loadLibrary("khairan_mobile_lib")
                if (Widgets.showsMeetings(this) && changed(Widgets.folder(this).path, events)) Widgets.draw(this, listOf("meetings"))
                if (Reminders.on(this)) readReminders(this)
            } catch (e: Exception) {
                Log.w("khairan", "the calendar is not read", e)
            } catch (e: UnsatisfiedLinkError) {
                Log.w("khairan", "the calendar is not read", e)
            }
            over(params)
        }
        return true
    }

    /** An app that runs looks by itself: the job only holds it awake until it says `looked`. */
    private fun look(params: JobParameters, news: ((String) -> Unit)?): Boolean {
        if (news != null) {
            looking = this to params
            news("calendar")
            return true
        }
        thread {
            try {
                System.loadLibrary("khairan_mobile_lib")
                val name = Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL
                val machine = Settings.Secure.getString(contentResolver, Settings.Secure.ANDROID_ID)
                val language = resources.configuration.locales[0].toLanguageTag()
                look(dataDir.path, name, machine, language)?.let { found(JSONObject(it)) }
            } catch (e: Exception) {
                Log.w("khairan", "the computer was not looked at", e)
            } catch (e: UnsatisfiedLinkError) {
                Log.w("khairan", "the computer was not looked at", e)
            }
            jobFinished(params, false)
        }
        return true
    }

    private fun found(found: JSONObject) {
        val gone = found.getJSONArray("gone")
        Notices.takeBack(this, List(gone.length()) { gone.getString(it) })
        val notices = found.getJSONArray("notices")
        for (at in 0 until notices.length()) {
            val one = notices.getJSONObject(at)
            val meeting = one.getString("meeting")
            Notices.tell(this, one.getString("title"), one.getString("locked"), one.getString("body"), meeting, quiet = one.getBoolean("quiet"))
        }
        if (!found.getBoolean("awaits")) awaits(this, false)
        Widgets.draw(this, listOf("look"))
    }

    /** What a look of the closed app found, or `null` when it did not look. */
    private external fun look(data: String, name: String, machine: String, language: String): String?

    /** What changed meanwhile is not lost: the next wait takes the place of this one, which stops for it. */
    private fun over(params: JobParameters) {
        if (params.jobId != CHANGE || !wait(this, true)) jobFinished(params, false)
    }

    override fun onStopJob(params: JobParameters) = false

    /** `false`: the app was never opened, or not since it was updated. */
    private external fun changed(folder: String, events: String): Boolean

    internal companion object {
        /** Of the calendar: more than the widgets show. */
        private const val DAYS = 14
        private const val CHANGE = 1
        private const val NOW = 2
        private const val LOOK = 3
        private const val STAY = 4

        /** The job that waits for the running app to say that it has looked. */
        private var looking: Pair<CalendarJob, JobParameters>? = null

        fun looked() {
            looking?.let { (job, params) -> job.jobFinished(params, false) }
            looking = null
        }

        /**
         * The app that was just left is not frozen, for as long as Android allows: a minute at least with an expedited job. Refused,
         * it is a job like any other, which may start too late.
         */
        fun stays(context: Context, on: Boolean) {
            if (!on) return scheduler(context).cancel(STAY)
            fun soon() = job(context, STAY).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
                scheduler(context).schedule(soon().setExpedited(true).build()) == JobScheduler.RESULT_SUCCESS
            ) {
                return
            }
            scheduler(context).schedule(soon().build())
        }

        /** While a summary or an answer is awaited, and only then. With a network: without one, there is nobody to look at. */
        fun awaits(context: Context, on: Boolean) {
            if (!on) return scheduler(context).cancel(LOOK)
            if (scheduler(context).getPendingJob(LOOK) != null) return
            // Android gives no shorter period, and less often to an app that is seldom opened.
            val every = job(context, LOOK).setPeriodic(TimeUnit.MINUTES.toMillis(15))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setPersisted(true)
            scheduler(context).schedule(every.build())
        }

        private fun allowed(context: Context) = context.checkSelfPermission(Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED

        private fun events(context: Context): String {
            val state = if (allowed(context)) "granted" else "denied"
            return PhoneCalendar.answer(context, state, DAYS).getJSONArray("events").toString()
        }

        /** The reminders chosen again from the calendar as it is now, with the app closed. What is kept stays if they cannot be. */
        fun readReminders(context: Context, ringing: String? = null) {
            try {
                val events = if (allowed(context)) events(context) else ""
                System.loadLibrary("khairan_mobile_lib")
                val all = Reminders.read(Widgets.folder(context).path, events) ?: return
                Reminders.keep(context, Reminders.parse(all), true, ringing)
            } catch (e: Exception) {
                Log.w("khairan", "the reminders keep their meetings", e)
            } catch (e: UnsatisfiedLinkError) {
                Log.w("khairan", "the reminders keep their meetings", e)
            }
        }

        private fun scheduler(context: Context) = context.getSystemService(JobScheduler::class.java)

        private fun job(context: Context, id: Int) = JobInfo.Builder(id, ComponentName(context, CalendarJob::class.java))

        /** For the next change, once: Android forgets it when it has told it, and when the phone stops. */
        fun wait(context: Context, again: Boolean = false): Boolean {
            if (!allowed(context) || !(Widgets.showsMeetings(context) || Reminders.on(context))) {
                scheduler(context).cancel(CHANGE)
                return false
            }
            // Asked again while it works, it would be stopped.
            if (!again && scheduler(context).getPendingJob(CHANGE) != null) return true
            val calendar = JobInfo.TriggerContentUri(CalendarContract.CONTENT_URI, JobInfo.TriggerContentUri.FLAG_NOTIFY_FOR_DESCENDANTS)
            // A calendar that is refreshed writes line by line.
            val job = job(context, CHANGE).addTriggerContentUri(calendar)
                .setTriggerContentUpdateDelay(TimeUnit.SECONDS.toMillis(3)).setTriggerContentMaxDelay(TimeUnit.MINUTES.toMillis(1))
            return scheduler(context).schedule(job.build()) == JobScheduler.RESULT_SUCCESS
        }

        /** The days go by without the app: the file knows seven, it is written again with the days after them. */
        fun goOn(context: Context) {
            val seen = (Widgets.read(context) as? What.Shown)?.seen ?: return
            if (Widgets.news != null || !Widgets.showsMeetings(context) || seen.glance.until - seen.now > TimeUnit.DAYS.toSeconds(6)) return
            soon(context)
        }

        /** A look at the calendar in the minutes to come. */
        fun soon(context: Context) {
            val soon = job(context, NOW).setMinimumLatency(0).setOverrideDeadline(TimeUnit.MINUTES.toMillis(10))
            scheduler(context).schedule(soon.build())
        }
    }
}
