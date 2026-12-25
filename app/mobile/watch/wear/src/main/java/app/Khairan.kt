// The app of the watch: one [Wrist] for the screens, the recording and what the watch face shows.
package app.khairan.wrist

import android.app.Application
import android.content.Context
import android.os.VibrationEffect
import android.os.VibratorManager
import androidx.core.content.edit
import java.io.File
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** What the screens show, all of one moment. */
class Seen(
    val state: State,
    val run: Run?,
    val note: Boolean,
    val waiting: Waiting,
    /** The phone is beside the watch, as it was found a moment ago. */
    val near: Boolean,
    val ticks: Map<Long, Boolean>,
    val words: Words,
    /** To be said on the screen, with its vibration already given. */
    val news: News?,
)

class Khairan : Application() {
    lateinit var wrist: Wrist
        private set
    private lateinit var link: Link
    private lateinit var json: String
    private lateinit var shown: MutableStateFlow<Seen>
    val seen: StateFlow<Seen> get() = shown
    private val passes = Executors.newSingleThreadExecutor()
    private val asked = AtomicBoolean()

    @Volatile
    private var near = false

    @Volatile
    private var news: News? = null

    override fun onCreate() {
        super.onCreate()
        json = assets.open("words.json").use { it.readBytes().decodeToString() }
        link = Links.make(this)
        val folder = File(noBackupFilesDir, "wrist").apply { mkdirs() }
        wrist = Wrist(folder, Ears.make(this), link, BuildConfig.VERSION_NAME, folder::getUsableSpace) { SystemFrames() }
        shown = MutableStateFlow(look())
        wrist.changed = ::changed
        wrist.leaves = ::pass
        wrist.news = {
            news = it
            vibrate(if (it == News.Battery) LIGHT else STRONG)
            changed()
        }
        pass()
    }

    /** « Micro » on the page before a recording: the watch's, until the user chose the phone's. */
    var own: Boolean
        get() = getSharedPreferences("choice", MODE_PRIVATE).getBoolean("own", true)
        set(value) = getSharedPreferences("choice", MODE_PRIVATE).edit { putBoolean("own", value) }

    /** [how] opens the microphone. The service is there before, so that the wrist may go down at once. */
    fun record(how: () -> Started): Started {
        starting = true
        RecordingService.start(this)
        try {
            return how()
        } finally {
            starting = false
            changed()
        }
    }

    @Volatile
    var starting = false
        private set

    private fun look() = Seen(
        wrist.state, wrist.run, wrist.note, wrist.store.waiting, near, wrist.asks.ticks(),
        Words(json, Words.choose(wrist.state.lang, Locale.getDefault().language)), news,
    )

    /** What the faces and the tiles show. */
    private var faces: Any? = null

    @Synchronized
    private fun faces() {
        val now = shown.value.run { Faces.of(state, run) }
        if (faces == now) return
        faces = now
        drawFacesAgain(this)
    }

    private fun changed() {
        shown.value = look()
        faces()
        RecordingService.follow(this)
    }

    /** It was read. */
    fun heard() {
        news = null
        changed()
    }

    /** Says and sends what can be, off the main thread; asked many times, it looks once more. */
    fun pass() {
        if (asked.getAndSet(true)) return
        passes.execute {
            asked.set(false)
            passNow()
            if (wrist.store.waiting.run { seconds > 0 || notes > 0 }) SendJob.ask(this)
        }
    }

    /** What can leave has left when it returns, or the phone went away. */
    fun passNow() {
        near = link.near
        if (near) wrist.pass()
        near = link.near
        changed()
    }

    /** Light: something was done. Strong: something stopped. */
    fun vibrate(pattern: VibrationEffect) = getSystemService(VibratorManager::class.java).defaultVibrator.vibrate(pattern)

    companion object {
        fun of(context: Context) = context.applicationContext as Khairan

        val LIGHT: VibrationEffect = VibrationEffect.createOneShot(40, 160)
        val STRONG: VibrationEffect = VibrationEffect.createWaveform(longArrayOf(0, 400, 200, 400, 200, 600), intArrayOf(0, 255, 0, 255, 0, 255), -1)
    }
}
