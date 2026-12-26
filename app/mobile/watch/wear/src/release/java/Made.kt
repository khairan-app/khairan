// The app of the users: the watch's own microphone and the phone it is paired with. Nothing else is in this build.
package app.khairan.wrist

import android.content.Context

object Ears {
    fun make(context: Context): Ear = WatchMicrophone(context)
}

object Links {
    fun make(context: Context): Link = PhoneLink(context)
}
