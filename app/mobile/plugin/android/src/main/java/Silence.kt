// Android keeps the microphone silent for an app when another one has it, or when the user blocked it in the quick settings. It
// goes on giving sound then, all zeros.
package app.khairan.phone

/**
 * Whether a microphone kept silent is lost. `patience`: pieces of sound at the start of a recording, while the user may be
 * asked by Android to unblock it.
 */
internal class Silence(private val patience: Int) {
    private var silent = false
    private var pieces = 0

    /** What Android says of it. `true`: it is lost. */
    @Synchronized
    fun told(kept: Boolean): Boolean {
        silent = kept
        return isLost()
    }

    /** A piece of sound came. `true`: it is lost. */
    @Synchronized
    fun piece(): Boolean {
        if (pieces < patience) pieces++
        return isLost()
    }

    private fun isLost() = silent && pieces == patience
}
