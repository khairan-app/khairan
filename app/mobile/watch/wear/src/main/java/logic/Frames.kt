// The sound of the wrist's microphone, compressed: AAC-LC, 16 kHz, one channel, about 32 kbit/s, 14 MB an hour. Each frame has an
// ADTS header of its own: a file of whole frames is read by itself wherever it was cut, and files read one after the other give
// the sound back to the sample. Nothing of Android here: tested on a computer (`app/mobile/kotlin-tests`).
package app.khairan.wrist

const val RATE = 16_000

/** Samples in a frame. */
const val FRAME = 1024

/** What turns samples into frames, one after the other. */
interface FrameMaker {
    /** Samples to leave out at the beginning of what the frames give back. Known once the first frame is out. */
    val skip: Int

    /** The frames that are ready: fewer than were given, a few hundredths of a second are kept. */
    fun add(samples: ShortArray): List<ByteArray>

    /** Those that are left. Nothing is added after. */
    fun finish(): List<ByteArray>
}

/** The header of a frame of [count] bytes: AAC-LC, 16 kHz, one channel, no sum. */
fun adts(count: Int): ByteArray {
    val all = count + 7
    val bytes = intArrayOf(0xFF, 0xF1, 0x60, 0x40 or (all shr 11), all shr 3 and 0xFF, (all and 7 shl 5) or 0x1F, 0xFC)
    return ByteArray(7) { bytes[it].toByte() }
}

class Whole(val bytes: Int, val frames: Int)

/** How much of [data] is whole frames: a file the app was writing when it was stopped may end in the middle of one. */
fun wholeFrames(data: ByteArray): Whole {
    fun at(i: Int) = data[i].toInt() and 0xFF
    var at = 0
    var frames = 0
    while (at + 7 <= data.size && at(at) == 0xFF && at(at + 1) == 0xF1) {
        val size = (at(at + 3) and 3 shl 11) or (at(at + 4) shl 3) or (at(at + 5) shr 5)
        if (size < 8 || at + size > data.size) break
        at += size
        frames++
    }
    return Whole(at, frames)
}
