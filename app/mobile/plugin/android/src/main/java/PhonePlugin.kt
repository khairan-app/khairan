// What the app asks of Android. Each matter has its file; this one only receives the calls.
package app.khairan.phone

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

@InvokeArg
class AppearanceArgs {
    lateinit var mode: String
}

@InvokeArg
class ShareArgs {
    lateinit var title: String
    lateinit var text: String
}

@InvokeArg
class PathArgs {
    lateinit var path: String
}

@InvokeArg
class UrlArgs {
    lateinit var url: String
}

@InvokeArg
class CalendarArgs {
    var ask: Boolean = false
    var days: Int = 1
}

@TauriPlugin(permissions = [Permission(strings = [Manifest.permission.READ_CALENDAR], alias = "calendar")])
class PhonePlugin(private val activity: Activity) : Plugin(activity) {
    /** The manifest keeps the app's data out of the backups, and Android encrypts it by itself. */
    @Command
    fun protectFolder(invoke: Invoke) = invoke.resolve()

    @Command
    fun setAppearance(invoke: Invoke) {
        val mode = invoke.parseArgs(AppearanceArgs::class.java).mode
        activity.runOnUiThread {
            Appearance.apply(mode)
            invoke.resolve()
        }
    }

    @Command
    fun shareText(invoke: Invoke) {
        val args = invoke.parseArgs(ShareArgs::class.java)
        start(invoke, Sharing.text(args.title, args.text))
    }

    @Command
    fun openFile(invoke: Invoke) {
        start(invoke, Sharing.view(activity, invoke.parseArgs(PathArgs::class.java).path))
    }

    @Command
    fun openUrl(invoke: Invoke) {
        start(invoke, Intent(Intent.ACTION_VIEW, Uri.parse(invoke.parseArgs(UrlArgs::class.java).url)))
    }

    @Command
    fun openSettings(invoke: Invoke) {
        start(invoke, Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", activity.packageName, null)))
    }

    private fun start(invoke: Invoke, intent: Intent) {
        activity.runOnUiThread {
            try {
                activity.startActivity(intent)
                invoke.resolve()
            } catch (_: ActivityNotFoundException) {
                invoke.reject("no app opens it")
            }
        }
    }

    @Command
    fun calendar(invoke: Invoke) {
        val asked = invoke.parseArgs(CalendarArgs::class.java).ask
        val state = getPermissionState("calendar")
        if (asked && state != PermissionState.GRANTED && state != PermissionState.DENIED) {
            requestPermissionForAlias("calendar", invoke, "afterCalendarAnswer")
        } else {
            answerCalendar(invoke)
        }
    }

    @PermissionCallback
    fun afterCalendarAnswer(invoke: Invoke) = answerCalendar(invoke)

    private fun answerCalendar(invoke: Invoke) {
        val days = invoke.parseArgs(CalendarArgs::class.java).days
        val state = when (getPermissionState("calendar")) {
            PermissionState.GRANTED -> "granted"
            PermissionState.DENIED -> "denied"
            else -> "unknown"
        }
        Thread { invoke.resolve(PhoneCalendar.answer(activity, state, days)) }.start()
    }
}
