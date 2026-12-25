// One recording, from « Démarrer » to « Arrêter »: the sound goes to the disk as it comes, in pieces of about a minute. The Swift
// twin is `Recorder.swift`.
package app.khairan.wrist

import java.io.FileOutputStream
import java.time.OffsetDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale

/** As the phone reads it. `toString` leaves out the seconds of a round minute, and the phone would refuse the whole recording. */
fun dayOf(at: OffsetDateTime): String = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ssXXX", Locale.ROOT).format(at)

/** Used from one thread at a time. */
class Recorder(
    private val store: Store,
    val id: String,
    private val clock: () -> String = { dayOf(OffsetDateTime.now()) },
    private val perPiece: Int = PIECE_FRAMES,
    private val encoder: () -> FrameMaker,
) {
    private class Open(val n: Int, val to: FileOutputStream, var frames: Int = 0)

    private var frames: FrameMaker? = null
    private var piece: Open? = null

    /** Samples of the stretch under way, and of those before. */
    private var samples = 0
    private var before = store.recording(id)?.head?.stretches?.sumOf { it.samples ?: 0 } ?: 0

    val seconds: Double
        @Synchronized get() = (before + samples).toDouble() / RATE

    /** The microphone is open, for the first time or after a pause. */
    @Synchronized
    fun open() {
        val made = encoder()
        frames = made
        samples = 0
        store.change(id) { it.copy(head = it.head.copy(stretches = it.head.stretches + Stretch(clock(), it.head.pieces, made.skip)), own = it.own.copy(paused = null)) }
    }

    @Synchronized
    fun add(sound: ShortArray) {
        write((frames ?: return).add(sound))
        samples += sound.size
    }

    /** The microphone is closed: by the user, by a call. What it heard is a piece. */
    @Synchronized
    fun pause(why: String) {
        close()
        store.own(id) { it.copy(paused = why) }
    }

    /** A moment the user marks. */
    @Synchronized
    fun mark() = store.head(id) { it.copy(marks = it.marks + seconds) }

    @Synchronized
    fun aside(on: Boolean) = store.head(id) {
        val last = it.asides.lastOrNull()?.takeIf { aside -> aside.to == null }
        when {
            on && last == null -> it.copy(asides = it.asides + Aside(seconds))
            !on && last != null -> it.copy(asides = it.asides.dropLast(1) + last.copy(to = seconds))
            else -> it
        }
    }

    /** [why]: `user`, `battery`, `space`. */
    @Synchronized
    fun stop(why: String) {
        close()
        aside(false)
        store.change(id) { it.copy(head = it.head.copy(over = true, why = why), own = it.own.copy(paused = null)) }
    }

    private fun close() {
        val ending = frames ?: return
        frames = null
        // A disk that is full may refuse the last frames: what is written stays. A microphone that did not open leaves nothing.
        val written = runCatching { if (samples > 0) write(ending.finish()) }
        finish()
        val all = samples
        before += samples
        samples = 0
        store.head(id) {
            val last = it.stretches.last()
            val rest = it.stretches.dropLast(1)
            it.copy(stretches = if (last.piece == it.pieces) rest else rest + last.copy(samples = all, skip = ending.skip), seconds = seconds)
        }
        written.getOrThrow()
    }

    private fun write(new: List<ByteArray>) {
        for (frame in new) {
            val to = piece ?: next().also { piece = it }
            to.to.write(frame)
            to.frames++
            if (to.frames % FLUSH_FRAMES == 0) to.to.fd.sync()
            if (to.frames == perPiece) finish()
        }
    }

    private fun next(): Open {
        val n = store.recording(id)?.head?.pieces ?: 0
        return Open(n, FileOutputStream(store.part(id, n)))
    }

    private fun finish() {
        val done = piece ?: return
        piece = null
        done.to.use { it.fd.sync() }
        store.finish(id, done.n)
        store.head(id) { it.copy(pieces = done.n + 1, seconds = seconds) }
    }

    companion object {
        /** A minute, in whole frames. */
        const val PIECE_FRAMES = 938

        /** The sound is safe from a battery that dies every five seconds. */
        private const val FLUSH_FRAMES = 78
    }
}
