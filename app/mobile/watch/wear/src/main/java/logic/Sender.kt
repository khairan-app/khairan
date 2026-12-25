// The way to the phone. Everything may be said twice: a link that drops in the middle is the usual case. The Swift twin is
// `Sender.swift`.
package app.khairan.wrist

import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.security.MessageDigest

/** The phone, whatever carries it there. Each call may take a while, and fails with an [IOException]. */
interface Link {
    /** It is beside the watch, now. Nothing leaves otherwise. */
    val near: Boolean

    fun ask(text: String): String

    /** Returns once the file has left. */
    fun send(file: File, text: String)
}

/** Sends what the phone does not have, in order, as long as it is near. One at a time. */
class Sender(private val store: Store, private val link: Link, private val app: String) {
    private var busy = false
    private var again = false

    /** Everything that can leave now has left when it returns, or the link dropped. Asked meanwhile, it looks again. */
    fun pass() {
        synchronized(this) {
            if (busy) {
                again = true
                return
            }
            busy = true
        }
        do {
            synchronized(this) { again = false }
            try {
                once()
            } catch (_: IOException) {
                // The next chance.
            }
            val goesOn = synchronized(this) { again.also { if (!it) busy = false } }
        } while (goesOn)
    }

    private fun once() {
        // What became confidential is known first, whatever is left to send.
        val told = HashMap<String, Told>()
        for (kept in store.recordings) if (kept.head.stretches.isNotEmpty() || kept.head.over) told[kept.head.id] = say(kept.head.id) ?: return
        for (kept in store.recordings) {
            val id = kept.head.id
            var now = told[id] ?: continue
            var failed = 0
            while (!now.full) {
                val piece = store.next(id, now.have.toSet()) ?: break
                if (!link.near) return
                val bytes = piece.file.readBytes()
                val sum = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
                link.send(piece.file, JSONObject().put("v", 1).put("id", id).put("n", piece.n).put("bytes", bytes.size).put("sum", sum).toString())
                now = say(id) ?: return
                // Lost or damaged on its way.
                failed = if (piece.n in now.have) 0 else failed + 1
                if (failed == TRIES) return
            }
        }
    }

    /** Says where the recording is, and takes in what the phone has of it. */
    private fun say(id: String): Told? {
        val head = store.recording(id)?.head ?: return null
        if (!link.near) return null
        val reply = link.ask(JSONObject().put("v", 1).put("app", app).put("ask", "head").put("head", head.json()).toString())
        val told = runCatching { Told.read(JSONObject(reply).getJSONObject("told")) }.getOrNull()?.takeIf { it.id == id } ?: return null
        store.told(told)
        return told
    }

    private companion object {
        /** Times a piece is sent in one go before the next chance. */
        const val TRIES = 3
    }
}
