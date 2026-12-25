// The page and the size of the system's text, which it follows by itself (`textScale`): Android would only enlarge a part of it.
package app.khairan.phone

import android.app.Activity
import android.content.ComponentCallbacks
import android.content.res.Configuration
import android.webkit.WebView

object Page {
    fun made(activity: Activity, page: WebView) {
        page.settings.textZoom = 100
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
}
