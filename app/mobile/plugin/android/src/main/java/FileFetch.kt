// Large files, downloaded by Android itself: it goes on with the app closed, and takes up what a cut network left.
package app.khairan.phone

import android.app.DownloadManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Handler
import android.os.HandlerThread
import java.io.File

/** Where a download is, in bytes. [waits]: for a network it may use; [retries]: the server did not answer, and is asked again later. */
class Fetching(val done: Long, val total: Long, val waits: Boolean, val retries: Boolean)

class FileFetch(private val context: Context) {
    private val system = context.getSystemService(DownloadManager::class.java)
    private val folder = File(context.getExternalFilesDir(null) ?: context.filesDir, "fetch")
    private val thread by lazy { Handler(HandlerThread("khairan-fetch").apply { start() }.looper) }

    private class Task(val id: Long, val status: Int, val reason: Int, val done: Long, val total: Long)

    /** The one that ends at [to], even from another start of the app. */
    private fun find(to: File): Task? = system.query(DownloadManager.Query().setFilterById(choices().getLong(id(to), -1)))?.use { rows ->
        fun number(name: String) = rows.getLong(rows.getColumnIndexOrThrow(name))
        if (!rows.moveToNext()) return null
        Task(
            number(DownloadManager.COLUMN_ID),
            number(DownloadManager.COLUMN_STATUS).toInt(),
            number(DownloadManager.COLUMN_REASON).toInt(),
            number(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR),
            number(DownloadManager.COLUMN_TOTAL_SIZE_BYTES),
        )
    }

    private fun id(to: File) = "id ${to.name}"

    private fun start(url: String, to: File, cellular: Boolean) {
        folder.mkdirs()
        // What a download that was given up left: Android would write next to it, under another name.
        to.delete()
        val asked = DownloadManager.Request(Uri.parse(url))
            .setTitle(context.getString(R.string.khairan_fetch))
            .setDestinationUri(Uri.fromFile(to))
            .setAllowedOverMetered(cellular)
            .setAllowedOverRoaming(false)
            .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE)
        choices().edit().putLong(id(to), system.enqueue(asked)).putBoolean(to.name, cellular).commit()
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
                val network = hasNetwork(to)
                val retries = network && task.status == DownloadManager.STATUS_PAUSED && task.reason == DownloadManager.PAUSED_WAITING_TO_RETRY
                // With a network, one that has not begun is about to.
                val goes = task.status == DownloadManager.STATUS_RUNNING || network && task.status == DownloadManager.STATUS_PENDING
                progress(Fetching(task.done, maxOf(0, task.total), !goes && !retries, retries))
                thread.postDelayed({ follow(to, progress, done) }, 500)
            }
        }
    }

    /** Whether the phone is on a network that the download of [to] may use, as [start] asked. */
    private fun hasNetwork(to: File): Boolean {
        val system = context.getSystemService(ConnectivityManager::class.java)
        val network = system.getNetworkCapabilities(system.activeNetwork) ?: return false
        return network.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_ROAMING) &&
            (choices().getBoolean(to.name, false) || network.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED))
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
