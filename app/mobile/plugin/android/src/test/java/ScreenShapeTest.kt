package app.khairan.phone

import org.junit.Assert.assertEquals
import org.junit.Test

class ScreenShapeTest {
    @Test
    fun onlyAnOrdinaryPhoneStaysUpright() {
        val held = { width: Int, height: Int -> ScreenShape.turns(width, height, 1f) }
        assertEquals("a phone, upright then lying", listOf(false, false), listOf(held(412, 915), held(915, 412)))
        assertEquals("an old one", false, held(360, 640))
        assertEquals("a folding phone, closed then open", listOf(true, true), listOf(held(475, 751), held(933, 704)))
        assertEquals("a tablet", listOf(true, true), listOf(held(800, 1280), held(1280, 800)))
        assertEquals("in points, not in dots", false, ScreenShape.turns(1080, 2400, 2.625f))
    }
}
