// What is told when Android ends the app while it records, for its memory, its battery, or because the phone goes off. Nothing of
// the app is left to say it then: the words are kept beforehand, and told as soon as anything of Khairan runs again.
package app.khairan.phone

import android.content.Context
import android.text.format.DateFormat
import app.tauri.annotation.InvokeArg
import java.io.File
import java.util.Date

@InvokeArg
data class EndedArgs(var title: String = "", var body: String = "", var meeting: String = "")

internal object Ended {
    private var last: EndedArgs? = null

    private fun kept(context: Context) = context.getSharedPreferences("recording", Context.MODE_PRIVATE)

    /** The file the microphone fills: what it was last written to is when the recording stopped. */
    fun hears(context: Context, sound: String) = kept(context).edit().putString("sound", sound).apply()

    /** `null`: nothing is recorded any more. */
    fun keep(context: Context, words: EndedArgs?) {
        if (words == last) return
        last = words
        kept(context).edit().putString("title", words?.title).putString("body", words?.body).putString("meeting", words?.meeting).apply()
    }

    /** Once, and nothing records again by itself. */
    fun tell(context: Context) {
        if (RecordingService.running != null) return
        val kept = kept(context)
        val title = kept.getString("title", null) ?: return
        val (body, meeting) = kept.getString("body", "").orEmpty() to kept.getString("meeting", "").orEmpty()
        val at = File(kept.getString("sound", "").orEmpty()).lastModified().takeIf { it > 0 } ?: System.currentTimeMillis()
        kept.edit().clear().apply()
        // No name in these words: a locked screen says them too.
        val said = title.replace("{time}", DateFormat.getTimeFormat(context).format(Date(at)))
        Notices.tell(context, said, said, body, meeting, at = at)
    }
}
