// When the phone is woken for a reminder. No permission for an exact alarm is asked: Android then delivers one between the hour
// asked and three quarters of the wait later, an hour at most, and as late as that on a phone that lies still. So the hour asked
// is early enough for that latest moment to be before the meeting, and a wake that comes early asks again, closer.
package app.khairan.phone

import java.util.concurrent.TimeUnit

internal object Reminding {
    /** Told from this long before the meeting… */
    private val early = TimeUnit.MINUTES.toMillis(15)

    /** …and the latest a wake may come is this long before. */
    private val last = TimeUnit.MINUTES.toMillis(5)

    private val hour = TimeUnit.HOURS.toMillis(1)

    /** For a meeting that starts at `at`. In the past: at once. */
    fun wake(now: Long, at: Long): Long {
        val by = at - last
        // `asked + 3/4 (asked - now) = by` gives four sevenths of the wait; an hour is the most Android adds.
        return maxOf(now + (by - now) * 4 / 7, by - hour)
    }

    fun due(now: Long, at: Long) = at - now <= early

    /** The minutes a title says, under one once it is no longer worth saying. */
    fun left(now: Long, at: Long): Long = TimeUnit.MILLISECONDS.toMinutes(at - now + 30_000)
}
