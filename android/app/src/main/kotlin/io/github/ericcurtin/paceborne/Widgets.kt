// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import android.util.TypedValue
import android.view.View
import android.widget.RemoteViews
import android.widget.Toast
import java.io.File
import java.time.LocalDate
import org.json.JSONException
import org.json.JSONObject

/** Draws the widgets from glance.json, which the Rust side writes. */
object Widgets {
    private fun glance(context: Context): JSONObject? = try {
        val file = File(context.filesDir, "glance.json")
        // The numbers of another day are not shown as those of today.
        if (file.isFile) JSONObject(file.readText()).takeIf { it.optString("day") == LocalDate.now().toString() } else null
    } catch (_: JSONException) {
        null
    }

    private fun JSONObject.text(name: String) = if (isNull(name)) null else getString(name)

    /** Reads the numbers again and draws. Not for the main thread. */
    fun refresh(context: Context) {
        if (!any(context)) return
        Native.glance(context.filesDir.path)
        draw(context)
    }

    /** After a look at the health store: only when it brought news, or when the numbers are of another day. */
    fun renew(context: Context, news: Boolean) {
        if (news || glance(context) == null) refresh(context)
    }

    private fun ids(context: Context, widget: Class<*>): IntArray =
        AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, widget))

    private fun any(context: Context) = ids(context, TodayWidget::class.java).isNotEmpty()

    fun draw(context: Context) {
        val manager = AppWidgetManager.getInstance(context) ?: return
        val glance = glance(context)
        for (id in ids(context, TodayWidget::class.java)) {
            val wide = manager.getAppWidgetOptions(id).getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
            manager.updateAppWidget(id, today(context, glance, if (wide > 0) wide else 250))
        }
        manager.updateAppWidget(ids(context, StartWidget::class.java), start(context))
    }

    /** One size for the four numbers, in dp, so that the longest still fits into its tile. */
    private fun size(context: Context, glance: JSONObject, wide: Int): Float {
        val paint = Paint().apply {
            typeface = Typeface.DEFAULT_BOLD
            textSize = 100f
        }
        val longest = listOf("steps", "sleep", "readiness", "water").maxOf { paint.measureText(glance.text(it) ?: "–") } / 100
        // Away with the edge, the gaps and the inner edge of each tile.
        val room = (wide - 24 - 18) / 4f - 17
        return minOf(18 * context.resources.configuration.fontScale, 22f, room / longest)
    }

    private fun today(context: Context, glance: JSONObject?, wide: Int): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_today)
        val open = glance != null && !glance.optBoolean("locked")
        val seen = if (open) View.VISIBLE else View.GONE
        views.setViewVisibility(R.id.values, seen)
        views.setViewVisibility(R.id.week_box, seen)
        val size = if (open) size(context, glance, wide) else 0f
        val one = { box: Int, id: Int, key: String, name: String, screen: String ->
            val value = glance?.text(key)
            views.setTextViewText(id, value ?: "–")
            views.setTextViewTextSize(id, TypedValue.COMPLEX_UNIT_DIP, size)
            views.setContentDescription(box, "$name: ${value ?: context.getString(R.string.no_value)}")
            views.setOnClickPendingIntent(box, TrackService.open(context, screen))
        }
        if (open) {
            one(R.id.steps_box, R.id.steps, "steps", context.getString(R.string.steps), "health")
            one(R.id.sleep_box, R.id.sleep, "sleep", context.getString(R.string.sleep), "sleep")
            one(R.id.readiness_box, R.id.readiness, "readiness", context.getString(R.string.readiness), "health")
            one(R.id.water_box, R.id.water, "water", context.getString(R.string.water), "daily:water")
            views.setTextViewText(R.id.week, context.getString(R.string.week, glance.text("week").orEmpty()))
            views.setProgressBar(R.id.week_bar, 100, glance.optInt("week_part"), false)
            views.setOnClickPendingIntent(R.id.week_box, TrackService.open(context, "today"))
        }
        val next = glance?.takeIf { open }?.let { it.optJSONObject("session") ?: it.optJSONObject("mission") }
        views.setTextViewText(R.id.next, next?.text("title") ?: context.getString(R.string.start_recording))
        views.setTextViewText(R.id.next_text, next?.text("text") ?: if (open) glance?.text("sport").orEmpty() else "Paceborne")
        views.setOnClickPendingIntent(R.id.next_box, TrackService.open(context, next?.text("open") ?: "go"))
        views.setOnClickPendingIntent(android.R.id.background, TrackService.open(context, "today"))
        return views
    }

    private fun start(context: Context): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_start)
        views.setOnClickPendingIntent(R.id.go, TrackService.open(context, "go"))
        views.setOnClickPendingIntent(R.id.mission, TrackService.open(context, "story"))
        views.setOnClickPendingIntent(R.id.weigh, TrackService.open(context, "daily:weight"))
        val drink = Intent(context, DrinkReceiver::class.java)
        views.setOnClickPendingIntent(R.id.drink, PendingIntent.getBroadcast(context, 0, drink, PendingIntent.FLAG_IMMUTABLE))
        return views
    }

    /**
     * What a long press on the icon offers. Shortcuts from a file would close the open screen first,
     * so they are set here.
     */
    fun shortcuts(context: Context) {
        val manager = context.getSystemService(ShortcutManager::class.java) ?: return
        val one = { screen: String, name: String, icon: Int ->
            ShortcutInfo.Builder(context, screen)
                .setShortLabel(name)
                .setIcon(round(context, icon))
                .setIntent(
                    Intent(context, Screen::class.java).setAction(Intent.ACTION_MAIN).putExtra("open", screen)
                        .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                )
                .build()
        }
        try {
            manager.dynamicShortcuts = listOf(
                one("go", context.getString(R.string.tile_start), R.drawable.ic_go),
                one("story", context.getString(R.string.next_mission), R.drawable.ic_story),
                one("daily:water", context.getString(R.string.log_water), R.drawable.ic_water),
                one("daily:weight", context.getString(R.string.log_weight), R.drawable.ic_scale),
            )
        } catch (_: RuntimeException) {
            // The phone is not unlocked yet, or allows no more. The next start tries again.
        }
    }

    private fun round(context: Context, icon: Int): Icon {
        val size = 216
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(context.getColor(R.color.lamp))
        context.getDrawable(icon)?.mutate()?.apply {
            setTint(context.getColor(R.color.lamp_ink))
            // A system may cut away everything but the middle.
            setBounds(size * 3 / 10, size * 3 / 10, size * 7 / 10, size * 7 / 10)
            draw(canvas)
        }
        return Icon.createWithAdaptiveBitmap(bitmap)
    }
}

