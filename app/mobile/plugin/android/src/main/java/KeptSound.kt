// The sound the user keeps: the recording made small, on this phone and nowhere else.
package app.khairan.phone

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import java.io.File
import java.io.RandomAccessFile

internal object KeptSound {
    private const val RATE = 16_000
    /** What the core writes before the samples of its own files. */
    private const val HEADER = 44L
    private const val WAIT_US = 10_000L

    /** AAC, 32 kbit/s: 45 minutes in 11 MB. */
    fun encode(from: File, to: File) {
        val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, RATE, 1).apply {
            setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
            setInteger(MediaFormat.KEY_BIT_RATE, 32_000)
            setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 1 shl 14)
        }
        val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
        try {
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.start()
            val file = MediaMuxer(to.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
            try {
                RandomAccessFile(from, "r").use { sound -> copy(sound, codec, file) }
                file.stop()
            } finally {
                file.release()
            }
        } finally {
            codec.release()
        }
    }

    private fun copy(sound: RandomAccessFile, codec: MediaCodec, file: MediaMuxer) {
        sound.seek(HEADER)
        val about = MediaCodec.BufferInfo()
        var (samples, track, over) = Triple(0L, -1, false)
        while (true) {
            val free = if (over) -1 else codec.dequeueInputBuffer(0)
            if (free >= 0) {
                val piece = codec.getInputBuffer(free)!!
                val read = sound.channel.read(piece).coerceAtLeast(0)
                over = read == 0
                codec.queueInputBuffer(free, 0, read, samples * 1_000_000 / RATE, if (over) MediaCodec.BUFFER_FLAG_END_OF_STREAM else 0)
                samples += read / 2
            }
            // Nothing to give it: the next thing that happens comes out of it.
            when (val made = codec.dequeueOutputBuffer(about, if (free < 0) WAIT_US else 0)) {
                MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    track = file.addTrack(codec.outputFormat)
                    file.start()
                }
                in 0..Int.MAX_VALUE -> {
                    val told = about.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0
                    if (!told && about.size > 0) file.writeSampleData(track, codec.getOutputBuffer(made)!!, about)
                    codec.releaseOutputBuffer(made, false)
                    if (about.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
                }
            }
        }
    }
}
