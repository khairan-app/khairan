package app.khairan.phone

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SilenceTest {
    private val silence = Silence(patience = 3)

    @Test
    fun aMicrophoneThatHeardIsLostAsSoonAsItIsKeptSilent() {
        repeat(3) { assertFalse(silence.piece()) }
        assertFalse("something else changed", silence.told(false))
        assertTrue(silence.told(true))
    }

    @Test
    fun oneSilentFromTheStartWaitsForTheUserToUnblockIt() {
        assertFalse(silence.told(true))
        assertFalse(silence.piece())
        assertFalse("Android asks", silence.piece())
        assertFalse("the user answered", silence.told(false))
        repeat(10) { assertFalse(silence.piece()) }
    }

    @Test
    fun andIsLostWhenItStaysSo() {
        assertFalse(silence.told(true))
        assertFalse(silence.piece())
        assertFalse(silence.piece())
        assertTrue(silence.piece())
    }
}
