// The recordings on the watch: written as they come, sent in pieces, erased once the phone says it has them. The Swift twin is
// `Store.swift`: same files, same tests.
package app.khairan.wrist

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.UUID
import java.util.concurrent.TimeUnit

/** From an opening of the microphone to a pause or to the end. */
data class Stretch(
    /** When it was opened, with the zone of the watch. */
    val day: String,
    /** Its first piece. */
    val piece: Int,
    /** Samples that come before the sound in what its pieces give. */
    val skip: Int,
    /** Samples of the sound; unknown while it goes on. */
    val samples: Int? = null,
)

data class Aside(val from: Double, val to: Double? = null)

/** What the phone is told of a recording (`docs/contracts.md` §12). */
data class Head(
    val id: String,
    val kind: String,
    val rev: Int = 1,
    val key: String? = null,
    val stretches: List<Stretch> = listOf(),
    val marks: List<Double> = listOf(),
    val asides: List<Aside> = listOf(),
    val seconds: Double = 0.0,
    val pieces: Int = 0,
    val lost: List<Int> = listOf(),
    val over: Boolean = false,
    val why: String? = null,
) {
    fun json(): JSONObject = JSONObject().put("v", 1).put("id", id).put("kind", kind).put("rev", rev).put("key", key ?: JSONObject.NULL)
        .put("stretches", JSONArray(stretches.map { JSONObject().put("day", it.day).put("piece", it.piece).put("skip", it.skip).put("samples", it.samples ?: JSONObject.NULL) }))
        .put("marks", JSONArray(marks)).put("asides", JSONArray(asides.map { JSONArray().put(it.from).put(it.to ?: JSONObject.NULL) }))
        .put("seconds", seconds).put("pieces", pieces).put("lost", JSONArray(lost)).put("over", over).put("why", why ?: JSONObject.NULL)

    companion object {
        fun read(o: JSONObject) = Head(
            o.getString("id"), o.getString("kind"), o.getInt("rev"), o.text("key"),
            o.getJSONArray("stretches").objects().map { Stretch(it.getString("day"), it.getInt("piece"), it.getInt("skip"), if (it.isNull("samples")) null else it.getInt("samples")) },
            o.getJSONArray("marks").let { a -> List(a.length()) { a.getDouble(it) } },
            o.getJSONArray("asides").let { a -> List(a.length()) { a.getJSONArray(it).let { two -> Aside(two.getDouble(0), if (two.isNull(1)) null else two.getDouble(1)) } } },
            o.getDouble("seconds"), o.getInt("pieces"), o.getJSONArray("lost").numbers(), o.getBoolean("over"), o.text("why"),
        )
    }
}

fun JSONObject.text(name: String): String? = if (isNull(name)) null else getString(name)

fun JSONArray.objects(): List<JSONObject> = List(length()) { getJSONObject(it) }

fun JSONArray.numbers(): List<Int> = List(length()) { getInt(it) }

/** What only the watch needs. */
data class Own(
    val title: String,
    val place: String? = null,
    /** The meeting became confidential: its title is gone from here. */
    val secret: Boolean = false,
    /** What stopped the sound, while it is in pause: `user`, `call`, `killed`. */
    val paused: String? = null,
)

data class Kept(val head: Head, val own: Own) {
    /** The phone may hear of it: of a question, only once its user sent it. */
    val isSaid get() = head.over || (head.kind != "question" && head.stretches.isNotEmpty())
}

data class Told(val id: String, val have: List<Int>, val all: Boolean, val secret: Boolean, val full: Boolean) {
    companion object {
        fun read(o: JSONObject) = Told(o.getString("id"), o.getJSONArray("have").numbers(), o.getBoolean("all"), o.getBoolean("secret"), o.getBoolean("full"))
    }
}

class Piece(val recording: String, val n: Int, val file: File)

/** [full]: the phone has no room for them. */
data class Waiting(val seconds: Double = 0.0, val notes: Int = 0, val questions: Int = 0, val full: Boolean = false) {
    val any get() = seconds > 0 || notes > 0 || questions > 0
}

/** Reads what is there. A recording that was going on has ended with the app: what it had is kept, in pause if that was
 * [lately], so that the user may go on. A question that they had not sent goes to nobody. */
class Store(val folder: File, lately: (File) -> Boolean = ::lately) {
    private val all = HashMap<String, Kept>()

    /** Something changed: what is shown, and what is left to send. */
    @Volatile
    var changed: () -> Unit = {}

    @Volatile
    private var full = false

    init {
        folder.mkdirs()
        for (dir in folder.listFiles().orEmpty()) {
            val kept = try {
                Kept(Head.read(JSONObject(File(dir, HEAD).readText())), own(JSONObject(File(dir, OWN).readText())))
            } catch (_: Exception) {
                continue
            }
            if (kept.head.kind == "question" && !kept.head.over) {
                dir.deleteRecursively()
                continue
            }
            all[kept.head.id] = if (kept.head.over) kept else mended(kept, dir, lately(File(dir, HEAD)))
        }
    }

    // What is there.

    val recordings: List<Kept>
        @Synchronized get() = all.values.sortedWith(compareBy({ it.head.stretches.firstOrNull()?.day ?: "" }, { it.head.id }))

    @Synchronized
    fun recording(id: String): Kept? = all[id]

    /** Seconds of the meetings that are over and not all sent; how many notes, and how many questions. */
    val waiting: Waiting
        get() {
            val over = recordings.map { it.head }.filter { it.over }
            return Waiting(over.filter { it.kind == "meeting" }.sumOf { it.seconds }, over.count { it.kind == "note" }, over.count { it.kind == "question" }, full)
        }

