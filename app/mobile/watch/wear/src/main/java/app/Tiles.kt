// The tiles, 86 of the mockups: the next meeting, and what is left to do. They open a page of the app, and never start a recording.
package app.khairan.wrist

import android.content.ComponentName
import androidx.compose.ui.graphics.toArgb
import androidx.wear.protolayout.ActionBuilders
import androidx.wear.protolayout.DimensionBuilders.dp
import androidx.wear.protolayout.DimensionBuilders.expand
import androidx.wear.protolayout.LayoutElementBuilders.Box
import androidx.wear.protolayout.LayoutElementBuilders.Column
import androidx.wear.protolayout.LayoutElementBuilders.Layout
import androidx.wear.protolayout.LayoutElementBuilders.LayoutElement
import androidx.wear.protolayout.LayoutElementBuilders.Spacer
import androidx.wear.protolayout.ModifiersBuilders.Clickable
import androidx.wear.protolayout.ModifiersBuilders.Padding
import androidx.wear.protolayout.TimelineBuilders.TimeInterval
import androidx.wear.protolayout.TimelineBuilders.Timeline
import androidx.wear.protolayout.TimelineBuilders.TimelineEntry
import androidx.wear.protolayout.material3.ButtonColors
import androidx.wear.protolayout.material3.ColorScheme
import androidx.wear.protolayout.material3.MaterialScope
import androidx.wear.protolayout.material3.Typography
import androidx.wear.protolayout.material3.primaryLayout
import androidx.wear.protolayout.material3.text
import androidx.wear.protolayout.material3.textEdgeButton
import androidx.wear.protolayout.modifiers.LayoutModifier
import androidx.wear.protolayout.modifiers.background
import androidx.wear.protolayout.modifiers.clickable
import androidx.wear.protolayout.modifiers.clip
import androidx.wear.protolayout.modifiers.padding
import androidx.wear.protolayout.modifiers.toProtoLayoutModifiers
import androidx.wear.protolayout.types.LayoutColor
import androidx.wear.protolayout.types.argb
import androidx.wear.protolayout.types.layoutString
import androidx.wear.tiles.Material3TileService
import androidx.wear.tiles.RequestBuilders
import androidx.wear.tiles.TileBuilders.Tile
import java.time.LocalDate
import java.time.ZoneId

private val SOFT = Look.soft.toArgb().argb
private val ACCENT = Look.accent.toArgb().argb
private val LIVE = Look.liveText.toArgb().argb
private val WHITE = 0xFFFFFFFF.toInt().argb
private val GREEN = ButtonColors(Look.button.toArgb().argb, WHITE, WHITE, WHITE)
private val CLOSE = Padding.Builder().setTop(dp(3f)).setBottom(dp(3f)).setStart(dp(14f)).setEnd(dp(14f)).build()

abstract class KhairanTile : Material3TileService(allowDynamicTheme = false, defaultColorScheme = ColorScheme(onSurface = Look.text.toArgb().argb, onBackground = WHITE)) {
    protected abstract fun MaterialScope.shown(app: Khairan, now: Long): Timeline

    /** Seconds until the tile is to be asked for again; `null`: only when the app says so. */
    protected open fun again(app: Khairan, now: Long): Long? = null

    override suspend fun MaterialScope.tileResponse(requestParams: RequestBuilders.TileRequest): Tile {
        val (app, now) = Khairan.of(context) to System.currentTimeMillis() / 1000
        val tile = Tile.Builder().setResourcesVersion("1").setTileTimeline(shown(app, now))
        again(app, now)?.let { tile.setFreshnessIntervalMillis(it * 1000) }
        return tile.build()
    }

    /** A page of the app: « Enregistrer » too, where the user starts. */
    protected fun opens(page: String?): Clickable {
        val with = page?.let { mapOf<String, ActionBuilders.AndroidExtra>(MainActivity.OPEN to ActionBuilders.stringExtra(it)) }.orEmpty()
        return clickable(ActionBuilders.launchAction(ComponentName(this, MainActivity::class.java), with), page ?: "open")
    }

    protected fun MaterialScope.line(words: String, size: Int, color: LayoutColor, lines: Int = 1): LayoutElement =
        text(words.layoutString, typography = size, color = color, maxLines = lines)

