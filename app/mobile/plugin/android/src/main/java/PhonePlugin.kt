// What the app asks of Android. Each matter has its file; this one only receives the calls.
package app.khairan.phone

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.ActivityManager
import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.Settings
import android.util.Log
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.ViewTreeObserver
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import app.tauri.PermissionState
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import app.tauri.plugin.PluginManager
import org.json.JSONObject
import java.io.File
import java.io.IOException

@InvokeArg
class AppearanceArgs {
    lateinit var mode: String
}

@InvokeArg
class SwitchArgs {
    var on: Boolean = false
}

@InvokeArg
class LightArgs {
    var on: Boolean = false
    var buttons: Boolean = false
}

@InvokeArg
class ShareArgs {
    lateinit var title: String
    lateinit var text: String
}

@InvokeArg
class PdfArgs {
    lateinit var title: String
    lateinit var html: String
}

@InvokeArg
class EncodeArgs {
    lateinit var from: String
    lateinit var to: String
}

@InvokeArg
class PathArgs {
    lateinit var path: String
}

@InvokeArg
class PathsArgs {
    lateinit var paths: List<String>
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

@InvokeArg
class ChannelArgs {
    lateinit var channel: Channel
}

@InvokeArg
class MicrophoneArgs {
    lateinit var path: String
    lateinit var channel: Channel
}

@InvokeArg
class FetchArgs {
    lateinit var url: String
    lateinit var path: String
    var cellular: Boolean = false
    lateinit var channel: Channel
}

/** Android 17: going to the other devices of the local network is the user's choice. */
private const val ASKS_FOR_THE_LOCAL_NETWORK = 37

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.READ_CALENDAR], alias = "calendar"),
        Permission(strings = ["android.permission.ACCESS_LOCAL_NETWORK"], alias = "localNetwork"),
        Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "microphone"),
        Permission(strings = ["android.permission.POST_NOTIFICATIONS"], alias = "notifications"),
    ],
)
class PhonePlugin(private val first: Activity) : Plugin(first) {
    /** The one on the screen: a recording outlives the first (`MainActivity`). */
    private val activity: Activity get() = PluginManager.activity ?: first
    private var paper: Paper? = null
    private var life: Channel? = null
    private var opened: Channel? = null
    private var page: WebView? = null
    private val files by lazy { FileFetch(activity.applicationContext) }
    private val microphone = Microphones.make(activity.applicationContext)

    override fun load(webView: WebView) {
        page = webView
        // The photos taken from a note went through this folder (`file_paths.xml`): the note has its
        // own copy, nothing is left outside the app's data.
        activity.getExternalFilesDir(Environment.DIRECTORY_PICTURES)?.listFiles()?.forEach { it.delete() }
        Sharing.forget(activity)
        Lock.opened = {
            opens(activity.intent)
            Shares.news?.invoke()
        }
        Ended.tell(activity.applicationContext)
    }

