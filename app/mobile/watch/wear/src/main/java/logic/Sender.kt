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

/** Sends what the phone does not have, in order, as long as it is near. One at a time. [answered]: what the phone said, each time. */
class Sender(private val store: Store, private val asks: Asks, private val link: Link, private val app: String, private val answered: (JSONObject) -> Unit = {}) {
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
        while (true) {
            val ask = asks.first ?: break
            if (does(ask) == null) return
            asks.done(ask)
        }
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

    /** Asks the phone to do something. The same ask may be sent again: the phone knows it by its id. `null`: no answer. One that the
     * phone does not know has an answer too: it is not said for ever. */
    fun does(ask: JSONObject): JSONObject? = said(JSONObject(ask.toString()).put("ask", "do"))

    fun hello(): Boolean = said(JSONObject().put("ask", "hello")) != null

    private fun said(what: JSONObject): JSONObject? {
        if (!link.near) return null
        val reply = link.ask(what.put("v", 1).put("app", app).toString())
        return runCatching { JSONObject(reply) }.getOrNull()?.takeIf { it.optInt("v") == 1 }?.also(answered)
    }

    /** Says where the recording is, and takes in what the phone has of it. `null`: no answer. */
    private fun say(id: String): Told? {
        val head = store.recording(id)?.head ?: return null
        val reply = said(JSONObject().put("ask", "head").put("head", head.json())) ?: return null
        // The app of the phone is older, and does not know what this is: it stays here, and the rest goes on.
        if (reply.optBoolean("unknown")) return Told(id, listOf(), all = false, secret = false, full = true)
        val told = runCatching { Told.read(reply.getJSONObject("told")) }.getOrNull()?.takeIf { it.id == id } ?: return null
        store.told(told)
        return told
    }

    private companion object {
        /** Times a piece is sent in one go before the next chance. */
        const val TRIES = 3
    }
}
