package app.khairan.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DiscreetTest {
    @Test
    fun aNotificationWithTheLockOnSaysOnlyTheWordsOfALockedScreen() {
        val said = Said.of(true, "Point Cygne dans {n} min", "Réunion dans {n} min", "10:00, salle Lilas")
        assertEquals(Said("Réunion dans {n} min", null), said)
    }

    @Test
    fun withoutWordsOfItsOwnItSaysTheNameOfTheApp() {
        assertEquals(Said("Khairan", null), Said.of(true, "Point Cygne", "", "Trois actions"))
    }

    @Test
    fun withoutTheLockItSaysAll() {
        assertEquals(Said("Point Cygne", "Trois actions"), Said.of(false, "Point Cygne", "Compte rendu prêt", "Trois actions"))
    }

    private val glance = Glance(
        lang = "fr", theme = "auto", live = Glance.Live("Point Cygne", false, 10, 100, 200),
        meetings = listOf(Glance.Meeting("k", 100, 200, "Point Cygne", "Salle Lilas", "Zoom")), until = 1_000, calendar = "granted",
        actions = listOf(Glance.Action(7, "Relire le plan", "2026-01-02", null)), open = 1, due = mapOf("2026-01-02" to 1),
        notes = listOf(Glance.Note(3, "Idées Cygne", "Un essai", 50, 60)), words = mapOf("meeting" to "Réunion", "note" to "Note"), tickedStays = 300,
    )

    @Test
    fun theWidgetsWithTheLockOnHoldNoTitleAndNoText() {
        val hidden = glance.hidden()
        assertEquals("Réunion", hidden.live?.title)
        assertEquals("Réunion", hidden.meetings.single().title)
        assertNull(hidden.meetings.single().place)
        // What is recorded where stays: a phone does not offer to record a call.
        assertEquals("Zoom", hidden.meetings.single().call)
        assertEquals("", hidden.actions.single().text)
        assertEquals("Note" to "", hidden.notes.single().title to hidden.notes.single().line)
        assertEquals(1, hidden.open)
        assertEquals(true, hidden.hidden)
    }
}
