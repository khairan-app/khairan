// Where the user was as they left the app, for the page that opens again there (`comeBack.svelte.ts`). The page is told that it is
// left half a second before the phone may close the app, and its engine writes what a page keeps later than that.
package app.khairan.phone

import android.annotation.SuppressLint
import android.content.Context
import android.webkit.JavascriptInterface
import android.webkit.WebView

/** `window.khairanLeft`. Called by the page, which waits for the answer, on a thread of the engine. */
internal class Left(context: Context) {
    private val kept = context.getSharedPreferences("left", Context.MODE_PRIVATE)

    @JavascriptInterface
    fun read(): String = kept.getString(KEY, null).orEmpty()

    /** Written once it returns. */
    @SuppressLint("ApplySharedPref")
    @JavascriptInterface
    fun keep(text: String) {
        kept.edit().putString(KEY, text).commit()
    }

    companion object {
        private const val KEY = "pages"

        /** Before the page is loaded: it reads it as it starts. */
        fun given(page: WebView) = page.addJavascriptInterface(Left(page.context.applicationContext), "khairanLeft")
    }
}
