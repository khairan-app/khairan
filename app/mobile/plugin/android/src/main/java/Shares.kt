// « Partager » to Khairan (#1459): what the intent holds is copied while it lasts, off the screen's thread, into a folder
// that no backup takes. Nothing is shown of it here: the app makes the note once it is unlocked (`shared.rs`).
package app.khairan.phone

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.Parcelable
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import android.widget.Toast
import java.io.File
import java.util.concurrent.Executors

object Shares {
    /** Told once a share is whole, or the phone unlocked: the app looks. */
    var news: (() -> Unit)? = null

    /** Characters of text taken: the app keeps a mebibyte, and says so. */
    private const val MOST_TEXT = 2_000_000

    /** How long another app may take to give one file. */
    private const val PATIENCE_MS = 60_000L

    /** One share after the other, in the order they came. */
    private val aside = Executors.newSingleThreadExecutor()

    fun folder(context: Context) = File(context.noBackupFilesDir, "shares").apply { mkdirs() }

    /** Takes what `intent` shares, once: it then says nothing more. Another app may send anything here. */
    fun take(context: Context, intent: Intent) {
        val many = intent.action == Intent.ACTION_SEND_MULTIPLE
        if (!many && intent.action != Intent.ACTION_SEND) return
        // Opened again from the recent apps, the screen comes with what opened it the first time.
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        val asked = runCatching { read(intent, many) }.getOrNull()
        intent.action = Intent.ACTION_MAIN
        if (asked == null) return
        val app = context.applicationContext
        val now = System.currentTimeMillis()
        aside.execute { write(app, asked, now) }
    }

    private class Asked(val title: String, val text: String, val streams: List<Uri>, val more: Int, val type: String?)

    @Suppress("DEPRECATION")
    private fun read(intent: Intent, many: Boolean): Asked? {
        val streams = if (many) {
            intent.getParcelableArrayListExtra<Parcelable>(Intent.EXTRA_STREAM)?.filterIsInstance<Uri>().orEmpty()
        } else {
            listOfNotNull(intent.getParcelableExtra<Parcelable>(Intent.EXTRA_STREAM) as? Uri)
        }
        val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.take(MOST_TEXT)?.toString().orEmpty()
        if (text.isBlank() && streams.isEmpty()) return null
        // A browser says its page's title there; with files alone, some apps only say how many.
        val title = if (text.isBlank()) "" else intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT)?.take(1000)?.toString().orEmpty()
        return Asked(title, text, streams.take(MOST_THINGS), (streams.size - MOST_THINGS).coerceAtLeast(0), intent.type)
    }

    private fun write(context: Context, asked: Asked, now: Long) {
        var share: SharedFolder? = null
        try {
            val writing = SharedFolder.begin(folder(context), now).also { share = it }
            asked.streams.forEachIndexed { number, uri -> copy(context, writing, number, uri, asked.type) }
            writing.end(asked.title, asked.text, true, asked.more)
            news?.invoke()
        } catch (e: Exception) {
            share?.drop()
            // Not even the list could be written: said here, or what was shared would be lost without a word.
            val word = if (noRoom(e)) R.string.khairan_share_no_room else R.string.khairan_share_failed
            Handler(Looper.getMainLooper()).post { Toast.makeText(context, word, Toast.LENGTH_LONG).show() }
        }
    }

    private fun copy(context: Context, share: SharedFolder, number: Int, uri: Uri, type: String?) {
        val system = context.contentResolver
        val owner = uri.authority?.let { context.packageManager.resolveContentProvider(it.substringAfterLast('@'), 0)?.packageName }
        if (!mayRead(uri.scheme, uri.authority, owner, context.packageName)) return share.keep(sharedName(uri.lastPathSegment, null), "unreadable")
        val said = runCatching {
            system.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
        }.getOrNull()
        val mime = runCatching { system.getType(uri) }.getOrNull() ?: type
        val name = sharedName(said ?: uri.lastPathSegment, mime?.let { MimeTypeMap.getSingleton().getExtensionFromMimeType(it) })
        val why = copyBounded({ system.openInputStream(uri) }, File(share.of(number), name), mostBytes(name), PATIENCE_MS)
        share.keep(name, why)
    }
}
