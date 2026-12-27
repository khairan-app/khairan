// The screen of the watch. It shows what `Khairan` sees, and nothing here records by being opened.
package app.khairan.wrist

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.wear.ambient.AmbientLifecycleObserver

class MainActivity : ComponentActivity() {
    /** The wrist is down: the screen stays, dark, drawn again once a minute. */
    private var dim by mutableStateOf<Long?>(null)

    /** What a watch face, a tile or a reminder opened: a page, never a recording. */
    private var opened by mutableStateOf<String?>(null)

    private val ambient = object : AmbientLifecycleObserver.AmbientLifecycleCallback {
        override fun onEnterAmbient(ambientDetails: AmbientLifecycleObserver.AmbientDetails) = onUpdateAmbient()

        override fun onUpdateAmbient() {
            dim = System.currentTimeMillis()
        }

        override fun onExitAmbient() {
            dim = null
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        lifecycle.addObserver(AmbientLifecycleObserver(this, ambient))
        if (savedInstanceState == null) opened = intent.getStringExtra(OPEN)
        setContent { Watch(Khairan.of(this), dim, opened) { opened = null } }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        opened = intent.getStringExtra(OPEN)
    }

    override fun onStart() {
        super.onStart()
        Khairan.of(this).looked(true)
    }

    override fun onStop() {
        Khairan.of(this).looked(false)
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        Khairan.of(this).pass()
    }

    companion object {
        /** `record`, `note`, `actions`, `report`. */
        const val OPEN = "open"
    }
}
