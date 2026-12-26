// The calendar changed while the app is closed: Android says so, and the meetings of the widgets are written again, chosen in
// Rust by the same rules as when the app runs (`widgets.rs`). The app itself does not start.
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
import android.util.Log
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

class CalendarJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        val news = Widgets.news
        if (news != null) {
            news("calendar")
            over(params)
            return false
        }
        thread {
            try {
                val state = if (allowed(this)) "granted" else "denied"
                val events = PhoneCalendar.answer(this, state, DAYS).getJSONArray("events").toString()
                System.loadLibrary("khairan_mobile_lib")
                if (changed(Widgets.folder(this).path, events)) Widgets.draw(this, listOf("meetings"))
            } catch (e: Exception) {
                Log.w("khairan", "the calendar is not read", e)
            } catch (e: UnsatisfiedLinkError) {
                Log.w("khairan", "the calendar is not read", e)
            }
            over(params)
        }
        return true
    }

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

        private fun allowed(context: Context) = context.checkSelfPermission(Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED

        private fun scheduler(context: Context) = context.getSystemService(JobScheduler::class.java)

        private fun job(context: Context, id: Int) = JobInfo.Builder(id, ComponentName(context, CalendarJob::class.java))

        /** For the next change, once: Android forgets it when it has told it, and when the phone stops. */
        fun wait(context: Context, again: Boolean = false): Boolean {
            if (!allowed(context) || !Widgets.showsMeetings(context)) {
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
            val soon = job(context, NOW).setMinimumLatency(0).setOverrideDeadline(TimeUnit.MINUTES.toMillis(10))
            scheduler(context).schedule(soon.build())
        }
    }
}
