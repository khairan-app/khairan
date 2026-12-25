// A call or another app gives the microphone back. Nothing opens it again but the user, who is told of it (`outside.rs`): the
// service of the recording keeps the app running until then.
package app.khairan.phone

import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit

/** Why the microphone stopped, or does not open: the words of the Rust side. */
internal enum class Lost { call, app, microphone }

/** `every`: milliseconds between two looks. Android only tells that a call is over since version 12. */
internal class Interruption(private val every: Long = 2_000, private val isFree: () -> Boolean) {
    /** Told once for each time the microphone was taken. */
    @Volatile var over: (() -> Unit)? = null
    private val looks = Executors.newSingleThreadScheduledExecutor { Thread(it, "khairan.interruption").apply { isDaemon = true } }
    private var looking: ScheduledFuture<*>? = null

    @Synchronized
    fun begins(by: Lost) {
        forget()
        // Nothing took it: it stopped by itself.
        if (by != Lost.microphone) looking = looks.scheduleWithFixedDelay(::look, every, every, TimeUnit.MILLISECONDS)
    }

    /** The microphone is opened again. */
    @Synchronized
    fun forget() {
        looking?.cancel(false)
        looking = null
    }

    private fun look() {
        val free = isFree()
        synchronized(this) {
            if (!free || looking == null) return
            forget()
        }
        over?.invoke()
    }
}
