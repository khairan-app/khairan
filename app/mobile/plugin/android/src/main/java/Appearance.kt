// Light, dark, or as the system says: `prefers-color-scheme` in the page follows the theme.
package app.khairan.phone

import android.app.Activity
import android.content.res.Configuration
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.view.WindowCompat

object Appearance {
    private var isLight = false

    /** The clock and the icons at the top, light over a page that is dark there; otherwise as the theme wants them. */
    fun lightClock(activity: Activity, on: Boolean) {
        isLight = on
        val night = activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        WindowCompat.getInsetsController(activity.window, activity.window.decorView).isAppearanceLightStatusBars = !on && !night
    }

    /** The activity gives the clock the theme's colour again at each change of the system (`MainActivity`). */
    fun afterChange(activity: Activity) {
        if (isLight) activity.window.decorView.post { lightClock(activity, isLight) }
    }

    fun apply(mode: String) {
        AppCompatDelegate.setDefaultNightMode(
            when (mode) {
                "light" -> AppCompatDelegate.MODE_NIGHT_NO
                "dark" -> AppCompatDelegate.MODE_NIGHT_YES
                else -> AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM
            },
        )
    }
}
