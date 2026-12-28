package app.khairan.phone

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class EngineTest {
    /** Before 144, only a page alone on the screen is told; before 139 it is not told of the keyboard; before 136, of nothing. */
    @Test
    fun aRecentEngineTellsThePageWhatCoversIt() {
        for ((engine, told) in listOf("91.0.4472.114" to false, "138.0.7204.63" to false, "143.0.7499.192" to false, "144.0.7559.31" to true, "162.0.8245.0" to true)) {
            for (android in listOf(30, 33, 37)) assertEquals("$engine on $android", told, knowsItsRoom(android, engine))
        }
    }

    /** The buttons at the bottom are a keyboard to it there, and the page is told of neither. */
    @Test
    fun noEngineDoesOnAndroid10() {
        for (engine in listOf("91.0.4472.114", "145.0.7632.218", "162.0.8245.0", null)) assertEquals("$engine", false, knowsItsRoom(29, engine))
    }

    @Test
    fun anEngineThatDoesNotSayItsVersionIsTrusted() {
        for (engine in listOf(null, "", "main", "v2.1")) {
            assertEquals("$engine", true, knowsItsRoom(34, engine))
            assertEquals("$engine", false, tooOld(engine))
        }
    }

    @Test
    fun theUserIsAskedForANewerOneOnlyBelowWhatThePageIsBuiltFor() {
        for ((engine, old) in listOf("91.0.4472.114" to true, "110.0.5481.153" to true, "111.0.5563.15" to false, "145.0.7632.218" to false)) {
            assertEquals(engine, old, tooOld(engine))
        }
        val built = File("../../../ui/vite.mobile.config.ts").readText()
        assertTrue("the page is built for another version", "'chrome$OLDEST_ENGINE'" in built)
    }
}
