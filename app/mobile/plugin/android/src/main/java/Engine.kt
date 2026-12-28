// What the engine of the page can do: Android System WebView has a version of its own, which the phone's store keeps up to date.
// Nothing of Android here, so the rule is tested without it.
package app.khairan.phone

/** The page is built for this version (`vite.mobile.config.ts`): with an older one, screens are wrong or stay blank. */
internal const val OLDEST_ENGINE = 111

/** From this one, the page is told in every case what the system's bars cover (`env(safe-area-inset-bottom)`) and what the
 * keyboard leaves of it: https://developer.android.com/develop/ui/views/layout/webapps/understand-window-insets */
private const val TELLS_ITS_ROOM = 144

/** One that does not say its version is taken for a recent one. */
private fun atLeast(engine: String?, version: Int) = (engine?.substringBefore('.')?.toIntOrNull() ?: version) >= version

/** On Android 10, none does: the page is never told of the keyboard, and a recent engine takes the system's buttons for one. */
internal fun knowsItsRoom(android: Int, engine: String?) = android >= 30 && atLeast(engine, TELLS_ITS_ROOM)

internal fun tooOld(engine: String?) = !atLeast(engine, OLDEST_ENGINE)
