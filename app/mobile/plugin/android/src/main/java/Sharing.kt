// The system's share sheet and viewers, on what the user chose.
package app.khairan.phone

import android.app.Activity
import android.content.Intent
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import java.io.File

object Sharing {
    fun text(title: String, text: String): Intent {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, title).putExtra(Intent.EXTRA_TEXT, text)
        return Intent.createChooser(send, title)
    }

    /** Another app reads this one file, for as long as it shows it. */
    fun view(activity: Activity, path: String): Intent {
        val file = File(path)
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
        val type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "application/octet-stream"
        return Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
}
