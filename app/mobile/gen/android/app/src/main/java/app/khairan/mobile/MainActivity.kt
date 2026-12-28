package app.khairan.mobile

import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.os.SystemClock
import android.view.ViewGroup
import android.webkit.WebView
import androidx.activity.addCallback
import androidx.activity.enableEdgeToEdge
import androidx.lifecycle.Lifecycle
import app.khairan.phone.Door
import app.khairan.phone.Page
import app.khairan.phone.RecordingService
import app.khairan.phone.Screen
import app.khairan.phone.Shares

/**
 * Swiped out of the recent apps, this screen is destroyed, and Tauri would end the app with it. While a meeting is recorded or
 * its text is written, it goes on without a screen: Tauri is told that this one comes back, as after a change of the system,
 * and the next one takes its place (same id).
 */
class MainActivity : TauriActivity(), Screen {
  override var page: WebView? = null
    private set
  private var pageless = false
  private var comesBack = false

  /** The lock, in front of the page. */
  private var door: Door? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    awaited?.let { intent.putExtra("__wryActivityId", it) }
    awaited = null
    super.onCreate(savedInstanceState)
    onBackPressedDispatcher.addCallback(this) { back() }
    door = Door(this).also { it.created() }
    // A screen made again comes with the intent it had: what it shared is taken already.
    if (savedInstanceState == null) Shares.take(this, intent)
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    Page.made(this, webView)
  }

  /**
   * The button or the gesture. The page leaves what it shows (`onSystemBack` in `native.ts`); with nothing to leave, or without a
   * page, the app stays ready behind the home screen. Tauri would ask on the first screen only, and end the app from the next ones.
   */
  private fun back() {
    val page = page ?: return leave()
    page.evaluateJavascript("window.dispatchEvent(new Event('systemback', { cancelable: true }))") { if (it != "false") leave() }
  }

  private fun leave() {
    moveTaskToBack(true)
  }

  /**
   * Android ended the page alone, for its memory or because it failed, and ends the whole app unless told otherwise
   * (`.cargo/config.toml`). What is recorded goes on without a page: the next one is made once this screen is seen, and not over
   * and over if it fails each time.
   */
  fun pageGone() {
    dropPage()
    val now = SystemClock.elapsedRealtime()
    pageless = !lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED) || now - remade < AGAIN_MS
    if (pageless) return
    remade = now
    recreate()
  }

  private fun dropPage() {
    page?.run {
      (parent as? ViewGroup)?.removeView(this)
      destroy()
    }
    page = null
  }

  override fun onStart() {
    super.onStart()
    door?.started()
    if (pageless) recreate()
  }

  override fun onResume() {
    super.onResume()
    door?.resumed()
  }

  override fun onStop() {
    door?.stopped()
    super.onStop()
  }

  override fun isChangingConfigurations() = comesBack || super.isChangingConfigurations()

  override fun onDestroy() {
    if (!super.isChangingConfigurations() && RecordingService.running != null) {
      comesBack = true
      awaited = id
    }
    door?.destroyed(isFinishing)
    super.onDestroy()
    if (comesBack) dropPage()
  }

  /** Kept until the plugin is there to read it: a notification touched may bring back a screen whose process was gone. */
  override fun onNewIntent(intent: Intent) {
    Shares.take(this, intent)
    setIntent(intent)
    super.onNewIntent(intent)
  }

  /** The page stays through a change of the system (`configChanges`): the icons of the status bar follow the light or dark by hand. */
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    enableEdgeToEdge()
    door?.changed()
  }

  private companion object {
    /** The id of the screen that comes back. */
    var awaited: Int? = null

    /** When a page was last made again, since the phone started. */
    var remade = -AGAIN_MS

    /** A page that lasts less than this is not made again at once. */
    const val AGAIN_MS = 10_000L
  }
}
