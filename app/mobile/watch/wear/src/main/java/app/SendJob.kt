// Sends what waits while nobody looks at the watch: Android stops an app that is not on the screen, but not its job.
package app.khairan.wrist

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

class SendJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        thread(name = "khairan.send") {
            val app = Khairan.of(this)
            app.passNow()
            jobFinished(params, waits(app))
        }
        return true
    }

    /** What had left is not sent again. */
    override fun onStopJob(params: JobParameters) = true

    companion object {
        private fun waits(app: Khairan) = app.wrist.store.waiting.run { seconds > 0 || notes > 0 }

        /** Once now, then less and less often: the phone coming back asks too. */
        fun ask(context: Context) {
            val jobs = context.getSystemService(JobScheduler::class.java)
            if (jobs.getPendingJob(1) != null) return
            jobs.schedule(
                JobInfo.Builder(1, ComponentName(context, SendJob::class.java)).setOverrideDeadline(0)
                    .setBackoffCriteria(TimeUnit.MINUTES.toMillis(5), JobInfo.BACKOFF_POLICY_EXPONENTIAL).build(),
            )
        }
    }
}
