// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import java.io.File
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * Shows the reminders that the app has planned. They are kept by the clock on the wall, so a flight
 * or a change of the clock does not move them.
 */
object Remind {
    /** Later than this it says nothing more, for example after the phone was off. The system may be
     * an hour late with an alarm. */
    private const val LATE_MINUTES = 70L

    /** The shortest time that the system grants for an alarm which needs no permission. */
    private const val WINDOW_MS = 10 * 60_000L

    /** A notice of the evening is of no use the next morning. */
    private const val GONE_MS = 5 * 3_600_000L

    private fun file(context: Context) = File(context.filesDir, "reminders.json")

    @Synchronized
    fun set(context: Context, list: JSONArray) {
        val part = File(context.filesDir, "reminders.part")
        part.writeText(list.toString())
        part.renameTo(file(context))
        show(context)
    }

    private fun all(context: Context): List<Pair<LocalDateTime, JSONObject>> = try {
        val list = JSONArray(file(context).takeIf { it.isFile }?.readText() ?: "[]")
        (0 until list.length()).map { list.getJSONObject(it) }.map {
            LocalDate.parse(it.getString("day")).atTime(LocalTime.ofSecondOfDay(it.getLong("minute") * 60)) to it
        }
    } catch (_: JSONException) {
        emptyList()
    }

    /** Asks the system to wake the app for the next one. */
    fun next(context: Context) {
        val alarms = context.getSystemService(AlarmManager::class.java)
        val (wake, asleep) = List(2) {
            PendingIntent.getBroadcast(
                context, it, Intent(context, RemindReceiver::class.java),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }
        val now = LocalDateTime.now()
        val at = all(context).map { it.first }.filter { it > now }.minOrNull()
        if (at == null) {
            alarms.cancel(wake)
            return alarms.cancel(asleep)
        }
        val ms = at.atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
        // The first is on time while the phone is in use, the second also comes when it sleeps deeply.
        alarms.setWindow(AlarmManager.RTC_WAKEUP, ms, WINDOW_MS, wake)
        alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, ms, asleep)
    }

    /** Shows what is due and was not shown before. */
    @Synchronized
    fun show(context: Context) {
        val kept = context.getSharedPreferences("remind", Context.MODE_PRIVATE)
        val now = LocalDateTime.now()
        // A clock that was set back must not keep it silent until the old time comes again.
        val since = kept.getString("shown", null)?.let { LocalDateTime.parse(it) }?.takeIf { it <= now }
        val manager = context.getSystemService(NotificationManager::class.java)
        for ((at, one) in all(context)) {
            if (at > now || at < now.minusMinutes(LATE_MINUTES) || (since != null && at <= since)) continue
            val open = PendingIntent.getActivity(
                context, one.getString("open").hashCode(),
                Intent(context, Screen::class.java).putExtra("open", one.getString("open")),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            // The name of a medicine is nobody else's business, so a locked screen does not show it.
            val outside = Notification.Builder(context, App.REMIND)
                .setSmallIcon(R.drawable.ic_track)
                .setContentTitle(context.getString(R.string.reminder))
                .build()
            val note = Notification.Builder(context, App.REMIND)
                .setSmallIcon(R.drawable.ic_track)
                .setContentTitle(one.getString("title"))
                .setContentText(one.getString("text"))
                .setStyle(Notification.BigTextStyle().bigText(one.getString("text")))
                .setCategory(Notification.CATEGORY_REMINDER)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(outside)
                .setContentIntent(open)
                .setAutoCancel(true)
                .setTimeoutAfter(GONE_MS)
                .build()
            manager.notify(one.getString("text"), 20, note)
        }
        kept.edit().putString("shown", now.toString()).apply()
        next(context)
    }
}

class RemindReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        // Also after a start of the phone or a change of its clock: something may be due by now.
        Remind.show(context)
        if (intent.action != null) Emergency.show(context)
    }
}
