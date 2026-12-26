// What a watch face of the user may show of Khairan, 87 of the mockups. Touched, it opens a page of the app: nothing records from there.
package app.khairan.wrist

import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import androidx.wear.tiles.TileService
import androidx.wear.watchface.complications.data.ComplicationData
import androidx.wear.watchface.complications.data.ComplicationType
import androidx.wear.watchface.complications.data.LongTextComplicationData
import androidx.wear.watchface.complications.data.MonochromaticImage
import androidx.wear.watchface.complications.data.MonochromaticImageComplicationData
import androidx.wear.watchface.complications.data.NoDataComplicationData
import androidx.wear.watchface.complications.data.PlainComplicationText
import androidx.wear.watchface.complications.data.ShortTextComplicationData
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester
import androidx.wear.watchface.complications.datasource.ComplicationDataTimeline
import androidx.wear.watchface.complications.datasource.ComplicationRequest
import androidx.wear.watchface.complications.datasource.SuspendingTimelineComplicationDataSourceService
import androidx.wear.watchface.complications.datasource.TimeInterval
import androidx.wear.watchface.complications.datasource.TimelineEntry
import java.time.Instant
import java.time.ZoneId

abstract class KhairanFace(private val icon: Int, private val page: String) : SuspendingTimelineComplicationDataSourceService() {
    protected abstract fun shown(type: ComplicationType, seen: Seen): ComplicationDataTimeline?

    override suspend fun onComplicationRequest(request: ComplicationRequest) = shown(request.complicationType, Khairan.of(this).seen.value)

    protected val zone: ZoneId get() = ZoneId.systemDefault()

    private fun opens() = PendingIntent.getActivity(
        this, page.hashCode(), Intent(this, MainActivity::class.java).putExtra(MainActivity.OPEN, page), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun String.said() = PlainComplicationText.Builder(this).build()

    protected fun made(type: ComplicationType, short: String, title: String?, long: String): ComplicationData {
        val image = MonochromaticImage.Builder(Icon.createWithResource(this, icon)).build()
        return when (type) {
            ComplicationType.SHORT_TEXT -> ShortTextComplicationData.Builder(short.said(), long.said()).setMonochromaticImage(image).setTapAction(opens()).build()
            ComplicationType.LONG_TEXT -> LongTextComplicationData.Builder((title ?: long).said(), long.said()).setTitle(short.said()).setMonochromaticImage(image).setTapAction(opens()).build()
            ComplicationType.MONOCHROMATIC_IMAGE -> MonochromaticImageComplicationData.Builder(image, long.said()).setTapAction(opens()).build()
            else -> NoDataComplicationData()
        }
    }

    protected val words get() = Khairan.of(this).seen.value.words
}

class NextFace : KhairanFace(R.drawable.calendar, "record") {
    override fun shown(type: ComplicationType, seen: Seen): ComplicationDataTimeline {
        val nothing = made(type, "–", words["nothing_planned"], words["nothing_planned"])
        val moments = Faces.moments(seen.state, System.currentTimeMillis() / 1000).filter { it.meeting != null }
        return ComplicationDataTimeline(nothing, moments.map { moment ->
            val meeting = checkNotNull(moment.meeting)
            val left = (meeting.start - moment.from + 59) / 60
            val short = if (left in 1..60) words.say("minutes", "n" to left) else words.at(meeting, moment.from, zone, short = true)
            val long = words.say("next", "title" to meeting.title, "when" to words.at(meeting, moment.from, zone))
            TimelineEntry(TimeInterval(Instant.ofEpochSecond(moment.from), Instant.ofEpochSecond(moment.to)), made(type, short, meeting.title, long))
        })
    }

    override fun getPreviewData(type: ComplicationType) = made(type, "14:30", getString(R.string.sample), getString(R.string.sample))
}

class ToDoFace : KhairanFace(R.drawable.actions, "actions") {
    override fun shown(type: ComplicationType, seen: Seen) =
        if (seen.state.actions == null) ComplicationDataTimeline(NoDataComplicationData(), listOf()) else ComplicationDataTimeline(open(type, seen.state.open), listOf())

    private fun open(type: ComplicationType, n: Int) = made(type, "$n", null, if (n == 0) words["nothing"] else words.say("to_do_many", "n" to n))

    override fun getPreviewData(type: ComplicationType) = open(type, 3)
}

/** A watch face has room for seven letters: the microphone and « Khairan » say it. */
class RecordFace : KhairanFace(R.drawable.microphone, "record") {
    override fun shown(type: ComplicationType, seen: Seen) = ComplicationDataTimeline(getPreviewData(type), listOf())

    override fun getPreviewData(type: ComplicationType) = made(type, "Khairan", null, words["record"])
}

class NoteFace : KhairanFace(R.drawable.pencil, "note") {
    override fun shown(type: ComplicationType, seen: Seen) = ComplicationDataTimeline(getPreviewData(type), listOf())

    override fun getPreviewData(type: ComplicationType) = made(type, words["note"], null, words["say_note"])
}

/** The system asks for them again. */
fun drawFacesAgain(context: Context) {
    for (tile in listOf(NextTile::class.java, ToDoTile::class.java)) TileService.getUpdater(context).requestUpdate(tile)
    for (face in listOf(NextFace::class.java, ToDoFace::class.java, RecordFace::class.java, NoteFace::class.java)) {
        ComplicationDataSourceUpdateRequester.create(context, ComponentName(context, face)).requestUpdateAll()
    }
}
