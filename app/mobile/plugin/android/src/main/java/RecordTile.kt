// The tile of the Quick Settings (#1459): a door to « Avant », not a switch. It starts no recording, holds no state and reads
// nothing of the user's.
package app.khairan.phone

import android.annotation.SuppressLint
import android.os.Build
import android.service.quicksettings.Tile as QuickTile
import android.service.quicksettings.TileService

class RecordTile : TileService() {
    override fun onStartListening() {
        qsTile?.run {
            state = QuickTile.STATE_INACTIVE
            updateTile()
        }
    }

    // On a locked phone, the system asks to unlock before it starts the app. Not inside `unlockAndRun`: the panel then still
    // takes the phone for locked, asks a second time and drops the start (seen on Android 17).
    @SuppressLint("NewApi", "StartActivityAndCollapseDeprecated")
    @Suppress("DEPRECATION")
    override fun onClick() {
        val touch = tileTouch(Build.VERSION.SDK_INT)
        if (touch.pending) startActivityAndCollapse(Tile.open(this, touch.open, null))
        else startActivityAndCollapse(Tile.opening(this, touch.open, null))
    }
}
