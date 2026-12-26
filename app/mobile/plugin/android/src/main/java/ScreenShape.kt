// The fold of the screen and the keyboard, which Android's web page is not told of, and which way up the app may be held.
package app.khairan.phone

import android.annotation.SuppressLint
import android.app.Activity
import android.content.pm.ActivityInfo
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import androidx.window.layout.WindowMetricsCalculator
import app.tauri.plugin.JSObject
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

object ScreenShape {
    private var fold: FoldingFeature? = null
    private var following: Job? = null

    /** From the thread of the screen, for the page this activity has just made. */
    fun follow(activity: Activity, page: WebView) {
        following?.cancel()
        following = CoroutineScope(Dispatchers.Main).launch {
            WindowInfoTracker.getOrCreate(activity).windowLayoutInfo(activity).collect { info ->
                val now = info.displayFeatures.filterIsInstance<FoldingFeature>().firstOrNull()
                if (now == fold) return@collect
                fold = now
                page.evaluateJavascript("window.dispatchEvent(new Event('shapechange'))", null)
            }
        }
        hold(activity)
    }

    /** In points of the page. */
    fun of(page: WebView): JSObject {
        val one = page.resources.displayMetrics.density.toDouble()
        val at = IntArray(2).also(page::getLocationInWindow)
        val folded = fold?.let {
            JSONObject()
                .put("x", (it.bounds.left - at[0]) / one)
                .put("y", (it.bounds.top - at[1]) / one)
                .put("width", it.bounds.width() / one)
                .put("height", it.bounds.height() / one)
                .put("half", it.state == FoldingFeature.State.HALF_OPENED)
        }
        val keyboard = ViewCompat.getRootWindowInsets(page)?.isVisible(WindowInsetsCompat.Type.ime()) == true
        // The clock and the camera are in the margins the page already has.
        return JSObject().put("fold", folded ?: JSONObject.NULL).put("taken", JSONArray()).put("keyboard", keyboard)
    }

    /**
     * An ordinary phone stays upright. A screen as wide as a tablet, or nearly as wide as it is high (a folding phone, open or
     * closed), is held as one likes. It is the screen that counts, not the part of it the app was given.
     */
    fun turns(width: Int, height: Int, density: Float): Boolean {
        val (short, long) = minOf(width, height) to maxOf(width, height)
        return short / density >= 600 || long < short * 1.7
    }

    @SuppressLint("SourceLockedOrientationActivity")
    fun hold(activity: Activity) {
        val screen = WindowMetricsCalculator.getOrCreate().computeMaximumWindowMetrics(activity).bounds
        val free = turns(screen.width(), screen.height(), activity.resources.displayMetrics.density)
        activity.requestedOrientation = if (free) ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED else ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
    }
}
