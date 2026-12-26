package app.khairan.phone

import android.content.Context

internal object Microphones {
    fun make(context: Context): Microphone = PhoneMicrophone(context)
}
