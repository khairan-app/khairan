package app.khairan.mobile

import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.view.ViewGroup
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import app.khairan.phone.Page
import app.khairan.phone.RecordingService

/**
 * Swiped out of the recent apps, this screen is destroyed, and Tauri would end the app with it. While a meeting is recorded or
 * its text is written, it goes on without a screen: Tauri is told that this one comes back, as after a change of the system,
 * and the next one takes its place (same id).
 */
class MainActivity : TauriActivity() {
  private var page: WebView? = null
  private var comesBack = false

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    awaited?.let { intent.putExtra("__wryActivityId", it) }
    awaited = null
    super.onCreate(savedInstanceState)
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    Page.made(this, webView)
  }

  override fun isChangingConfigurations() = comesBack || super.isChangingConfigurations()

  override fun onDestroy() {
    if (!super.isChangingConfigurations() && RecordingService.running != null) {
      comesBack = true
      awaited = id
    }
    super.onDestroy()
    if (comesBack) page?.run {
      (parent as? ViewGroup)?.removeView(this)
      destroy()
    }
  }

  /** Kept until the plugin is there to read it: a notification touched may bring back a screen whose process was gone. */
  override fun onNewIntent(intent: Intent) {
    setIntent(intent)
    super.onNewIntent(intent)
  }

  /** The page stays through a change of the system (`configChanges`): the icons of the status bar follow the light or dark by hand. */
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    enableEdgeToEdge()
  }

  private companion object {
    /** The id of the screen that comes back. */
    var awaited: Int? = null
  }
}
