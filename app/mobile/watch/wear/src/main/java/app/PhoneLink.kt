// The user's phone, over Google's Data Layer, the only way there is between a Wear OS watch and a phone. Nothing goes through its
// `DataClient`, which Google keeps a copy of, and nothing goes to a phone that is not beside the watch: it would pass through
// Google's servers (`docs/contracts.md` §12).
package app.khairan.wrist

import android.content.Context
import com.google.android.gms.tasks.Task
import com.google.android.gms.tasks.Tasks
import com.google.android.gms.wearable.CapabilityClient
import com.google.android.gms.wearable.CapabilityInfo
import com.google.android.gms.wearable.ChannelClient
import com.google.android.gms.wearable.MessageEvent
import com.google.android.gms.wearable.Wearable
import com.google.android.gms.wearable.WearableListenerService
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import org.json.JSONException
import org.json.JSONObject

/** The phone beside the watch, as the system said a moment ago. The only one anything is sent to. */
class Near private constructor(val id: String) {
    companion object {
        fun phone(context: Context): Near? = try {
            waited(Wearable.getCapabilityClient(context).getCapability("khairan_phone", CapabilityClient.FILTER_REACHABLE))
                .nodes.firstOrNull { it.isNearby }?.let { Near(it.id) }
        } catch (_: IOException) {
            null
        }
    }
}

/** Not on the main thread. */
private fun <T> waited(task: Task<T>, seconds: Long = 10): T = try {
    Tasks.await(task, seconds, TimeUnit.SECONDS)
} catch (e: ExecutionException) {
    throw IOException("the phone does not answer", e)
} catch (e: TimeoutException) {
    throw IOException("the phone does not answer", e)
}

class PhoneLink(private val context: Context) : Link {
    override val near get() = Near.phone(context) != null

    private fun phone() = Near.phone(context) ?: throw IOException("away")

    override fun ask(text: String): String = waited(Wearable.getMessageClient(context).sendRequest(phone().id, ASK, text.toByteArray())).decodeToString()

    /** The length of what is said of the file, that, then the file. Once the phone has read it, it closes the way. */
    override fun send(file: File, text: String) {
        val channels = Wearable.getChannelClient(context)
        val channel = waited(channels.openChannel(phone().id, PIECE))
        val read = CountDownLatch(1)
        val end = object : ChannelClient.ChannelCallback() {
            override fun onChannelClosed(channel: ChannelClient.Channel, reason: Int, error: Int) = read.countDown()
        }
        try {
            waited(channels.registerChannelCallback(channel, end))
            DataOutputStream(waited(channels.getOutputStream(channel))).use { to ->
                val said = text.toByteArray()
                to.writeInt(said.size)
                to.write(said)
                file.inputStream().use { it.copyTo(to) }
            }
            if (!read.await(MOST, TimeUnit.SECONDS)) throw IOException("the phone does not read")
        } finally {
            channels.unregisterChannelCallback(channel, end)
            channels.close(channel)
        }
    }

    private companion object {
        const val ASK = "/khairan/ask"
        const val PIECE = "/khairan/piece"

        /** Seconds a piece may take: a minute of sound, over the slowest Bluetooth. */
        const val MOST = 90L
    }
}

/** Android starts it for a word of the phone, and when the phone comes back: what waits here leaves without the user. */
class PhoneListener : WearableListenerService() {
    override fun onMessageReceived(event: MessageEvent) {
        if (event.path != "/khairan/state") return
        try {
            Khairan.of(this).wrist.told(JSONObject(event.data.decodeToString()))
        } catch (_: JSONException) {
            // Of another version.
        }
        Khairan.of(this).pass()
    }

    override fun onCapabilityChanged(info: CapabilityInfo) = Khairan.of(this).pass()
}
