package app.khairan.phone

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioRecordingConfiguration
import android.media.MediaRecorder
import android.util.Log
import java.io.IOException
import kotlin.concurrent.thread

/** `open`, `denied`, one of [Lost], or `failed` with what the system says. */
internal class Answer(val state: String, val message: String? = null)

/**
 * The microphone of a meeting. What it hears goes to the disk as it comes, whatever happens to the page and to what
 * writes the text. When the system takes it away, it stays closed: only the user opens it again.
 */
internal interface Microphone {
    val interruption: Interruption

    fun open(path: String, lost: (Lost) -> Unit): Answer

    /** All that was heard is on the disk when it returns. */
    fun close()
}

internal class PhoneMicrophone(private val context: Context) : Microphone {
    private val audio = context.getSystemService(AudioManager::class.java)
    private var hearing: Hearing? = null
    override val interruption = Interruption { !inCall() && audio.activeRecordingConfigurations.isEmpty() }

    @SuppressLint("MissingPermission")
    override fun open(path: String, lost: (Lost) -> Unit): Answer {
        close()
        interruption.forget()
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return Answer("denied")
        if (inCall()) {
            interruption.begins(Lost.call)
            return Answer(Lost.call.name)
        }
        val least = AudioRecord.getMinBufferSize(SoundFile.RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        // Two seconds: a phone that is busy for a moment loses nothing.
        val record = AudioRecord.Builder()
            .setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
            .setAudioFormat(
                AudioFormat.Builder().setSampleRate(SoundFile.RATE).setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT).build(),
            )
            .setBufferSizeInBytes(maxOf(least, SoundFile.RATE * 4))
            .build()
        if (record.state != AudioRecord.STATE_INITIALIZED) {
            record.release()
            return Answer("failed", "the microphone does not start")
        }
        // A headset that comes near does not take the microphone.
        record.preferredDevice = audio.getDevices(AudioManager.GET_DEVICES_INPUTS).find { it.type == AudioDeviceInfo.TYPE_BUILTIN_MIC }
        val file = try {
            SoundFile(path)
        } catch (e: IOException) {
            record.release()
            return Answer("failed", e.message)
        }
        val opened = Hearing(record, file, lost)
        if (!opened.start()) {
            opened.end()
            return Answer(Lost.app.name)
        }
        hearing = opened
        return Answer("open")
    }

    override fun close() {
        val ended = hearing
        hearing = null
        ended?.end()
    }

    private fun inCall() = audio.mode == AudioManager.MODE_IN_CALL || audio.mode == AudioManager.MODE_IN_COMMUNICATION

    private inner class Hearing(private val record: AudioRecord, private val file: SoundFile, private val lost: (Lost) -> Unit) {
        @Volatile private var on = true
        private val silence = Silence(START * 1_000 / PIECE)
        private var reader: Thread? = null

        private val watch = object : AudioManager.AudioRecordingCallback() {
            override fun onRecordingConfigChanged(configs: List<AudioRecordingConfiguration>) {
                val own = configs.find { it.clientAudioSessionId == record.audioSessionId } ?: return
                if (silence.told(own.isClientSilenced)) lose(who())
            }
        }

        /** Whether it starts. Android says that a microphone is silent from the start only to who asked before it. */
        fun start(): Boolean {
            // On the thread it comes on: one of ours could be over when the last one comes.
            record.registerAudioRecordingCallback({ it.run() }, watch)
            record.startRecording()
            if (record.recordingState != AudioRecord.RECORDSTATE_RECORDING) return false
            reader = thread(name = "khairan.microphone") {
                val sound = ByteArray(SoundFile.RATE * 2 * PIECE / 1_000)
                try {
                    while (on) {
                        val count = record.read(sound, 0, sound.size)
                        if (count < 0) return@thread lose(Lost.microphone)
                        file.add(sound, 0, count)
                        if (silence.piece()) lose(who())
                    }
                } catch (e: IOException) {
                    Log.e("khairan", "the recording takes no more sound", e)
                    lose(Lost.microphone)
                }
            }
            return true
        }

        /** Who keeps it silent. When it is neither a call nor an app that hears, the user blocked it: nothing will say that it is free. */
        private fun who() = when {
            inCall() -> Lost.call
            audio.activeRecordingConfigurations.any { it.clientAudioSessionId != record.audioSessionId && !it.isClientSilenced } -> Lost.app
            else -> Lost.microphone
        }

        /** Said once. What is heard from now on is not kept. */
        private fun lose(how: Lost) {
            synchronized(this) {
                if (!on) return
                on = false
            }
            interruption.begins(how)
            lost(how)
        }

        /** Whatever fails here, the next recording opens. */
        fun end() {
            on = false
            record.unregisterAudioRecordingCallback(watch)
            reader?.join(LAST)
            // One that gives nothing any more keeps its reader waiting until it is stopped.
            attempt { record.stop() }
            reader?.join(LAST)
            record.release()
            attempt { file.close() }
        }

        private fun attempt(act: () -> Unit) {
            try {
                act()
            } catch (e: Exception) {
                Log.e("khairan", "the microphone does not close well", e)
            }
        }
    }

    private companion object {
        /** Milliseconds of a piece of sound. */
        const val PIECE = 100

        /** Longest wait for the last one to be on the disk, in milliseconds. */
        const val LAST = 1_000L

        /** Seconds a recording may be silent as it starts, while Android asks the user to unblock the microphone. */
        const val START = 5
    }
}