/** Does work that is too slow for the main thread, while the system keeps the process. */
private fun BroadcastReceiver.later(work: () -> Unit) {
    val pending = goAsync()
    Thread {
        try {
            work()
        } finally {
            pending.finish()
        }
    }.start()
}

class TodayWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val app = context.applicationContext
        later { Widgets.refresh(app) }
    }

    /** Made wider or narrower. */
    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) {
        val app = context.applicationContext
        later { Widgets.draw(app) }
    }
}

class StartWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = Widgets.draw(context)
}

/** One tap, one glass. */
class DrinkReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext
        later {
            val saved = Native.drink(app.filesDir.path)
            Widgets.draw(app)
            app.mainExecutor.execute {
                val text = if (saved) app.getString(R.string.water_saved) else app.getString(R.string.water_lost)
                Toast.makeText(app, text, Toast.LENGTH_SHORT).show()
            }
        }
    }
}

/** The button in the quick settings. */
class StartTile : TileService() {
    private fun running() = File(filesDir, "run.journal").isFile

    override fun onStartListening() {
        val tile = qsTile ?: return
        val on = running()
        tile.label = if (on) getString(R.string.recording) else getString(R.string.tile_start)
        if (Build.VERSION.SDK_INT >= 29) tile.subtitle = "Paceborne"
        tile.state = if (on) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.updateTile()
    }

    @Suppress("DEPRECATION", "StartActivityAndCollapseDeprecated")
    override fun onClick() = unlockAndRun {
        val screen = if (running()) "live" else "go"
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(TrackService.open(this, screen))
        } else {
            startActivityAndCollapse(
                Intent(this, Screen::class.java).putExtra("open", screen).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }
    }
}
