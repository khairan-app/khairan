// The sound compressed by Android's own encoder.
package app.khairan.wrist

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.media.MediaFormat
import java.nio.ByteOrder

class SystemFrames : FrameMaker {
    private val codec: MediaCodec
    private val info = MediaCodec.BufferInfo()

    init {
        val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, RATE, 1).apply {
            setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
            setInteger(MediaFormat.KEY_BIT_RATE, 32_000)
        }
        // Android's own, the same on every watch, rather than the one of a chip, whose delay is not known.
        val known = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.any { it.name == ANDROID }
        codec = if (known) MediaCodec.createByCodecName(ANDROID) else MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
        codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        codec.start()
    }

    override val skip = DELAY

    override fun add(samples: ShortArray): List<ByteArray> {
        val out = mutableListOf<ByteArray>()
        var from = 0
        while (from < samples.size) {
            val at = codec.dequeueInputBuffer(WAIT)
            if (at >= 0) {
                val room = checkNotNull(codec.getInputBuffer(at)).order(ByteOrder.nativeOrder()).asShortBuffer()
                val count = minOf(room.remaining(), samples.size - from)
                room.put(samples, from, count)
                codec.queueInputBuffer(at, 0, count * 2, 0, 0)
                from += count
            }
            take(out, 0)
        }
        return out
    }

    override fun finish(): List<ByteArray> {
        // It keeps what does not fill a frame, and its own delay: silence pushes the last words out.
        val out = add(ShortArray(DELAY + FRAME)).toMutableList()
        while (true) {
            val at = codec.dequeueInputBuffer(WAIT)
            if (at >= 0) {
                codec.queueInputBuffer(at, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                break
            }
            take(out, 0)
        }
        while (!take(out, WAIT)) Unit
        codec.stop()
        codec.release()
        return out
    }

    /** Whether it was the last one. */
    private fun take(out: MutableList<ByteArray>, wait: Long): Boolean {
        while (true) {
            val at = codec.dequeueOutputBuffer(info, wait)
            if (at == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) continue
            if (at < 0) return false
            if (info.size > 0 && info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG == 0) {
                val frame = ByteArray(info.size)
                checkNotNull(codec.getOutputBuffer(at)).apply { position(info.offset) }.get(frame)
                out += adts(frame.size) + frame
            }
            codec.releaseOutputBuffer(at, false)
            if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return true
        }
    }

    private companion object {
        const val ANDROID = "c2.android.aac.encoder"

        /** Samples of silence it puts before the sound, as measured. */
        const val DELAY = 2048

        /** Millionths of a second. */
        const val WAIT = 10_000L
    }
}
