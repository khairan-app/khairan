package app.khairan.phone

import java.io.RandomAccessFile

/**
 * The end of a meeting's recording: 16 kHz, one channel, 16 bits. It is only ever made longer: a file cut anywhere, by
 * the end of the app or of the phone, holds all that was heard until then.
 */
internal class SoundFile(path: String) {
    private val file = RandomAccessFile(path, "rw").apply { seek(length()) }
    private var pending = 0

    fun add(sound: ByteArray, from: Int, count: Int) {
        file.write(sound, from, count)
        pending += count
        if (pending >= UNSAVED) save()
    }

    private fun save() {
        file.fd.sync()
        pending = 0
    }

    fun close() {
        file.use { save() }
    }

    companion object {
        const val RATE = 16_000

        /** Longest stretch only the system's memory holds, in bytes: what the phone going off would lose. */
        private const val UNSAVED = RATE * 2
    }
}
