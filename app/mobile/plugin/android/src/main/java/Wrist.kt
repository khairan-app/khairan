// The user's watch, over Google's Data Layer, the only way there is between a phone and a Wear OS watch. Nothing goes through its
// `DataClient`, which Google keeps a copy of, and nothing goes to a watch that is not beside the phone: it would pass through
// Google's servers (`docs/contracts.md` §12). Every word is read and chosen in Rust (`wrist.rs`).
package app.khairan.phone

import android.content.Context
import android.util.Log
import app.tauri.annotation.InvokeArg
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.tasks.Task
import com.google.android.gms.tasks.Tasks
import com.google.android.gms.wearable.CapabilityClient
import com.google.android.gms.wearable.ChannelClient
import com.google.android.gms.wearable.Node
import com.google.android.gms.wearable.Wearable
import com.google.android.gms.wearable.WearableListenerService
import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

@InvokeArg
class WristArgs {
    lateinit var text: String
}

/** A watch beside the phone, as the system said a moment ago. The only one anything is sent to. */
internal class Near private constructor(val id: String, val name: String) {
    companion object {
        /** `null`: none, or a phone without Google's services. */
        fun watch(context: Context): Near? = all(context).firstOrNull { it.isNearby }?.let { Near(it.id, it.displayName) }

        /** Those with Khairan, near or not. */
        fun all(context: Context): Collection<Node> =
            waited(Wearable.getCapabilityClient(context).getCapability("khairan_watch", CapabilityClient.FILTER_REACHABLE))?.nodes.orEmpty()

        /** Any watch paired with the phone and reachable, with or without Khairan. */
        fun paired(context: Context): List<Node> = waited(Wearable.getNodeClient(context).connectedNodes).orEmpty()
    }
}

/** Not on the main thread. */
private fun <T> waited(task: Task<T>): T? = try {
    Tasks.await(task, 10, TimeUnit.SECONDS)
} catch (e: ExecutionException) {
    // `API_UNAVAILABLE` is how a phone without Google's services, or without any watch, says so.
    if ((e.cause as? ApiException)?.statusCode != 17) Log.w("khairan", "the watch does not answer", e)
    null
} catch (_: TimeoutException) {
    null
}

internal object Wrist {
    private fun folder(context: Context) = File(context.filesDir, "wrist")

    /** The answer of the Rust side, which works with the app closed too. `null`: not understood. */
    fun answer(context: Context, text: String, file: File?): String? = try {
        System.loadLibrary("khairan_mobile_lib")
        folder(context).mkdirs()
        said(folder(context).path, text, file?.path)
    } catch (e: UnsatisfiedLinkError) {
        Log.w("khairan", "the watch is not answered", e)
        null
    }

    /** Called by the Rust side when what the watch shows changed. */
    fun tell(context: Context, state: String) {
        val near = Near.watch(context) ?: return
        waited(Wearable.getMessageClient(context).sendMessage(near.id, STATE, state.toByteArray()))
    }

    @JvmStatic
    private external fun said(folder: String, text: String, file: String?): String?

    const val STATE = "/khairan/state"
    const val ASK = "/khairan/ask"
    const val PIECE = "/khairan/piece"
}

/** Android starts it for a word of the watch, the app closed or not. */
class WristService : WearableListenerService() {
    override fun onRequest(node: String, path: String, request: ByteArray): Task<ByteArray>? {
        if (path != Wrist.ASK) return null
        val answer = Wrist.answer(this, request.decodeToString(), null) ?: ""
        return Tasks.forResult(answer.toByteArray())
    }

    /** A piece of sound: the length of what is said of it, that, then the sound. */
    override fun onChannelOpened(channel: ChannelClient.Channel) {
        if (channel.path != Wrist.PIECE) return
        val channels = Wearable.getChannelClient(this)
        val file = File.createTempFile("came", null, cacheDir)
        try {
            val from = waited(channels.getInputStream(channel)) ?: return
            val text = DataInputStream(from).use { stream ->
                val said = ByteArray(stream.readInt().also { if (it !in 1..MOST) throw IOException("not a piece") })
                stream.readFully(said)
                try {
                    file.outputStream().use(stream::copyTo)
                } catch (e: IOException) {
                    // The phone is full, or the watch went away: the Rust side finds out which, and the watch sends it again.
                    Log.i("khairan", "a piece did not come whole: ${e.message}")
                }
                said.decodeToString()
            }
            Wrist.answer(this, text, file)
        } catch (e: IOException) {
            Log.i("khairan", "a piece did not come: ${e.message}")
        } finally {
            file.delete()
            channels.close(channel)
        }
    }

    private companion object {
        const val MOST = 100_000
    }
}
