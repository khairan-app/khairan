// Builds for developers only: an emulator has the computer's own microphone, and it never opens. A made-up sound is
// copied in the recording instead, at the pace it would be heard.
package app.khairan.phone

import android.content.Context
import android.os.Build
import java.io.File
import java.io.RandomAccessFile
import java.util.Timer
import kotlin.concurrent.fixedRateTimer

internal object Microphones {
    fun make(context: Context): Microphone {
        val emulator = Build.HARDWARE in listOf("ranchu", "goldfish")
        return if (emulator) MadeUpMicrophone(File(context.dataDir, "made-up")) else PhoneMicrophone(context)
    }
}

/**
 * `made-up` in the app's data: `sound.wav`, how many times faster than life in `speed`, and `event`, what happens to
 * the microphone (`call`, `app`, `microphone`, `denied`, then `free`), read once.
 */
private class MadeUpMicrophone(private val folder: File) : Microphone {
    private var timer: Timer? = null
    private var file: SoundFile? = null
    override val interruption = Interruption { event(only = "free") != null }

    override fun open(path: String, lost: (Lost) -> Unit): Answer {
        close()
        interruption.forget()
        event()?.let { return Answer(it) }
        val sound = File(folder, "sound.wav")
        if (sound.length() < 3_244) return Answer("failed", "no made-up sound")
        val source = RandomAccessFile(sound, "r")
        val length = (source.length() - HEADER) and 1L.inv()
        val speed = File(folder, "speed").takeIf { it.exists() }?.readText()?.trim()?.toDoubleOrNull() ?: 1.0
        val step = (3_200 * speed).toInt() and 1.inv()
        // From where the recording stands: a sound that lasts, played over and over.
        var at = (maxOf(File(path).length(), HEADER) - HEADER) % length
        val to = SoundFile(path).also { file = it }
        val bytes = ByteArray(step)
        timer = fixedRateTimer("khairan.made-up", initialDelay = 100, period = 100) {
            synchronized(this@MadeUpMicrophone) {
                if (file !== to) return@fixedRateTimer
                event()?.let { how ->
                    stop()
                    interruption.begins(Lost.valueOf(how))
                    return@fixedRateTimer lost(Lost.valueOf(how))
                }
                var left = step
                while (left > 0) {
                    val count = minOf(left.toLong(), length - at).toInt()
                    source.seek(HEADER + at)
                    source.readFully(bytes, 0, count)
                    to.add(bytes, 0, count)
                    left -= count
                    at = (at + count) % length
                }
            }
        }
        return Answer("open")
    }

    @Synchronized
    override fun close() = stop()

    private fun stop() {
        timer?.cancel()
        timer = null
        file?.close()
        file = null
    }

    /** Another one than `only` waits for the next opening. */
    private fun event(only: String? = null): String? {
        val file = File(folder, "event").takeIf { it.exists() } ?: return null
        return file.readText().trim().takeIf { only == null || it == only }?.also { file.delete() }
    }

    private companion object {
        const val HEADER = 44L
    }
}
