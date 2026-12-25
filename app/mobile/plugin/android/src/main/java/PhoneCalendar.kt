// The phone's calendar, read only, in the form the core reads (docs/contracts.md, Calendars).
package app.khairan.phone

import android.content.ContentUris
import android.content.Context
import android.provider.CalendarContract.Attendees
import android.provider.CalendarContract.Events
import android.provider.CalendarContract.Instances
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import java.time.Instant
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

object PhoneCalendar {
    private const val MOST = 200
    private val COLUMNS = arrayOf(
        Instances.EVENT_ID,
        Instances.TITLE,
        Instances.BEGIN,
        Instances.END,
        Instances.EVENT_LOCATION,
        Instances.DESCRIPTION,
        Instances.CALENDAR_DISPLAY_NAME,
        Instances.RRULE,
        Events._SYNC_ID,
    )

    fun answer(context: Context, state: String, days: Int): JSObject {
        val events = JSArray()
        if (state == "granted") read(context, days.coerceIn(1, 31), events)
        return JSObject().put("state", state).put("events", events)
    }

    private fun read(context: Context, days: Int, into: JSArray) {
        val zone = ZoneId.systemDefault()
        val from = LocalDate.now(zone).atStartOfDay(zone)
        val uri = Instances.CONTENT_URI.buildUpon().also {
            ContentUris.appendId(it, from.toInstant().toEpochMilli())
            ContentUris.appendId(it, from.plusDays(days.toLong()).toInstant().toEpochMilli())
        }.build()
        // Not the whole days, nor what the organizer cancelled.
        val kept = "${Instances.ALL_DAY} = 0 AND (${Instances.STATUS} IS NULL OR ${Instances.STATUS} != ${Instances.STATUS_CANCELED})"
        context.contentResolver.query(uri, COLUMNS, kept, null, "${Instances.BEGIN} ASC")?.use { rows ->
            while (rows.moveToNext() && into.length() < MOST) {
                val event = rows.getLong(0)
                val begin = rows.getLong(2)
                val recurring = !rows.getString(7).isNullOrEmpty()
                val base = rows.getString(8) ?: "android-$event"
                into.put(
                    JSObject()
                        .put("id", if (recurring) "$base-${begin / 1000}" else base)
                        .put("title", rows.getString(1) ?: "")
                        .put("start", iso(begin, zone))
                        .put("end", iso(rows.getLong(3), zone))
                        .put("all_day", false)
                        .put("location", rows.getString(4))
                        .put("notes", rows.getString(5)?.take(4000))
                        .put("calendar", rows.getString(6))
                        .put("attendees", attendees(context, event))
                        .put("series", if (recurring) base else null),
                )
            }
        }
    }

    private fun attendees(context: Context, event: Long): JSArray {
        val people = JSArray()
        val columns = arrayOf(Attendees.ATTENDEE_NAME, Attendees.ATTENDEE_EMAIL, Attendees.ATTENDEE_STATUS, Attendees.ATTENDEE_RELATIONSHIP)
        context.contentResolver.query(Attendees.CONTENT_URI, columns, "${Attendees.EVENT_ID} = ?", arrayOf(event.toString()), null)?.use { rows ->
            while (rows.moveToNext()) {
                people.put(
                    JSObject()
                        .put("name", rows.getString(0))
                        .put("email", rows.getString(1))
                        .put("status", status(rows.getInt(2)))
                        .put("organizer", rows.getInt(3) == Attendees.RELATIONSHIP_ORGANIZER)
                        .put("me", false),
                )
            }
        }
        return people
    }

    private fun status(value: Int) = when (value) {
        Attendees.ATTENDEE_STATUS_ACCEPTED -> "accepted"
        Attendees.ATTENDEE_STATUS_DECLINED -> "declined"
        Attendees.ATTENDEE_STATUS_TENTATIVE -> "tentative"
        Attendees.ATTENDEE_STATUS_INVITED -> "pending"
        else -> "unknown"
    }

    private fun iso(millis: Long, zone: ZoneId): String =
        DateTimeFormatter.ISO_OFFSET_DATE_TIME.format(OffsetDateTime.ofInstant(Instant.ofEpochMilli(millis), zone))
}
