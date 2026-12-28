// Light, dark, or as the system says: `prefers-color-scheme` in the page follows the theme.
package app.khairan.phone

import android.app.Activity
import android.content.res.Configuration
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.view.WindowCompat

object Appearance {
    private var isLight = false
    private var buttonsAre = false

    /** The clock and the icons at the top, light over a page that is dark there, and the system's own `buttons` at the bottom;
     * otherwise as the theme wants them. */
    fun lightClock(activity: Activity, on: Boolean, buttons: Boolean) {
        isLight = on
        buttonsAre = buttons
        val night = activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        val bars = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
        bars.isAppearanceLightStatusBars = !on && !night
        bars.isAppearanceLightNavigationBars = !buttons && !night
    }

    /** The activity gives them the theme's colour again at each change of the system (`MainActivity`). */
    fun afterChange(activity: Activity) {
        if (isLight) activity.window.decorView.post { lightClock(activity, isLight, buttonsAre) }
    }

    /** The manifest says that the activity takes such a change itself: the views are then told by nobody when it comes from here
     * and not from the phone, and the page keeps its colours. */
    fun apply(activity: Activity, mode: String) {
        AppCompatDelegate.setDefaultNightMode(
            when (mode) {
                "light" -> AppCompatDelegate.MODE_NIGHT_NO
                "dark" -> AppCompatDelegate.MODE_NIGHT_YES
                else -> AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM
            },
        )
        activity.window.decorView.dispatchConfigurationChanged(activity.resources.configuration)
        lightClock(activity, isLight, buttonsAre)
    }
}
