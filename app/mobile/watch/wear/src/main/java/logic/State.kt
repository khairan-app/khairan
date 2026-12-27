// What the phone chose for the wrist (`docs/contracts.md` §12), as it was last told. The Swift twin is `State.swift`.
package app.khairan.wrist

import org.json.JSONException
import org.json.JSONObject

data class Coming(val key: String, val start: Long, val end: Long, val title: String, val place: String?, val call: String?) {
    /** Never recorded by the watch. */
    val secret get() = key.startsWith("secret:")
}

data class ToDo(val id: Long, val text: String, val due: String?)

/** What the phone's own microphone records. */
data class Live(
    /** The meeting, for what is asked about it. `null`: it is confidential, or the phone does not say. */
    val key: String?,
    val title: String,
    val secret: Boolean,
    val paused: Boolean,
    /** What took its microphone: `call`, `app`, `microphone`. */
    val interrupted: String?,
    /** Seconds recorded, for a clock that stands still. */
    val recorded: Long,
    /** When a recording without a pause would have started, for one that runs. */
    val since: Long,
    val aside: Boolean,
)

data class Report(val title: String, val minutes: Int, val project: String?, val brief: String, val actions: List<ToDo>)

/** The computer whose AI answers what is asked about the phone's recording. */
data class Answerer(
    /** Its name. */
    val by: String,
    /** It is within reach of the phone: a question goes at once. */
    val near: Boolean,
    /** The user was told on the phone which AI reads what is asked, and agreed. No question leaves before. */
    val agreed: Boolean,
)

/** A question put from the wrist, and what became of it. */
data class Asked(
    /** Given here. */
    val id: String,
    /** The meeting it is about. */
    val key: String,
    /** `null` until the phone wrote it. */
    val text: String?,
    /** `writes`, `waits`, `runs`; then `done`, `none` or `nothing`: no answer, nothing was heard. */
    val state: String,
    /** The answer, or why there is none. */
    val answer: String?,
    /** The phone has more of it. */
    val more: Boolean,
    /** The second of the meeting it rests on. */
    val at: Long?,
    /** Who spoke then. */
    val who: String?,
) {
    /** Nothing more comes. */
    val over get() = state == "done" || state == "none" || state == "nothing"
}

data class State(
    val rev: Long = 0,
    /** Empty: the phone never said. */
    val lang: String = "",
    /** The watch may use its own microphone. */
    val mic: Boolean = true,
    /** « Prévenez les personnes présentes », by the phone's setting. */
    val warn: Boolean = true,
    val live: Live? = null,
    /** `null`: not shown on the wrist, by the phone's setting. */
    val meetings: List<Coming>? = listOf(),
    val until: Long = 0,
    /** `null`: not shown on the wrist. */
    val actions: List<ToDo>? = listOf(),
    val open: Int = 0,
    val report: Report? = null,
    /** The recordings of this watch whose meeting is confidential. */
    val secret: List<String> = listOf(),
    /** `null`: nothing may be asked about what the phone records, or it does not know how. */
    val ask: Answerer? = null,
    /** The last questions put from this wrist, the last one first. */
    val asked: List<Asked> = listOf(),
) {
    /** The meeting that a question would be about. */
    val askable: String? get() = if (ask == null) null else live?.key

    /** The meeting that « Enregistrer » would record: around the user, under way or in less than an hour. */
    fun next(now: Long): Coming? = meetings?.firstOrNull { it.call == null && it.end > now && it.start - now < 3_600 }

    /** The one a watch face announces: the next of the day to come, whatever it is. */
    fun announced(now: Long): Coming? = meetings?.firstOrNull { it.end > now && it.start - now < 24 * 3_600 }

    companion object {
        /** `null`: not something this version understands. */
        fun read(text: String): State? = try {
            of(JSONObject(text))
        } catch (_: JSONException) {
            null
        }

        fun of(o: JSONObject) = State(
            o.getLong("rev"),
            o.getString("lang"),
            o.getBoolean("mic"),
            o.getBoolean("warn"),
            o.part("live")?.let {
                Live(it.text("key"), it.getString("title"), it.getBoolean("secret"), it.getBoolean("paused"), it.text("interrupted"), it.getLong("recorded"), it.getLong("since"), it.getBoolean("aside"))
            },
            o.optJSONArray("meetings")?.objects()?.map {
                Coming(it.getString("key"), it.getLong("start"), it.getLong("end"), it.getString("title"), it.text("place"), it.text("call"))
            },
            o.getLong("until"),
            o.optJSONArray("actions")?.objects()?.map(::toDo),
            o.getInt("open"),
            o.part("report")?.let {
                Report(it.getString("title"), it.getInt("minutes"), it.text("project"), it.getString("brief"), it.getJSONArray("actions").objects().map(::toDo))
            },
            o.optJSONArray("secret")?.let { all -> List(all.length()) { all.getString(it) } }.orEmpty(),
            o.part("ask")?.let { Answerer(it.getString("by"), it.getBoolean("near"), it.getBoolean("agreed")) },
            o.optJSONArray("asked")?.objects()?.map {
                Asked(it.getString("id"), it.getString("key"), it.text("text"), it.getString("state"), it.text("answer"), it.getBoolean("more"), if (it.isNull("at")) null else it.getLong("at"), it.text("who"))
            }.orEmpty(),
        )

        private fun toDo(o: JSONObject) = ToDo(o.getLong("id"), o.getString("text"), o.text("due"))

        private fun JSONObject.part(name: String): JSONObject? = if (isNull(name)) null else getJSONObject(name)
    }
}
