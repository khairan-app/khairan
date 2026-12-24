// Large files, downloaded by Android itself: it goes on with the app closed, and takes up what a cut network left.
package app.khairan.phone

import android.app.DownloadManager
import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.HandlerThread
import java.io.File

/** Where a download is, in bytes. [waits]: for a network it may use. */
class Fetching(val done: Long, val total: Long, val waits: Boolean)

class FileFetch(private val context: Context) {
    private val system = context.getSystemService(DownloadManager::class.java)
    private val folder = File(context.getExternalFilesDir(null) ?: context.filesDir, "fetch")
    private val thread by lazy { Handler(HandlerThread("khairan-fetch").apply { start() }.looper) }

    private class Task(val id: Long, val status: Int, val reason: Int, val done: Long, val total: Long)

    /** The one that ends at [to], even from another start of the app. */
    private fun find(to: File): Task? = system.query(DownloadManager.Query())?.use { rows ->
        fun text(name: String) = rows.getString(rows.getColumnIndexOrThrow(name))
        fun number(name: String) = rows.getLong(rows.getColumnIndexOrThrow(name))
        while (rows.moveToNext()) {
            if (text(DownloadManager.COLUMN_TITLE) != title(to)) continue
            return Task(
                number(DownloadManager.COLUMN_ID),
                number(DownloadManager.COLUMN_STATUS).toInt(),
                number(DownloadManager.COLUMN_REASON).toInt(),
                number(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR),
                number(DownloadManager.COLUMN_TOTAL_SIZE_BYTES),
            )
        }
        null
    }

    private fun title(to: File) = "Khairan · ${to.name}"

    private fun start(url: String, to: File, cellular: Boolean) {
        folder.mkdirs()
        // What a download that was given up left: Android would write next to it, under another name.
        to.delete()
        val asked = DownloadManager.Request(Uri.parse(url))
            .setTitle(title(to))
            .setDestinationUri(Uri.fromFile(to))
            .setAllowedOverMetered(cellular)
            .setAllowedOverRoaming(false)
            .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE)
        system.enqueue(asked)
        choices().edit().putBoolean(to.name, cellular).apply()
    }

    private fun choices() = context.getSharedPreferences("fetch", Context.MODE_PRIVATE)

    fun fetch(url: String, path: String, cellular: Boolean, progress: (Fetching) -> Unit, done: (Result<String>) -> Unit) {
        val to = File(folder, File(path).name)
        thread.post {
            runCatching {
                val there = find(to)
                val chosen = choices().getBoolean(to.name, cellular)
                if (there == null || there.status == DownloadManager.STATUS_FAILED || (chosen != cellular && there.status != DownloadManager.STATUS_SUCCESSFUL)) {
                    there?.let { system.remove(it.id) }
                    start(url, to, cellular)
                }
                follow(to, progress, done)
            }.onFailure { done(Result.failure(it)) }
        }
    }

    private fun follow(to: File, progress: (Fetching) -> Unit, done: (Result<String>) -> Unit) {
        val task = runCatching { find(to) }.getOrNull() ?: return done(Result.failure(Exception("stopped")))
        when (task.status) {
            DownloadManager.STATUS_SUCCESSFUL -> done(if (to.isFile) Result.success(to.path) else Result.failure(Exception("the file is gone")))
            DownloadManager.STATUS_FAILED -> done(Result.failure(Exception("Android gave up (${task.reason})")))
            else -> {
                progress(Fetching(task.done, maxOf(0, task.total), task.status != DownloadManager.STATUS_RUNNING))
                thread.postDelayed({ follow(to, progress, done) }, 500)
            }
        }
    }

    /** Also once the file is used: it is Android's until it is given back. */
    fun stop(path: String) {
        val to = File(folder, File(path).name)
        thread.post {
            runCatching { find(to)?.let { system.remove(it.id) } }
            to.delete()
        }
    }
}