    /** The user's own name for the phone, and an id of this phone and this app that no backup takes. */
    @SuppressLint("HardwareIds")
    @Command
    fun thisDevice(invoke: Invoke) {
        val system = activity.contentResolver
        val name = Settings.Global.getString(system, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL
        invoke.resolve(JSObject().put("name", name).put("machine", Settings.Secure.getString(system, Settings.Secure.ANDROID_ID)))
    }

    /** What the app may still write, and the memory of the phone. */
    @Command
    fun room(invoke: Invoke) {
        val memory = ActivityManager.MemoryInfo().also { activity.getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
        invoke.resolve(JSObject().put("free", activity.filesDir.usableSpace).put("memory", memory.totalMem))
    }

    /** Whether what goes by the Internet may be counted to the user: Android knows it of the network it uses, and says so of none. */
    @Command
    fun network(invoke: Invoke) {
        val system = activity.getSystemService(ConnectivityManager::class.java)
        invoke.resolve(JSObject().put("costs", system.isActiveNetworkMetered))
    }

    @Command
    fun fetchFile(invoke: Invoke) {
        val args = invoke.parseArgs(FetchArgs::class.java)
        files.fetch(
            args.url, args.path, args.cellular,
            { args.channel.send(JSObject().put("done", it.done).put("total", it.total).put("waits", it.waits).put("retries", it.retries)) },
            { it.fold({ path -> invoke.resolve(JSObject().put("path", path)) }, { why -> invoke.reject(why.message ?: "download failed") }) },
        )
    }

    @Command
    fun stopFetch(invoke: Invoke) {
        files.stop(invoke.parseArgs(PathArgs::class.java).path)
        invoke.resolve()
    }

    @Command
    fun watchLife(invoke: Invoke) {
        life = invoke.parseArgs(ChannelArgs::class.java).channel
        // Left while it was still opening.
        if (!shown) life?.send(JSObject().put("awake", false))
        invoke.resolve()
    }

    /** Khairan is on the screen, which says it already. */
    private var shown = true

    override fun onStop(activity: AppCompatActivity) {
        shown = false
        life?.send(JSObject().put("awake", false))
    }

    /** Also after a question of the system over the app: being awake twice changes nothing. */
    override fun onResume(activity: AppCompatActivity) {
        shown = true
        life?.send(JSObject().put("awake", true))
        opens(activity.intent)
    }

    /** Android takes no word of it. */
    @Command
    fun slept(invoke: Invoke) = invoke.resolve()

    @Command
    fun keepScreenOn(invoke: Invoke) {
        val on = invoke.parseArgs(SwitchArgs::class.java).on
        onScreen(invoke) {
            val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
            if (on) activity.window.addFlags(flag) else activity.window.clearFlags(flag)
            invoke.resolve()
        }
    }

    @Command
    fun encodeSound(invoke: Invoke) {
        val args = invoke.parseArgs(EncodeArgs::class.java)
        aside(invoke) {
            KeptSound.encode(File(args.from), File(args.to))
            invoke.resolve()
        }
    }

    @Command
    fun feel(invoke: Invoke) = onScreen(invoke) {
        val kind = if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.VIRTUAL_KEY
        activity.window.decorView.performHapticFeedback(kind)
        invoke.resolve()
    }

    @Command
    fun localNetwork(invoke: Invoke) {
        val state = localNetworkState()
        if (invoke.parseArgs(CalendarArgs::class.java).ask && state != "granted") {
            requestPermissionForAlias("localNetwork", invoke, "afterLocalNetworkAnswer")
        } else {
            answer(invoke, state)
        }
    }

    @PermissionCallback
    fun afterLocalNetworkAnswer(invoke: Invoke) = answer(invoke, localNetworkState())

    /** Refused once is refused: the system can still ask again, and the computers are out of reach until then. */
    private fun localNetworkState() = when {
        Build.VERSION.SDK_INT < ASKS_FOR_THE_LOCAL_NETWORK -> "granted"
        getPermissionState("localNetwork") == PermissionState.PROMPT_WITH_RATIONALE -> "denied"
        else -> stateOf("localNetwork")
    }

    private fun answer(invoke: Invoke, state: String) = invoke.resolve(JSObject().put("state", state))

    private fun stateOf(permission: String) = when (getPermissionState(permission)) {
        PermissionState.GRANTED -> "granted"
        PermissionState.DENIED -> "denied"
        else -> "unknown"
    }

    @Command
    fun microphoneAllowed(invoke: Invoke) {
        val state = stateOf("microphone")
        if (invoke.parseArgs(CalendarArgs::class.java).ask && state != "granted") {
            requestPermissionForAlias("microphone", invoke, "afterMicrophoneAnswer")
        } else {
            answer(invoke, state)
        }
    }

    @PermissionCallback
    fun afterMicrophoneAnswer(invoke: Invoke) = answer(invoke, if (stateOf("microphone") == "granted") "granted" else "denied")

    @Command
    fun openMicrophone(invoke: Invoke) {
        val args = invoke.parseArgs(MicrophoneArgs::class.java)
        aside(invoke) {
            Ended.hears(activity.applicationContext, args.path)
            val answer = microphone.open(args.path) { how -> args.channel.send(JSObject().put("lost", how.name)) }
            invoke.resolve(JSObject().put("state", answer.state).put("message", answer.message))
        }
    }

    @Command
    fun watchFree(invoke: Invoke) {
        val channel = invoke.parseArgs(ChannelArgs::class.java).channel
        microphone.interruption.over = { channel.send(JSObject().put("free", true)) }
        invoke.resolve()
    }

    @Command
    fun closeMicrophone(invoke: Invoke) = aside(invoke) {
        microphone.close()
        invoke.resolve()
    }

    /** On the screen's thread, one after the other: the service is there, or it is not. */
    @Command
    fun showOutside(invoke: Invoke) {
        val what = invoke.parseArgs(OutsideArgs::class.java)
        onScreen(invoke) {
            Outside.show(activity.applicationContext, what)
            invoke.resolve()
        }
    }

    @Command
    fun hideOutside(invoke: Invoke) = onScreen(invoke) {
        Outside.hide()
        invoke.resolve()
    }

    @Command
    fun watchAsked(invoke: Invoke) {
        val channel = invoke.parseArgs(ChannelArgs::class.java).channel
        Outside.asked = { channel.send(JSObject().put("asked", it)) }
        invoke.resolve()
    }

    private fun notificationState(): String {
        val system = activity.getSystemService(NotificationManager::class.java)
        return if (system.areNotificationsEnabled()) "granted" else if (Build.VERSION.SDK_INT >= 33) stateOf("notifications") else "denied"
    }

    @Command
    fun notificationsAllowed(invoke: Invoke) {
        val state = notificationState()
        if (invoke.parseArgs(CalendarArgs::class.java).ask && state == "unknown") {
            requestPermissionForAlias("notifications", invoke, "afterNotificationsAnswer")
        } else {
            answer(invoke, state)
        }
    }

    @PermissionCallback
    fun afterNotificationsAnswer(invoke: Invoke) {
        val state = if (notificationState() == "granted") "granted" else "denied"
        if (state == "granted") RecordingService.running?.showAgain()
        answer(invoke, state)
    }

    @Command
    fun notify(invoke: Invoke) {
        val args = invoke.parseArgs(NoticeArgs::class.java)
        if (!shown || args.sound) Notices.tell(activity.applicationContext, args.title, args.locked, args.body, args.meeting, args.before, quiet = args.quiet)
        invoke.resolve()
    }

    /** Android starts [WristService] for what the watch says: nothing to follow here. */
    @Command
    fun watchWrist(invoke: Invoke) = invoke.resolve()

    @Command
    fun tellWrist(invoke: Invoke) {
        val state = invoke.parseArgs(WristArgs::class.java).text
        aside(invoke) {
            Wrist.tell(activity.applicationContext, state)
            invoke.resolve()
        }
    }

    @Command
    fun watch(invoke: Invoke) = aside(invoke) {
        val context = activity.applicationContext
        val (with, paired) = Near.all(context) to Near.paired(context)
        val one = with.firstOrNull() ?: paired.firstOrNull()
        val watch = one?.let { JSObject().put("name", it.displayName).put("app", with.isNotEmpty()).put("near", it.isNearby) }
        invoke.resolve(JSObject().put("watch", watch ?: JSONObject.NULL))
    }

    @Command
    fun takeBack(invoke: Invoke) {
        Notices.takeBack(activity.applicationContext, invoke.parseArgs(TakenBackArgs::class.java).all)
        invoke.resolve()
    }

    @Command
    fun remind(invoke: Invoke) {
        val args = invoke.parseArgs(RemindersArgs::class.java)
        aside(invoke) {
            Reminders.keep(activity.applicationContext, args.all, args.on)
            invoke.resolve()
        }
    }

    /** Where what was shared waits, and whether it may be taken: behind the lock it waits. */
    @Command
    fun sharedFolder(invoke: Invoke) = invoke.resolve(JSObject().put("path", Shares.folder(activity).path).put("locked", Lock.shut(activity)))

    @Command
    fun watchShared(invoke: Invoke) {
        val channel = invoke.parseArgs(ChannelArgs::class.java).channel
        Shares.news = { channel.send(JSObject()) }
        invoke.resolve()
    }

    @Command
    fun watchOpened(invoke: Invoke) {
        opened = invoke.parseArgs(ChannelArgs::class.java).channel
        invoke.resolve()
        opens(activity.intent)
    }

    override fun onNewIntent(intent: Intent) = opens(intent)

    /** A notification or a widget was touched. Told once. */
    private fun opens(intent: Intent) {
        // Opened again from the recent apps, it comes with what opened it the first time.
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        // Behind the lock it waits, in the intent it came with.
        if (Lock.shut(activity)) return
        val open = intent.getStringExtra(OPEN) ?: return
        opened?.send(JSObject().put("open", open).put("id", intent.getStringExtra(ABOUT)))
        if (opened != null) intent.removeExtra(OPEN)
    }

    /** The page does what waits as if it had been touched (`asTouched` in `native.ts`): for Android, a key it has no use for does. */
    @Command
    fun asTouched(invoke: Invoke) = onScreen(invoke) {
        page?.run {
            requestFocus()
            onceInFront { for (what in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) dispatchKeyEvent(KeyEvent(what, KeyEvent.KEYCODE_F12)) }
        }
        invoke.resolve()
    }

    /** The app may still be coming from the home screen, and a key goes only to a window in front. */
    private fun WebView.onceInFront(act: () -> Unit) {
        if (hasWindowFocus()) return act()
        viewTreeObserver.addOnWindowFocusChangeListener(object : ViewTreeObserver.OnWindowFocusChangeListener {
            override fun onWindowFocusChanged(on: Boolean) {
                if (!on) return
                viewTreeObserver.removeOnWindowFocusChangeListener(this)
                post(act)
            }
        })
    }

    /** Android encrypts it, and the manifest keeps it out of the backups. */
    @Command
    fun widgetsFolder(invoke: Invoke) = aside(invoke) { invoke.resolve(JSObject().put("path", Widgets.make(activity).path)) }

    @Command
    fun drawWidgets(invoke: Invoke) {
        val parts = invoke.parseArgs(PartsArgs::class.java).parts
        aside(invoke) {
            Widgets.draw(activity, parts)
            CalendarJob.wait(activity)
            invoke.resolve()
        }
    }

    @Command
    fun watchWidgets(invoke: Invoke) {
        val channel = invoke.parseArgs(ChannelArgs::class.java).channel
        Widgets.news = { channel.send(JSObject().put("news", it)) }
        invoke.resolve()
    }

    /** Android waits for no answer. */
    @Command
    fun looked(invoke: Invoke) {
        CalendarJob.looked()
        invoke.resolve()
    }

    @Command
    fun awaits(invoke: Invoke) {
        CalendarJob.awaits(activity.applicationContext, invoke.parseArgs(SwitchArgs::class.java).on)
        invoke.resolve()
    }

    @Command
    fun stays(invoke: Invoke) {
        CalendarJob.stays(activity.applicationContext, invoke.parseArgs(SwitchArgs::class.java).on)
        invoke.resolve()
    }

    /** The fold of the screen and the keyboard, in points of the page. */
    @Command
    fun screenShape(invoke: Invoke) = activity.runOnUiThread { invoke.resolve(page?.let(ScreenShape::of) ?: JSObject()) }

    /** For the field of the page that has the focus, once its size has settled. */
    @Command
    fun showKeyboard(invoke: Invoke) {
        page?.postDelayed({ page?.let { WindowCompat.getInsetsController(activity.window, it).show(WindowInsetsCompat.Type.ime()) } }, 150)
        invoke.resolve()
    }

    /** The size of the system's text, 1 as the phone was sold. */
    @Command
    fun textScale(invoke: Invoke) = invoke.resolve(JSObject().put("scale", activity.resources.configuration.fontScale.toDouble()))

    /** Back, where there is nothing left to leave: the app stays ready behind the home screen. */
    @Command
    fun leaveApp(invoke: Invoke) = onScreen(invoke) {
        activity.moveTaskToBack(true)
        invoke.resolve()
    }

    @Command
    fun sharePdf(invoke: Invoke) {
        val args = invoke.parseArgs(PdfArgs::class.java)
        onScreen(invoke) {
            val paper = Paper(activity).also { paper = it }
            paper.print(args.title, args.html) { shown -> if (shown) invoke.resolve() else invoke.reject("no print service") }
        }
    }

    /** The manifest keeps the app's data out of the backups, and Android encrypts it by itself. */
    @Command
    fun protectFolder(invoke: Invoke) = invoke.resolve()

    @Command
    fun setAppearance(invoke: Invoke) {
        val mode = invoke.parseArgs(AppearanceArgs::class.java).mode
        onScreen(invoke) {
            Appearance.apply(activity, mode)
            invoke.resolve()
        }
    }

    @Command
    fun lightClock(invoke: Invoke) {
        val light = invoke.parseArgs(LightArgs::class.java)
        onScreen(invoke) {
            Appearance.lightClock(activity, light.on, light.buttons)
            invoke.resolve()
        }
    }

    /** The system's list of open apps shows nothing of the screen meanwhile, nor ever with the lock on. */
    @Command
    fun hideInSwitcher(invoke: Invoke) {
        val on = invoke.parseArgs(SwitchArgs::class.java).on
        onScreen(invoke) {
            Lock.secret = on
            Lock.hide(activity)
            invoke.resolve()
        }
    }

    @Command
    fun lockOn(invoke: Invoke) = invoke.resolve(JSObject().put("on", Lock.on(activity)))

    /** The system asks first, to switch it on as to switch it off; a phone with no code cannot have it. */
    @Command
    fun setLock(invoke: Invoke) {
        val on = invoke.parseArgs(SwitchArgs::class.java).on
        onScreen(invoke) {
            fun done(state: String) = invoke.resolve(JSObject().put("state", state))
            fun kept() {
                Lock.set(activity, on)
                Lock.hide(activity)
                done(if (on) "on" else "off")
                lockShows()
            }
            val door = Door.current
            when {
                !Lock.hasCode(activity) -> if (on) done("no_code") else kept()
                door == null -> done(if (Lock.on(activity)) "on" else "off")
                else -> door.confirm { yes -> if (yes) kept() else done(if (Lock.on(activity)) "on" else "off") }
            }
        }
    }

    /** What is shown outside the app already takes the switch at once. */
    private fun lockShows() {
        val context = activity.applicationContext
        if (Lock.on(context)) Notices.hush(context)
        Outside.now?.let { RecordingService.running?.show(it) }
        Thread {
            try {
                Widgets.draw(context, listOf("look"))
            } catch (e: IOException) {
                Log.w("khairan", "a widget is not drawn", e)
            }
        }.start()
    }

    @Command
    fun shareText(invoke: Invoke) {
        val args = invoke.parseArgs(ShareArgs::class.java)
        // Off the screen's thread: a long text is written to a file.
        aside(invoke) { start(invoke, Sharing.text(activity, args.title, args.text)) }
    }

    @Command
    fun openFile(invoke: Invoke) {
        start(invoke, Sharing.view(activity, invoke.parseArgs(PathArgs::class.java).path))
    }

    @Command
    fun shareFile(invoke: Invoke) {
        start(invoke, Sharing.file(activity, File(invoke.parseArgs(PathArgs::class.java).path)))
    }

    @Command
    fun shareFiles(invoke: Invoke) {
        val args = invoke.parseArgs(PathsArgs::class.java)
        start(invoke, Sharing.files(activity, args.paths.map(::File)))
    }

    /** The system's own window asks where. */
    @Command
    fun saveFile(invoke: Invoke) {
        val file = File(invoke.parseArgs(PathArgs::class.java).path)
        onScreen(invoke) { startActivityForResult(invoke, Sharing.save(file), "afterPlaceChosen") }
    }

    @ActivityCallback
    fun afterPlaceChosen(invoke: Invoke, result: ActivityResult) = aside(invoke) {
        val place = result.data?.data?.takeIf { result.resultCode == Activity.RESULT_OK }
        if (place != null) {
            try {
                Sharing.copy(activity, File(invoke.parseArgs(PathArgs::class.java).path), place)
            } catch (e: Exception) {
                // The system made the document before the copy: left empty, it would pass for the file.
                try {
                    DocumentsContract.deleteDocument(activity.contentResolver, place)
                } catch (left: Exception) {
                    Log.w("khairan", "a file that could not be written is left where it was saved", left)
                }
                throw e
            }
        }
        invoke.resolve(JSObject().put("saved", place != null))
    }

    @Command
    fun openUrl(invoke: Invoke) {
        start(invoke, Intent(Intent.ACTION_VIEW, Uri.parse(invoke.parseArgs(UrlArgs::class.java).url)))
    }

    @Command
    fun openSettings(invoke: Invoke) {
        start(invoke, Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", activity.packageName, null)))
    }

    private fun start(invoke: Invoke, intent: Intent) = onScreen(invoke) {
        try {
            activity.startActivity(intent)
            invoke.resolve()
        } catch (_: ActivityNotFoundException) {
            invoke.reject("no app opens it")
        }
    }

    /** On the thread of the screen, where nothing catches what is thrown: that would close the app. */
    private fun onScreen(invoke: Invoke, act: () -> Unit) = activity.runOnUiThread { guarded(invoke, act) }

    /** The same on a thread of its own, for what reads or writes. */
    private fun aside(invoke: Invoke, act: () -> Unit) {
        Thread { guarded(invoke, act) }.start()
    }

    private fun guarded(invoke: Invoke, act: () -> Unit) {
        try {
            act()
        } catch (e: Exception) {
            Log.w("khairan", "${invoke.command} failed", e)
            invoke.reject(e.message ?: e.toString())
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
        val state = stateOf("calendar")
        aside(invoke) { invoke.resolve(PhoneCalendar.answer(activity, state, days)) }
    }
}
