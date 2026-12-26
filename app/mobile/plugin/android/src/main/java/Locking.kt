// When the lock asks for a face, a fingerprint or the code: nothing of Android here, so the rule is tested without it.
package app.khairan.phone

/** Longest the app may stay out of sight and come back without a question. */
internal const val AWAY_MS = 60_000L

/** `locked`: nothing of the app is to be seen until the question is answered. Times are in milliseconds since the phone started. */
internal class Locking(var locked: Boolean) {
    private var since: Long? = null
    private var asking = false
    private var refused = false

    /** A question cancelled waits for the button, or for another visit. */
    val mayAsk get() = locked && !asking && !refused

    fun asks() {
        asking = true
    }

    fun answered(yes: Boolean) {
        asking = false
        refused = !yes
        if (!yes) return
        locked = false
        since = null
    }

    /** The question went with its screen, unanswered. */
    fun lost() {
        asking = false
    }

    fun left(now: Long) {
        if (since == null) since = now
        // The system's own screen for the code takes the app out of sight too.
        if (!asking) refused = false
    }

    fun back(now: Long, on: Boolean) {
        val left = since ?: return
        since = null
        if (!on || now - left <= AWAY_MS) return
        locked = true
        refused = false
    }

    /** Locked, or about to be as soon as the app is back. */
    fun shut(now: Long, on: Boolean) = locked || on && since?.let { now - it > AWAY_MS } == true

    /** The user closed the app: the next opening is a start, though the process may live on. */
    fun closed(on: Boolean) {
        if (!on) return
        locked = true
        since = null
        asking = false
        refused = false
    }
}
