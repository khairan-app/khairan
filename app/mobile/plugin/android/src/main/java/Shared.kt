// What another app shares with Khairan (#1459), written as `app/mobile/src/shared.rs` reads it. Nothing of Android here, so
// that it is tested without it; the intent is read in `Shares.kt`.
package app.khairan.phone

import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.util.UUID
import java.util.concurrent.atomic.AtomicReference
import org.json.JSONArray
import org.json.JSONObject

/** Things one share holds at most: the rest is left out, and said. */
internal const val MOST_THINGS = 20

/** Bytes of a file's name that are kept. */
private const val NAME_BYTES = 200

/** A `content:` of another app, and nothing else: a `file:` or our own provider would hand an app what is Khairan's. `owner`: the
 * package of the provider, when the system says it. */
internal fun mayRead(scheme: String?, authority: String?, owner: String?, us: String): Boolean {
    if (scheme != "content" || authority == null) return false
    // « 0@authority » names a user of the phone, then the provider.
    val provider = authority.substringAfterLast('@')
    return owner != us && provider != us && !provider.startsWith("$us.")
}

/** The last part of what the other app calls it, fit to be a file's name. `extension`: what its type says, for a name without. */
internal fun sharedName(said: String?, extension: String?): String {
    val last = (said ?: "").substringAfterLast('/').substringAfterLast('\\')
    var name = last.filterNot { it.isISOControl() }.trim(' ', '.').ifEmpty { "fichier" }
    if (extension != null && !name.contains('.')) name = "$name.$extension"
    val dot = name.lastIndexOf('.')
    val end = if (dot > 0 && name.length - dot <= 10) name.substring(dot) else ""
    var stem = name.removeSuffix(end)
    while ((stem + end).toByteArray().size > NAME_BYTES) stem = stem.dropLast(1)
    return stem + end
}

/** A note's attachment holds 20 MB; what « Importer des notes » reads may be a whole archive. */
internal fun mostBytes(name: String): Long =
    if (name.substringAfterLast('.').lowercase() in listOf("md", "markdown", "txt", "zip")) 256L shl 20 else 20L shl 20

/** Copies what `open` gives into `to`, `most` bytes at most, in `patienceMs` at most. `null`, or why not: `too_big`, `no_room`,
 * `unreadable`. Another app's stream may fail or never end: it is read on a thread of its own, left behind if it does not answer. */
internal fun copyBounded(open: () -> InputStream?, to: File, most: Long, patienceMs: Long): String? {
    val why = AtomicReference<String?>("unreadable")
    val reading = AtomicReference<InputStream?>()
    val copy = Thread {
        try {
            open()?.use { from ->
                reading.set(from)
                FileOutputStream(to).use { out ->
                    val buffer = ByteArray(64 * 1024)
                    var written = 0L
                    while (true) {
                        val read = from.read(buffer)
                        if (read < 0) break
                        written += read
                        if (written > most) return@use why.set("too_big")
                        out.write(buffer, 0, read)
                    }
                    why.set(null)
                }
            }
        } catch (e: Throwable) {
            why.set(if (noRoom(e)) "no_room" else "unreadable")
        }
    }
    copy.isDaemon = true
    copy.start()
    copy.join(patienceMs)
    val result = if (copy.isAlive) "unreadable" else why.get()
    if (copy.isAlive) {
        runCatching { reading.get()?.close() }
        copy.interrupt()
    }
    if (result != null) to.delete()
    return result
}

internal fun noRoom(e: Throwable) = e.message?.contains("ENOSPC") == true

/** One share being written: a folder whose name ends in `.part` until [end]. */
internal class SharedFolder private constructor(val folder: File) {
    private val items = JSONArray()

    /** Where the file `number` goes. */
    fun of(number: Int) = File(folder, "$number").apply { mkdirs() }

    /** The next thing: copied as [of] its number, or not, for `why`. */
    fun keep(name: String, why: String?) {
        val item = JSONObject().put("name", name)
        if (why == null) item.put("file", "${items.length()}/$name") else item.put("error", why)
        items.put(item)
    }

    /** Whole: renamed, and the app may take it. */
    fun end(title: String, text: String, show: Boolean, more: Int): File {
        val json = JSONObject().put("title", title).put("text", text).put("show", show).put("items", items).put("more", more)
        File(folder, "share.json").writeText(json.toString())
        val whole = File(folder.parentFile, folder.name.removeSuffix(".part"))
        check(folder.renameTo(whole))
        return whole
    }

    fun drop() {
        folder.deleteRecursively()
    }

    companion object {
        /** `now`: milliseconds, so that shares are taken in the order they came. */
        fun begin(root: File, now: Long) =
            SharedFolder(File(root, "$now-${UUID.randomUUID()}.part").apply { check(mkdirs()) })
    }
}
