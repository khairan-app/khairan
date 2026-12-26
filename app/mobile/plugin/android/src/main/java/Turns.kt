// Which way up the app may be held: nothing of Android here, `kotlin-tests` runs its test.
package app.khairan.phone

/**
 * An ordinary phone stays upright. A screen as wide as a tablet, or nearly as wide as it is high (a folding phone, open or
 * closed), is held as one likes. It is the screen that counts, not the part of it the app was given.
 */
internal fun turns(width: Int, height: Int, density: Float): Boolean {
    val (short, long) = minOf(width, height) to maxOf(width, height)
    return short / density >= 600 || long < short * 1.7
}
