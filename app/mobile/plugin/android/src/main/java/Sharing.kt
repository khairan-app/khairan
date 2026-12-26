// The system's share sheet and viewers, on what the user chose.
package app.khairan.phone

import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import java.util.UUID

object Sharing {
    /**
     * What Android carries from one app to another holds a megabyte in all, two bytes a letter, and this text
     * travels twice in the share sheet. A longer one goes as a file.
     */
    private const val LONGEST = 100_000

    fun text(context: Context, title: String, text: String): Intent {
        if (text.length > LONGEST) return file(context, written(context, title, text), title)
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, title).putExtra(Intent.EXTRA_TEXT, text)
        return Intent.createChooser(send, title)
    }

    /** Another app reads this one file, once the user chose it. */
    fun file(context: Context, file: File, title: String = file.name): Intent {
        val uri = uri(context, file)
        val send = Intent(Intent.ACTION_SEND).setType(type(file)).putExtra(Intent.EXTRA_SUBJECT, title).putExtra(Intent.EXTRA_STREAM, uri)
        send.clipData = ClipData.newRawUri(file.name, uri)
        send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return Intent.createChooser(send, title)
    }

    /** Another app reads these files, once the user chose it. */
    fun files(context: Context, files: List<File>): Intent {
        val one = files.singleOrNull()
        if (one != null) return file(context, one)
        val uris = ArrayList(files.map { uri(context, it) })
        val send = Intent(Intent.ACTION_SEND_MULTIPLE).setType(type(files.first())).putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
        send.clipData = ClipData.newRawUri(files.first().name, uris.first()).also { clip -> uris.drop(1).forEach { clip.addItem(ClipData.Item(it)) } }
        send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return Intent.createChooser(send, files.first().name)
    }

    /** Another app reads this one file, for as long as it shows it. */
    fun view(activity: Activity, path: String): Intent {
        val file = File(path)
        return Intent(Intent.ACTION_VIEW).setDataAndType(uri(activity, file), type(file)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }

    /** The system's window that asks where to save a file. */
    fun save(file: File): Intent =
        Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type(file)).putExtra(Intent.EXTRA_TITLE, file.name)

    fun copy(context: Context, file: File, to: Uri) {
        val place = context.contentResolver.openOutputStream(to, "w") ?: throw IOException("the place chosen cannot be written")
        place.use { out -> file.inputStream().use { it.copyTo(out) } }
    }

    /** The files written to be shared before this start: no app reads them any more. */
    fun forget(context: Context) {
        folder(context).deleteRecursively()
    }

    private fun folder(context: Context) = File(context.cacheDir, "shared")

    private fun written(context: Context, title: String, text: String): File {
        val name = title.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), " ").trim().trim('.').take(80).ifEmpty { "Khairan" }
        val dir = File(folder(context), UUID.randomUUID().toString())
        if (!dir.mkdirs()) throw IOException("no folder for the file to share")
        return File(dir, "$name.md").also { it.writeText(text) }
    }

    private fun uri(context: Context, file: File): Uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)

    private fun type(file: File) = when (val extension = file.extension.lowercase()) {
        "md" -> "text/markdown"
        else -> MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension) ?: "application/octet-stream"
    }
}
