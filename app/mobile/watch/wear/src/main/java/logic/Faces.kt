// What the watch faces and the tiles show, one after the other: the system draws it with the app stopped. Never anything of a
// confidential meeting, not even that there is one: a watch face is seen by everybody. The Swift twin is `Faces.swift`.
package app.khairan.wrist

/** Between [from] and [to], in seconds, [meeting] is the one to show; `null`: none. */
data class Moment(val from: Long, val to: Long, val meeting: Coming?)

object Faces {
    /** The next 24 hours, a minute at a time only in the hour before a meeting. */
    fun moments(state: State, now: Long): List<Moment> {
        val all = state.copy(meetings = state.meetings?.filterNot { it.secret })
        val moments = mutableListOf<Moment>()
        var at = now
        while (moments.size < MOST) {
            val meeting = all.announced(at)
            if (meeting == null) {
                moments += Moment(at, Long.MAX_VALUE, null)
                break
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

    /** The recording a face may tell of. */
    fun run(run: Run?): Run? = run?.takeUnless { it.secret }

    /** Asked again only when this changes. */
    fun of(state: State, run: Run?): List<Any?> =
        listOf(state.lang, state.mic, state.meetings, state.actions, state.open, run(run)?.let { it.title to (it.paused != null) })

    private const val MOST = 100
}