    protected fun MaterialScope.page(top: LayoutElement, main: LayoutElement, button: String, page: String?) = primaryLayout(
        titleSlot = { top }, mainSlot = { main }, onClick = opens(page),
        bottomSlot = { textEdgeButton(opens(page), colors = GREEN) { text(button.layoutString, typography = Typography.LABEL_SMALL) } },
    )

    protected fun always(layout: LayoutElement): Timeline = Timeline.fromLayoutElement(layout)
}

class NextTile : KhairanTile() {
    override fun again(app: Khairan, now: Long) = app.seen.value.let { seen ->
        if (Faces.run(seen.run) != null || seen.state.rev == 0L) null else Faces.again(Faces.moments(seen.state, now), now)
    }

    override fun MaterialScope.shown(app: Khairan, now: Long): Timeline {
        val seen = app.seen.value
        val words = seen.words
        Faces.run(seen.run)?.let { run ->
            val top = line(words[if (run.paused == null) "recording" else "paused"], Typography.TITLE_SMALL, LIVE)
            return always(page(top, line(run.title.ifEmpty { words["meeting"] }, Typography.TITLE_LARGE, WHITE, 2), words["open"], null))
        }
        if (seen.state.rev == 0L) return always(page(line("Khairan", Typography.TITLE_SMALL, ACCENT), line(words["never"], Typography.BODY_MEDIUM, SOFT, 4), words["open"], null))
        val timeline = Timeline.Builder()
        for (moment in Faces.moments(seen.state, now)) {
            val meeting = moment.meeting
            val top = line(meeting?.let { words.at(it, moment.from, ZoneId.systemDefault(), short = true) } ?: "Khairan", Typography.TITLE_SMALL, ACCENT)
            val main = Column.Builder().setWidth(expand()).addContent(line(meeting?.title ?: words["nothing_planned"], Typography.TITLE_LARGE, WHITE, 2))
            meeting?.place?.let { main.addContent(Spacer.Builder().setHeight(dp(2f)).build()).addContent(line(it, Typography.BODY_MEDIUM, SOFT)) }
            val layout = Layout.fromLayoutElement(page(top, main.build(), words["record"], "record"))
            // Up to its end or for ever: the last one stays until something changes.
            val time = TimeInterval.Builder().setStartMillis(moment.from * 1000).setEndMillis(if (moment.to == Long.MAX_VALUE) Long.MAX_VALUE else moment.to * 1000).build()
            timeline.addTimelineEntry(TimelineEntry.Builder().setLayout(layout).setValidity(time).build())
        }
        return timeline.build()
    }
}

class ToDoTile : KhairanTile() {
    override fun MaterialScope.shown(app: Khairan, now: Long): Timeline {
        val seen = app.seen.value
        val (words, state) = seen.words to app.wrist.state
        val actions = state.actions
        val top = line(words[if (state.open == 0) "to_do" else "to_do_many"].replace("{n}", "${state.open}"), Typography.TITLE_SMALL, ACCENT)
        if (actions.isNullOrEmpty()) {
            val why = if (state.rev == 0L) words["never"] else words[if (actions == null) "off" else "nothing"]
            return always(primaryLayout(titleSlot = { top }, mainSlot = { line(why, Typography.BODY_MEDIUM, SOFT, 4) }, onClick = opens(null)))
        }
        val rows = Column.Builder().setWidth(expand()).setHeight(expand())
        for ((n, action) in actions.take(2).withIndex()) {
            if (n > 0) rows.addContent(Spacer.Builder().setHeight(dp(4f)).build())
            // With large text, what there is to do comes before when.
            val due = words.due(action.due, LocalDate.now()).takeIf { deviceConfiguration.fontScale <= 1.1f }
            val what = Column.Builder().addContent(line(action.text, Typography.LABEL_SMALL, WHITE, 2))
            due?.let { what.addContent(line(it.text, Typography.BODY_SMALL, if (it.late) LIVE else SOFT)) }
            val card = LayoutModifier.clickable(opens("actions")).background(Look.card.toArgb().argb).clip(shapes.full).padding(CLOSE)
            rows.addContent(Box.Builder().setWidth(expand()).setHeight(expand()).setModifiers(card.toProtoLayoutModifiers()).addContent(what.build()).build())
        }
        return always(primaryLayout(titleSlot = { top }, mainSlot = { rows.build() }, onClick = opens("actions")))
    }
}