    private fun dir(id: String) = File(folder, id)

    fun part(id: String, n: Int) = File(dir(id), "$n.part")

    private fun file(id: String, n: Int) = File(dir(id), "$n.aac")

    /** The next piece the phone does not have, in order. */
    fun next(id: String, have: Set<Int>): Piece? {
        val head = recording(id)?.head ?: return null
        val n = (0 until head.pieces).firstOrNull { it !in have && it !in head.lost && file(id, it).exists() } ?: return null
        return Piece(id, n, file(id, n))
    }

    // What changes.

    fun begin(kind: String, key: String?, title: String, place: String?, id: String = UUID.randomUUID().toString()): String {
        val kept = Kept(Head(id, kind, key = key), Own(title, place))
        if (!dir(id).mkdirs()) throw IOException("no folder")
        save(kept)
        synchronized(this) { all[id] = kept }
        return id
    }

    /** Changes what the phone is told, and keeps it. */
    fun change(id: String, to: (Kept) -> Kept) {
        synchronized(this) {
            val before = all[id] ?: return
            var kept = to(before)
            if (kept == before) return
            if (kept.head != before.head) kept = kept.copy(head = kept.head.copy(rev = before.head.rev + 1))
            all[id] = kept
            save(kept)
        }
        changed()
    }

    fun head(id: String, to: (Head) -> Head) = change(id) { it.copy(head = to(it.head)) }

    fun own(id: String, to: (Own) -> Own) = change(id) { it.copy(own = to(it.own)) }

    /** A piece is whole: it may leave. */
    fun finish(id: String, n: Int) {
        if (!part(id, n).renameTo(file(id, n))) throw IOException("a piece is not kept")
    }

    /** The phone said what it has: only now is it erased here. */
    fun told(told: Told) {
        if (full != told.full) {
            full = told.full
            changed()
        }
        val kept = recording(told.id) ?: return
        if (told.secret && !kept.own.secret) own(told.id) { it.copy(secret = true, title = "", place = null) }
        for (n in told.have) file(told.id, n).delete()
        if (told.all && kept.head.over) return forget(told.id)
        val gone = (0 until kept.head.pieces).filter { it !in told.have && it !in kept.head.lost && !file(told.id, it).exists() }
        if (gone.isNotEmpty()) head(told.id) { it.copy(lost = it.lost + gone) }
    }

    fun forget(id: String) {
        dir(id).deleteRecursively()
        synchronized(this) { all.remove(id) }
        changed()
    }

    // Files.

    private fun save(kept: Kept) {
        val own = JSONObject().put("title", kept.own.title).put("place", kept.own.place ?: JSONObject.NULL).put("secret", kept.own.secret).put("paused", kept.own.paused ?: JSONObject.NULL)
        write(File(dir(kept.head.id), OWN), own)
        write(File(dir(kept.head.id), HEAD), kept.head.json())
    }

    private fun write(file: File, what: JSONObject) = whole(file, what.toString().toByteArray())

    private fun own(o: JSONObject) = Own(o.getString("title"), o.text("place"), o.getBoolean("secret"), o.text("paused"))

    /** The app was stopped while it recorded: what it was writing becomes a piece, without the frame that was cut. */
    private fun mended(kept: Kept, dir: File, lately: Boolean): Kept {
        var head = kept.head
        val part = File(dir, "${head.pieces}.part")
        val whole = File(dir, "${head.pieces}.aac")
        // Finished, and the app was stopped before it could say so.
        if (whole.exists()) {
            head = head.copy(pieces = head.pieces + 1)
        } else if (part.exists()) {
            val bytes = part.readBytes()
            val good = wholeFrames(bytes)
            if (good.frames > 0) {
                whole(whole, bytes.copyOf(good.bytes))
                head = head.copy(pieces = head.pieces + 1)
            }
        }
        part.delete()
        val last = head.stretches.lastOrNull()
        if (last != null && last.samples == null) {
            // The pieces that are gone already were whole ones.
            val files = (last.piece until head.pieces).map { File(dir, "$it.aac") }
            val samples = files.sumOf { if (it.exists()) wholeFrames(it.readBytes()).frames else Recorder.PIECE_FRAMES } * FRAME - last.skip
            head = if (samples > 0) {
                head.copy(stretches = head.stretches.dropLast(1) + last.copy(samples = samples))
            } else {
                // Nothing of it was heard.
                files.forEach { it.delete() }
                head.copy(pieces = last.piece, stretches = head.stretches.dropLast(1))
            }
        }
        val seconds = head.stretches.sumOf { it.samples ?: 0 }.toDouble() / RATE
        head = head.copy(seconds = seconds, asides = head.asides.map { if (it.to == null) Aside(minOf(it.from, seconds), seconds) else it }, rev = head.rev + 1)
        val goesOn = lately && head.kind == "meeting" && head.stretches.isNotEmpty()
        if (!goesOn) head = head.copy(over = true, why = "killed")
        return Kept(head, kept.own.copy(paused = if (goesOn) kept.own.paused ?: "killed" else null)).also { save(it) }
    }

    companion object {
        private const val HEAD = "head.json"
        private const val OWN = "own.json"

        /** Ten minutes. */
        fun lately(file: File) = System.currentTimeMillis() - file.lastModified() < TimeUnit.MINUTES.toMillis(10)

        /** Written whole, or not at all, and on the disk when it returns. */
        fun whole(file: File, bytes: ByteArray) {
            val new = File(file.path + ".new")
            FileOutputStream(new).use {
                it.write(bytes)
                it.fd.sync()
            }
            if (!new.renameTo(file)) throw IOException("not written")
        }
    }
}
