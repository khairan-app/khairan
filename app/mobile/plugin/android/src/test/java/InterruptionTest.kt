package app.khairan.phone

import org.junit.Assert.assertEquals
import org.junit.Test
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

class InterruptionTest {
    private val free = AtomicBoolean(false)
    private val told = AtomicInteger()
    private val interruption = Interruption(every = 2) { free.get() }.apply { over = { told.incrementAndGet() } }

    /** For many looks. */
    private fun waits() = Thread.sleep(100)

    @Test
    fun theEndOfACallIsToldOnceHoweverLongItLasts() {
        interruption.begins(Lost.call)
        waits()
        assertEquals("it goes on", 0, told.get())
        free.set(true)
        waits()
        assertEquals(1, told.get())
        interruption.begins(Lost.app)
        waits()
        assertEquals("another one", 2, told.get())
    }

    @Test
    fun nothingIsToldOfWhatDoesNotMatterAnyMore() {
        interruption.begins(Lost.call)
        interruption.forget()
        free.set(true)
        waits()
        assertEquals("the user has resumed", 0, told.get())
        interruption.begins(Lost.microphone)
        waits()
        assertEquals("nothing had taken it", 0, told.get())
    }
}
