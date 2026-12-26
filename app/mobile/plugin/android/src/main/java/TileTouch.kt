// What a touch of the tile of the Quick Settings asks for (`RecordTile.kt`), with nothing of Android: `kotlin-tests`.
package app.khairan.phone

/** `pending`: the panel closes on a `PendingIntent`, else on an `Intent`, the only one there is before Android 14 (API 34). */
internal data class TileTouch(val open: String, val pending: Boolean)

internal fun tileTouch(android: Int) = TileTouch("before", android >= 34)
