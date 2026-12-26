// Builds for developers only. An emulator has the computer's own microphone, which never opens: a made-up sound is heard instead. Nor
// can it be paired without an account: the same words go over a socket to the emulator of the phone (`wrist.rs`, `made_up`).
package app.khairan.wrist

import android.content.Context
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Timer
import kotlin.concurrent.fixedRateTimer

private val emulator = Build.HARDWARE in listOf("ranchu", "goldfish")

/** By hand, with `run-as`: `sound.wav`, `speed`, `event` (`call`, `app`, `microphone`, `denied`, read once), `away`, `lose` (how many
 * of the next pieces never arrive), `damage`, `slow` (seconds a piece takes). */
private fun folder(context: Context) = File(context.dataDir, "made-up").apply { mkdirs() }

object Ears {
    fun make(context: Context): Ear = if (emulator) MadeUpEar(folder(context)) else WatchMicrophone(context)
}

object Links {
    fun make(context: Context): Link = if (emulator) MadeUpLink(folder(context)) else PhoneLink(context)
}

/** What is shown with the wrist down: the emulators turn their screen off instead. */
class DimActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent { Watch(Khairan.of(this), System.currentTimeMillis(), null) {} }
    }
}

private class MadeUpEar(private val folder: File) : Ear {
    private var timer: Timer? = null

    /** Samples heard since the app started: the sound goes on after a pause. */
    private var at = 0L

    private fun event() = File(folder, "event").takeIf { it.exists() }?.run { readText().trim().also { delete() } }

    override fun open(hear: (ShortArray) -> Unit, lost: (String) -> Unit): String {
        close()
        event()?.let { return it }
        val sound = File(folder, "sound.wav").takeIf { it.exists() }?.readBytes() ?: return "microphone"
        val samples = ByteBuffer.wrap(sound, 44, sound.size - 44).slice().order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
        val speed = File(folder, "speed").takeIf { it.exists() }?.readText()?.trim()?.toDoubleOrNull() ?: 1.0
        timer = fixedRateTimer("khairan.made-up", initialDelay = 100, period = 100) {
            synchronized(this@MadeUpEar) {
                if (timer == null) return@fixedRateTimer
                event()?.let {
                    timer?.cancel()
                    timer = null
                    return@fixedRateTimer lost(it)
                }
                hear(ShortArray((RATE * speed / 10).toInt()) { samples[((at + it) % samples.limit()).toInt()] }.also { at += it.size })
            }
        }
        return "open"
    }

    override fun close(): Unit = synchronized(this) {
        timer?.cancel()
        timer = null
    }
}

private class MadeUpLink(private val folder: File) : Link {
    override val near get() = !File(folder, "away").exists()

    private fun <T> say(text: String, file: ByteArray, then: (String) -> T): T {
        if (!near) throw IOException("away")
        Socket().use { socket ->
            socket.connect(InetSocketAddress("10.0.2.2", 47_815), 2_000)
            socket.soTimeout = 10_000
            val to = DataOutputStream(socket.getOutputStream().buffered())
            val said = text.toByteArray()
            to.writeInt(said.size)
            to.writeInt(file.size)
            to.write(said)
            to.write(file)
            to.flush()
            val from = DataInputStream(socket.getInputStream())
            return then(ByteArray(from.readInt()).also(from::readFully).decodeToString())
        }
    }

    override fun ask(text: String) = say(text, ByteArray(0)) { it }

    private fun once(name: String): Boolean {
        val file = File(folder, name)
        val left = file.takeIf { it.exists() }?.readText()?.trim()?.toIntOrNull() ?: return false
        if (left <= 1) file.delete() else file.writeText("${left - 1}")
        return true
    }

    override fun send(file: File, text: String) {
        File(folder, "slow").takeIf { it.exists() }?.let { Thread.sleep((it.readText().trim().toDouble() * 1000).toLong()) }
        if (once("lose")) return
        val bytes = file.readBytes()
        if (once("damage")) bytes[bytes.size / 2] = (bytes[bytes.size / 2] + 1).toByte()
        say(text, bytes) { }
    }
}
