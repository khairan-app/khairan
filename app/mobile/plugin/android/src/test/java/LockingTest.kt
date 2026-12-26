package app.khairan.phone

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

private const val SECOND = 1_000L

class LockingTest {
    private val start = 500 * SECOND

    /** An app that started with the lock on, and whose question was answered. */
    private fun opened() = Locking(true).apply { asks(); answered(true) }

    @Test
    fun itAsksWhenTheAppStartsWithTheLockOn() {
        assertTrue(Locking(true).mayAsk)
        assertFalse(Locking(false).locked)
    }

    @Test
    fun itAsksAgainAfterMoreThanAMinuteOutOfSight() {
        for ((away, asked) in listOf(10 * SECOND to false, 60 * SECOND to false, 61 * SECOND to true, 3_600 * SECOND to true)) {
            val lock = opened()
            lock.left(start)
            lock.back(start + away, on = true)
            assertTrue("$away", lock.locked == asked)
        }
    }

    @Test
    fun withoutTheLockNothingIsAsked() {
        val lock = Locking(false)
        lock.left(start)
        lock.back(start + 3_600 * SECOND, on = false)
        assertFalse(lock.locked)
    }

    /** The minute is counted from when it first left, also when it is said twice. */
    @Test
    fun leftTwiceItCountsFromTheFirst() {
        val lock = opened()
        lock.left(start)
        lock.left(start + 50 * SECOND)
        lock.back(start + 70 * SECOND, on = true)
        assertTrue(lock.locked)
    }

    @Test
    fun aQuestionCancelledIsNotAskedAgainByItself() {
        val lock = Locking(true)
        lock.asks()
        assertFalse(lock.mayAsk)
        lock.answered(false)
        assertTrue(lock.locked)
        assertFalse(lock.mayAsk)
    }

    /** The system's screen for the code takes the app out of sight: cancelling it must not bring it back at once. */
    @Test
    fun aScreenOfTheQuestionItselfDoesNotStartItOver() {
        val lock = Locking(true)
        lock.asks()
        lock.left(start)
        lock.back(start + 5 * SECOND, on = true)
        lock.answered(false)
        assertFalse(lock.mayAsk)
    }

    @Test
    fun leftAndOpenedAgainItAsksAgainByItself() {
        val lock = Locking(true)
        lock.asks()
        lock.answered(false)
        lock.left(start)
        lock.back(start + 5 * SECOND, on = true)
        assertTrue(lock.mayAsk)
    }

    /** Asked to switch it off, the user went away without answering: the minute still counts. */
    @Test
    fun aSwitchLeftUnansweredStillLocks() {
        val lock = opened()
        lock.asks()
        lock.left(start)
        lock.back(start + 3_600 * SECOND, on = true)
        assertTrue(lock.locked)
    }

    /** The screen of the question was destroyed under it: another asks. */
    @Test
    fun aQuestionLostIsAskedAgain() {
        val lock = Locking(true)
        lock.asks()
        lock.lost()
        assertTrue(lock.mayAsk)
    }

    /** A touch from outside arrives before the app is back on the screen: it must already wait. */
    @Test
    fun outForMoreThanAMinuteItIsShutBeforeItIsBack() {
        val lock = opened()
        lock.left(start)
        assertFalse(lock.shut(start + 10 * SECOND, on = true))
        assertTrue(lock.shut(start + 61 * SECOND, on = true))
        assertFalse(lock.shut(start + 61 * SECOND, on = false))
    }

    /** Locked while the question of the switch was up, and left there: back after the minute, it asks by itself. */
    @Test
    fun lockedByTheMinuteItAsksByItself() {
        val lock = opened()
        lock.asks()
        lock.left(start)
        lock.answered(false)
        lock.back(start + 3_600 * SECOND, on = true)
        assertTrue(lock.mayAsk)
    }

    @Test
    fun swipedAwayItAsksAtTheNextOpening() {
        val lock = opened()
        lock.closed(on = true)
        assertTrue(lock.mayAsk)
    }
}
