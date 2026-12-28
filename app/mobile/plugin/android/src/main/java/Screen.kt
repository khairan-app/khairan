// The activity, and the page it shows.
package app.khairan.phone

import android.webkit.WebView

/** A screen made again has a page of its own, while a plugin of Tauri is made once, with the first of both. */
interface Screen {
    /** `null` while there is none, before it is made again. */
    val page: WebView?
}
