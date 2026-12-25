// The watch's own microphone. When the system takes it away, it stays closed: only the user opens it again.
package app.khairan.wrist

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioRecordingConfiguration
import android.media.MediaRecorder
import java.util.concurrent.Executors
import kotlin.concurrent.thread

class WatchMicrophone(private val context: Context) : Ear {
    private val audio = context.getSystemService(AudioManager::class.java)
    private var hearing: Hearing? = null

    @SuppressLint("MissingPermission")
    override fun open(hear: (ShortArray) -> Unit, lost: (String) -> Unit): String {
        close()
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return "denied"
        if (inCall()) return "call"
        val least = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        // Two seconds: a watch that is busy for a moment loses nothing.
        val record = AudioRecord.Builder()
            .setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
            .setAudioFormat(AudioFormat.Builder().setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_IN_MONO).setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
            .setBufferSizeInBytes(maxOf(least, RATE * 4))
            .build()
        if (record.state == AudioRecord.STATE_INITIALIZED) record.startRecording()
        if (record.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
            record.release()
            return "app"
        }
        hearing = Hearing(record, hear, lost).apply { start() }
        return "open"
    }

    override fun close() {
        hearing?.end()
        hearing = null
    }

    private fun inCall() = audio.mode == AudioManager.MODE_IN_CALL || audio.mode == AudioManager.MODE_IN_COMMUNICATION

    private inner class Hearing(private val record: AudioRecord, private val hear: (ShortArray) -> Unit, private val lost: (String) -> Unit) {
        @Volatile
        private var on = true
        private val told = Executors.newSingleThreadExecutor()
        private lateinit var reader: Thread

        /** Another app has the microphone: Android goes on giving sound, all zeros. */
        private val watch = object : AudioManager.AudioRecordingCallback() {
            override fun onRecordingConfigChanged(configs: List<AudioRecordingConfiguration>) {
                if (configs.any { it.clientAudioSessionId == record.audioSessionId && it.isClientSilenced }) lose(if (inCall()) "call" else "app")
            }
        }

        fun start() {
            record.registerAudioRecordingCallback(told, watch)
            reader = thread(name = "khairan.microphone") {
                // A fifth of a second.
                val sound = ShortArray(RATE / 5)
                while (on) {
                    val count = record.read(sound, 0, sound.size)
                    if (count < 0) return@thread lose("microphone")
                    if (count > 0) hear(sound.copyOf(count))
                }
            }
        }

        /** Said once. What is heard from now on is not kept. */
        private fun lose(how: String) {
            synchronized(this) {
                if (!on) return
                on = false
            }
            lost(how)
        }

        fun end() {
            on = false
            record.unregisterAudioRecordingCallback(watch)
            reader.join()
            told.shutdown()
            record.stop()
            record.release()
        }
    }
}
