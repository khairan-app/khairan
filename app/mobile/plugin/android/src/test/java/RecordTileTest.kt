package app.khairan.phone

import org.junit.Assert.assertEquals
import org.junit.Test

class RecordTileTest {
    /** `before` shows a sheet and records nothing; `start`, which records, is the watch's alone. */
    @Test
    fun aTouchAsksForTheSheetBeforeARecordingAndNothingElse() {
        for (android in listOf(29, 33, 34, 37)) assertEquals("before", tileTouch(android).open)
    }

    /** Android 14 refuses an `Intent` there; before it, there is nothing else. */
    @Test
    fun thePanelClosesOnWhatThisAndroidTakes() {
        for ((android, pending) in listOf(29 to false, 33 to false, 34 to true, 37 to true)) assertEquals("$android", pending, tileTouch(android).pending)
    }
}
