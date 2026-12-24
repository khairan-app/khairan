// Light, dark, or as the system says: `prefers-color-scheme` in the page follows the theme.
package app.khairan.phone

import androidx.appcompat.app.AppCompatDelegate

object Appearance {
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
