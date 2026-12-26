// What was touched while the phone was away, and is said when it is back. The Swift twin is `Asks.swift`.
package app.khairan.wrist

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.util.UUID

class Asks(private val file: File) {
    private val all = ArrayDeque<JSONObject>()

    init {
        try {
            all += JSONArray(file.readText()).objects()
        } catch (_: IOException) {
            // Nothing waits.
        } catch (_: JSONException) {
            file.delete()
        }
    }

    val first: JSONObject? @Synchronized get() = all.firstOrNull()

    /** The marks that wait: they are kept, whatever comes. */
    val marks: Int @Synchronized get() = all.count { it.getString("do") == "mark" }

    @Synchronized
    fun add(ask: JSONObject) {
        // Only the last word on an action counts.
        if (ask.getString("do") == "tick") all.removeAll { it.getString("do") == "tick" && it.getLong("action") == ask.getLong("action") }
        all += ask
        save()
    }

    @Synchronized
    fun done(ask: JSONObject) {
        if (all.removeAll { it.getString("id") == ask.getString("id") }) save()
    }

    /** What was ticked, or no longer, and the phone does not know. */
    @Synchronized
    fun ticks(): Map<Long, Boolean> = all.filter { it.getString("do") == "tick" }.associate { it.getLong("action") to it.getBoolean("done") }

    private fun save() = Store.whole(file, JSONArray(all).toString().toByteArray())

    companion object {
        fun make(what: String, vararg with: Pair<String, Any?>): JSONObject =
            JSONObject().put("id", UUID.randomUUID().toString()).put("do", what).also { o -> with.forEach { (name, value) -> o.put(name, value ?: JSONObject.NULL) } }
    }
}
