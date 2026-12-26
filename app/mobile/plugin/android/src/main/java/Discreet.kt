// What the notifications and the widgets say with the lock on: no title and no text of a meeting or of a note. Nothing of
// Android here.
package app.khairan.phone

internal data class Said(val title: String, val body: String?) {
    companion object {
        /** `locked`: the words of a locked screen that hides what is sensitive, chosen in Rust, with no name in them. */
        fun of(lock: Boolean, title: String, locked: String, body: String) =
            if (lock) Said(locked.ifEmpty { "Khairan" }, null) else Said(title, body)
    }
}

/** The hours and the counts stay. */
internal fun Glance.hidden(): Glance {
    val meeting = word("meeting")
    return copy(
        hidden = true,
        live = live?.copy(title = meeting),
        meetings = meetings.map { it.copy(title = meeting, place = null) },
        actions = actions.map { it.copy(text = "") },
        notes = notes.map { it.copy(title = word("note"), line = "") },
    )
}
