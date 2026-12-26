// « Verrouiller Khairan »: a door, not an encryption. A view of the system's own stands above the page until the phone's
// question is answered; Khairan keeps nothing but the switch. When it asks is in `Locking.kt`.
package app.khairan.phone

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.content.res.Configuration
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.os.SystemClock
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import java.util.Locale

/** The switch, and where the question stands, for the whole process: a screen made again takes it up. */
internal object Lock {
    private var locking: Locking? = null

    /** Told once the question is answered: what came from outside meanwhile may now be shown. */
    var opened: (() -> Unit)? = null

    /** The page shows something confidential. */
    var secret = false

    private fun kept(context: Context) = context.getSharedPreferences("lock", Context.MODE_PRIVATE)

    /** Read with the app closed too, by what notifies and what draws the widgets. */
    fun on(context: Context) = kept(context).getBoolean("on", false)

    fun set(context: Context, on: Boolean) = kept(context).edit().putBoolean("on", on).apply()

    fun state(context: Context) = locking ?: Locking(on(context)).also { locking = it }

    fun shut(context: Context) = state(context).shut(SystemClock.elapsedRealtime(), on(context))

    /** A face, a fingerprint or the code: there is nothing to ask on a phone that has none. */
    fun hasCode(context: Context) = context.getSystemService(KeyguardManager::class.java).isDeviceSecure

    /** The list of open apps shows nothing of the screen. Before Android 13, nothing of the app can be captured either. Locked,
     * nothing can on any version: an assistant asked about the screen is not given the page that stands behind. */
    fun hide(activity: Activity) {
        val listed = !secret && !on(activity)
        val old = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU
        if (!old) activity.setRecentsScreenshotEnabled(listed)
        if (state(activity).locked || old && !listed) {
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
            activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }
}

/** What `MainActivity` puts in front of its page. Called on the screen's thread. */
class Door(private val activity: ComponentActivity) {
    private var cover: View? = null
    private var waiting: ((Boolean) -> Unit)? = null
    private var signal: CancellationSignal? = null

    /** Android 10 asks for the code on a screen of its own. */
    private val code = activity.activityResultRegistry.register("khairan.lock", ActivityResultContracts.StartActivityForResult()) {
        answered(it.resultCode == Activity.RESULT_OK)
    }

    /** « Back » leaves the app: added again each time, to come before the page's. */
    private val back = object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
            activity.moveTaskToBack(true)
        }
    }

    private val state get() = Lock.state(activity)

    fun created() {
        Lock.hide(activity)
        if (state.locked) cover()
    }

    fun started() {
        state.back(SystemClock.elapsedRealtime(), Lock.on(activity))
        if (state.locked) cover() else uncover()
    }

    fun resumed() {
        current = this
        if (!state.locked) return
        cover()
        // The code was taken off the phone since: there is nothing left to ask.
        if (!Lock.hasCode(activity)) answered(true) else if (state.mayAsk) confirm {}
    }

    /** Covered as soon as it is out of sight, so that nothing shows for an instant when it comes back. */
    fun stopped() {
        state.left(SystemClock.elapsedRealtime())
        if (Lock.on(activity)) cover()
    }

    /** `finishing`: the user closed it. */
    fun destroyed(finishing: Boolean) {
        if (current === this) current = null
        val then = waiting
        waiting = null
        if (then != null) {
            state.lost()
            signal?.cancel()
            then(false)
        }
        code.unregister()
        if (finishing) state.closed(Lock.on(activity))
    }

    /** The colours and the size of the text changed: the cover takes them. */
    fun changed() {
        if (cover != null) cover()
    }

    /** The system's own question. `then`: whether it was answered. */
    internal fun confirm(then: (Boolean) -> Unit) {
        if (waiting != null) return then(false)
        waiting = then
        state.asks()
        val title = word(R.string.khairan_unlock_khairan)
        if (Build.VERSION.SDK_INT >= 30) {
            val prompt = BiometricPrompt.Builder(activity).setTitle(title)
                .setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL).build()
            signal = CancellationSignal().also {
                prompt.authenticate(
                    it,
                    activity.mainExecutor,
                    object : BiometricPrompt.AuthenticationCallback() {
                        override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = answered(true)
                        override fun onAuthenticationError(errorCode: Int, errString: CharSequence) = answered(false)
                    },
                )
            }
        } else {
            @Suppress("DEPRECATION")
            val asks = activity.getSystemService(KeyguardManager::class.java).createConfirmDeviceCredentialIntent(title, null)
            if (asks == null) answered(false) else code.launch(asks)
        }
    }

    private fun answered(yes: Boolean) {
        val then = waiting
        // A question whose screen is gone: only a yes still means something.
        if (then == null && !yes && !state.locked) return
        waiting = null
        signal = null
        state.answered(yes)
        if (yes) {
            uncover()
            Lock.opened?.invoke()
        }
        then?.invoke(yes)
    }

    private val content get() = activity.findViewById<ViewGroup>(android.R.id.content)

    /** Above the page and all the screen. Locked, what is under it cannot be touched, typed in or read aloud either. */
    private fun cover() {
        val decor = activity.window.decorView as ViewGroup
        cover?.let(decor::removeView)
        val locked = state.locked
        val ground = TypedValue().also { activity.theme.resolveAttribute(android.R.attr.colorBackground, it, true) }
        val button = Button(activity).apply {
            text = word(R.string.khairan_unlock)
            isAllCaps = false
            visibility = if (locked) View.VISIBLE else View.GONE
            setOnClickListener { confirm {} }
        }
        cover = FrameLayout(activity).apply {
            setBackgroundColor(if (ground.resourceId != 0) activity.getColor(ground.resourceId) else ground.data)
            isClickable = true
            elevation = 100 * resources.displayMetrics.density
            addView(button, FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER))
        }
        decor.addView(cover, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        if (!locked) return
        Lock.hide(activity)
        content.descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
        content.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        content.clearFocus()
        WindowCompat.getInsetsController(activity.window, decor).hide(WindowInsetsCompat.Type.ime())
        back.remove()
        activity.onBackPressedDispatcher.addCallback(back)
    }

    private fun uncover() {
        cover?.let { (it.parent as? ViewGroup)?.removeView(it) }
        cover = null
        Lock.hide(activity)
        back.remove()
        content.descendantFocusability = ViewGroup.FOCUS_BEFORE_DESCENDANTS
        content.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
    }

    /** In the language of the app, as the widgets say theirs; the phone's before the app said its own. */
    private fun word(id: Int): String {
        val lang = (Widgets.read(activity) as? What.Shown)?.seen?.glance?.lang ?: return activity.getString(id)
        val there = Configuration(activity.resources.configuration).apply { setLocale(Locale.forLanguageTag(lang)) }
        return activity.createConfigurationContext(there).getString(id)
    }

    internal companion object {
        /** The one of the screen in front. */
        var current: Door? = null
    }
}
