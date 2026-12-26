// What the watch faces and the tiles show, one after the other: the system draws it with the app stopped. Never anything of a
// confidential meeting, not even that there is one: a watch face is seen by everybody. The Swift twin is `Faces.swift`.
package app.khairan.wrist

/** Between [from] and [to], in seconds, [meeting] is the one to show; `null`: none. */
data class Moment(val from: Long, val to: Long, val meeting: Coming?)

object Faces {
    /** All that is to come, a minute at a time only in the hour before a meeting. A meeting is announced from a day before it. */
    fun moments(state: State, now: Long): List<Moment> {
        val all = state.copy(meetings = state.meetings?.filterNot { it.secret })
        val moments = mutableListOf<Moment>()
        var at = now
        while (moments.size < MOST) {
            val meeting = all.announced(at)
            if (meeting == null) {
                // The first second the next one is announced at (`State.announced`).
                val from = all.meetings?.filter { it.end > at }?.minOfOrNull { it.start - 24 * 3_600 + 1 }
                moments += Moment(at, from ?: Long.MAX_VALUE, null)
                at = from ?: break
                continue
            }
            val left = meeting.start - at
            val to = when {
                left <= 0 -> meeting.end
                left > 3_600 -> meeting.start - 3_600
                else -> meeting.start - (left - 1) / 60 * 60
            }
            moments += Moment(at, to, meeting)
            at = to
        }
        return moments
    }

    /** Seconds until [moments], made at [now], are to be asked for again: when the last of them starts. `null`: nothing more is
     * known, and only the app can bring something new. */
    fun again(moments: List<Moment>, now: Long): Long? = moments.takeIf { it.size > 1 }?.let { it.last().from - now }

    /** The recording a face may tell of. */
    fun run(run: Run?): Run? = run?.takeUnless { it.secret }

    /** Asked again only when this changes. */
    fun of(state: State, run: Run?): List<Any?> =
        listOf(state.lang, state.mic, state.meetings, state.actions, state.open, run(run)?.let { it.title to (it.paused != null) })

    private const val MOST = 100
}
