// The page, the engine that draws it (Android System WebView), and the size of the system's text, which it follows by itself
// (`textScale`): Android would only enlarge a part of it.
package app.khairan.phone

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ComponentCallbacks
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.view.View
import android.webkit.WebView
import androidx.appcompat.app.AlertDialog
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

object Page {
    /** Between the system's bars and above the keyboard, instead of behind them (`knowsItsRoom`). */
    internal var apart = false
        private set

    private var asked = false

    fun made(activity: Activity, page: WebView) {
        page.settings.textZoom = 100
        // The page says by itself what has the focus. Android would give it to the first button too, each time the last gesture was not
        // a touch (a key, a mouse), and sometimes after the page: the note asked for by a widget then lost its keyboard.
        page.settings.setNeedInitialFocus(false)
        Left.given(page)
        val engine = WebView.getCurrentWebViewPackage()
        apart = !knowsItsRoom(Build.VERSION.SDK_INT, engine?.versionName)
        if (apart) standApart(activity)
        if (engine != null && tooOld(engine.versionName)) askForNewer(activity, engine)
        ScreenShape.follow(activity, page)
        var scale = activity.resources.configuration.fontScale
        // Also changed from the quick settings, over the app: the page is told (`system.svelte.ts`).
        activity.registerComponentCallbacks(object : ComponentCallbacks {
            override fun onConfigurationChanged(config: Configuration) {
                Appearance.afterChange(activity)
                ScreenShape.hold(activity)
                if (config.fontScale == scale) return
                scale = config.fontScale
                page.post { page.evaluateJavascript("window.dispatchEvent(new Event('textsizechange'))", null) }
            }

            @Deprecated("Android no longer calls it")
            override fun onLowMemory() = Unit
        })
    }

    /** The keyboard then makes the page smaller, which it takes for one (`system.svelte.ts`). */
    private fun standApart(activity: Activity) {
        val room = activity.findViewById<View>(android.R.id.content)
        ViewCompat.setOnApplyWindowInsetsListener(room) { view, insets ->
            val taken = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
            view.setPadding(taken.left, taken.top, taken.right, taken.bottom)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.requestApplyInsets(room)
    }

    /** Once each time the app starts. */
    private fun askForNewer(activity: Activity, engine: PackageInfo) {
        if (asked) return
        asked = true
        val name = engine.applicationInfo?.loadLabel(activity.packageManager) ?: engine.packageName
        AlertDialog.Builder(activity)
            .setTitle(activity.getString(R.string.khairan_engine, name))
            .setMessage(R.string.khairan_engine_about)
            .setPositiveButton(R.string.khairan_engine_update) { _, _ ->
                for (store in listOf("market://details", "https://play.google.com/store/apps/details")) {
                    try {
                        activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("$store?id=${engine.packageName}")))
                        break
                    } catch (_: ActivityNotFoundException) {
                        // No store on this phone: its page on the web says what it is.
                    }
                }
            }
            .setNegativeButton(R.string.khairan_engine_later, null)
            .show()
    }
}
