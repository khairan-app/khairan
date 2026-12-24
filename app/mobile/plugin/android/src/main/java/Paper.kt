// A note on paper: the page the app wrote for it goes to Android's own print screen, which also
// saves it as a PDF. The web view that lays it out runs no script and loads nothing from outside.
package app.khairan.phone

import android.app.Activity
import android.content.Context
import android.print.PrintAttributes
import android.print.PrintManager
import android.util.Log
import android.webkit.WebView
import android.webkit.WebViewClient

class Paper(private val activity: Activity) {
    /** Kept until the print screen has read it all. */
    private var page: WebView? = null

    fun print(title: String, html: String, done: (Boolean) -> Unit) {
        val view = WebView(activity)
        page = view
        view.settings.javaScriptEnabled = false
        view.settings.blockNetworkLoads = true
        view.webViewClient = object : WebViewClient() {
            override fun onPageFinished(shown: WebView, url: String?) {
                shown.webViewClient = WebViewClient()
                done(
                    // Thrown here, it would close the app.
                    try {
                        val service = activity.getSystemService(Context.PRINT_SERVICE) as? PrintManager
                        val sheet = PrintAttributes.Builder().setMediaSize(PrintAttributes.MediaSize.ISO_A4).build()
                        service?.print(title, shown.createPrintDocumentAdapter(title), sheet) != null
                    } catch (e: Exception) {
                        Log.w("khairan", "the print screen did not open", e)
                        false
                    },
                )
            }
        }
        view.loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
    }
}
