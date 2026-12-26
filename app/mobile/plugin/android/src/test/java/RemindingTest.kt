package app.khairan.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private const val MINUTE = 60_000L
private const val HOUR = 60 * MINUTE

class RemindingTest {
    private val at = 100 * 24 * HOUR

    /** What Android gives an inexact alarm: from the hour asked to three quarters of the wait later, an hour at most. */
    private fun latest(now: Long, asked: Long) = asked + if (asked > now) minOf((asked - now) * 3 / 4, HOUR) else 0

    @Test
    fun theLatestAndroidMayWakeUsIsBeforeTheMeeting() {
        for (ahead in listOf(6 * MINUTE, 10 * MINUTE, 20 * MINUTE, HOUR, 3 * HOUR, 72 * HOUR)) {
            val now = at - ahead
            val by = latest(now, Reminding.wake(now, at))
            assertTrue("$ahead ahead: ${(at - by) / MINUTE} min before", by <= at - 5 * MINUTE)
        }
    }

    /** Woken as early or as late as Android may, each time: told between a quarter of an hour and five minutes before. */
    @Test
    fun itIsToldShortlyBeforeAfterAFewWakes() {
        for (late in listOf(false, true)) {
            var now = at - 72 * HOUR
            var wakes = 0
            while (!Reminding.due(now, at)) {
                val asked = Reminding.wake(now, at)
                assertTrue("Android takes one in nine minutes from a phone that sleeps", wakes == 0 || asked - now >= 4 * MINUTE)
                now = if (late) latest(now, asked) else asked
                wakes++
            }
            assertTrue("$wakes wakes", wakes <= 4)
            assertTrue("told ${(at - now) / MINUTE} min before", at - now in 5 * MINUTE..15 * MINUTE)
        }
    }

    @Test
    fun aMeetingThatIsAboutToStartIsToldAtOnce() {
        val now = at - 3 * MINUTE
        assertTrue(Reminding.due(now, at))
        assertTrue(Reminding.wake(now, at) <= now)
        assertEquals(3, Reminding.left(now, at))
        assertEquals(0, Reminding.left(at + 10_000, at))
    }
}
