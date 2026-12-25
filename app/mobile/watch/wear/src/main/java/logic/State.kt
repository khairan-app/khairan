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
) {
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
                Live(it.getString("title"), it.getBoolean("secret"), it.getBoolean("paused"), it.text("interrupted"), it.getLong("recorded"), it.getLong("since"), it.getBoolean("aside"))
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
        )

        private fun toDo(o: JSONObject) = ToDo(o.getLong("id"), o.getString("text"), o.text("due"))

        private fun JSONObject.part(name: String): JSONObject? = if (isNull(name)) null else getJSONObject(name)
    }
}
