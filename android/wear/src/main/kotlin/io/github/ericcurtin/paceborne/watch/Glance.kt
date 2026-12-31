// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne.watch

import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.SystemClock
import androidx.concurrent.futures.CallbackToFutureAdapter
import androidx.wear.protolayout.ActionBuilders.AndroidActivity
import androidx.wear.protolayout.ActionBuilders.LaunchAction
import androidx.wear.protolayout.ColorBuilders.argb
import androidx.wear.protolayout.DimensionBuilders.dp
import androidx.wear.protolayout.DimensionBuilders.expand
import androidx.wear.protolayout.DimensionBuilders.sp
import androidx.wear.protolayout.LayoutElementBuilders.Box
import androidx.wear.protolayout.LayoutElementBuilders.Column
import androidx.wear.protolayout.LayoutElementBuilders.FONT_WEIGHT_MEDIUM
import androidx.wear.protolayout.LayoutElementBuilders.FONT_WEIGHT_NORMAL
import androidx.wear.protolayout.LayoutElementBuilders.FontStyle
import androidx.wear.protolayout.LayoutElementBuilders.LayoutElement
import androidx.wear.protolayout.LayoutElementBuilders.Spacer
import androidx.wear.protolayout.LayoutElementBuilders.Text
import androidx.wear.protolayout.ModifiersBuilders.Background
import androidx.wear.protolayout.ModifiersBuilders.Clickable
import androidx.wear.protolayout.ModifiersBuilders.Corner
import androidx.wear.protolayout.ModifiersBuilders.Modifiers
import androidx.wear.protolayout.ModifiersBuilders.Padding
import androidx.wear.protolayout.ModifiersBuilders.Semantics
import androidx.wear.protolayout.ResourceBuilders.Resources
import androidx.wear.protolayout.TimelineBuilders.Timeline
import androidx.wear.protolayout.expression.VersionBuilders.VersionInfo
import androidx.wear.tiles.RequestBuilders.ResourcesRequest
import androidx.wear.tiles.RequestBuilders.TileRequest
import androidx.wear.tiles.TileBuilders.Tile
import androidx.wear.tiles.TileService
import androidx.wear.watchface.complications.data.ComplicationData
import androidx.wear.watchface.complications.data.ComplicationType
import androidx.wear.watchface.complications.data.LongTextComplicationData
import androidx.wear.watchface.complications.data.MonochromaticImage
import androidx.wear.watchface.complications.data.PlainComplicationText
import androidx.wear.watchface.complications.data.ShortTextComplicationData
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceService
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester
import androidx.wear.watchface.complications.datasource.ComplicationRequest
import com.google.common.util.concurrent.ListenableFuture

/** What the tile and the watch face show: the recording now, or the last one that this watch saw. */
object Glance {
    private const val EVERY = 60_000L
    private var told = 0L
    private var phase = ""

    class Seen(val title: String, val clock: String, val values: List<String>, val isOn: Boolean)

    private fun kept(context: Context) = context.getSharedPreferences("last", Context.MODE_PRIVATE)

    fun seen(context: Context): Seen? {
        if (Now.isOn) return Seen(if (Now.phase == "paused") "Paused" else Now.title, Now.clock(), Now.values, true)
        val last = kept(context)
        val clock = last.getString("clock", null) ?: return null
        return Seen(last.getString("title", "").orEmpty(), clock, last.getString("values", "").orEmpty().lines().filter { it.isNotEmpty() }, false)
    }

    /** Once a minute is enough for a glance, and at once when something begins or ends. */
    fun follow(context: Context) {
        val turned = phase != Now.phase
        val now = SystemClock.elapsedRealtime()
        if (!turned && !(Now.isOn && now - told > EVERY)) return
        if (turned && (Now.phase == "finished" || Now.isOn)) {
            // Kept from the start on, in case the end is never heard.
            kept(context).edit().putString("title", Now.title).putString("clock", Now.clock())
                .putString("values", Now.values.joinToString("\n")).apply()
        }
        phase = Now.phase
        told = now
        TileService.getUpdater(context).requestUpdate(RunTile::class.java)
        ComplicationDataSourceUpdateRequester.create(context, ComponentName(context, FaceValue::class.java)).requestUpdateAll()
    }
}

class RunTile : TileService() {
    override fun onTileRequest(request: TileRequest): ListenableFuture<Tile> {
        val tile = Tile.Builder().setResourcesVersion("1").setTileTimeline(Timeline.fromLayoutElement(layout())).build()
        return CallbackToFutureAdapter.getFuture { it.set(tile); "tile" }
    }

    override fun onTileResourcesRequest(request: ResourcesRequest): ListenableFuture<Resources> =
        CallbackToFutureAdapter.getFuture { it.set(Resources.Builder().setVersion("1").build()); "resources" }

    private fun layout(): LayoutElement {
        val seen = Glance.seen(this)
        val column = Column.Builder()
        if (seen == null) {
            column.addContent(text("Paceborne", 18f, INK, true)).addContent(text("Your runs show here", 14f, SOFT))
        } else {
            column.addContent(text(if (seen.isOn) seen.title else "Last: ${seen.title}", 14f, SOFT))
                .addContent(text(seen.clock, 34f, INK, true))
            seen.values.take(2).forEach { column.addContent(text(it, 16f, INK)) }
        }
        val button = Box.Builder().setModifiers(
            Modifiers.Builder()
                .setBackground(Background.Builder().setColor(argb(LAMP)).setCorner(Corner.Builder().setRadius(dp(24f)).build()).build())
                .setPadding(Padding.Builder().setStart(dp(20f)).setEnd(dp(20f)).setTop(dp(10f)).setBottom(dp(10f)).build())
                .build(),
        ).addContent(text(if (seen?.isOn == true) "Open" else "Get ready", 16f, LAMP_INK, true)).build()
        column.addContent(Spacer.Builder().setHeight(dp(10f)).build()).addContent(button)
        val open = LaunchAction.Builder().setAndroidActivity(
            AndroidActivity.Builder().setPackageName(packageName).setClassName(MainActivity::class.java.name).build(),
        ).build()
        return Box.Builder().setWidth(expand()).setHeight(expand()).setModifiers(
            Modifiers.Builder()
                .setClickable(Clickable.Builder().setId("open").setOnClick(open).build())
                .setSemantics(Semantics.Builder().setContentDescription("Open Paceborne").build())
                .setPadding(Padding.Builder().setAll(dp(16f)).build())
                .build(),
        ).addContent(column.build()).build()
    }

    private fun text(text: String, size: Float, color: Int, strong: Boolean = false) = Text.Builder().setText(text).setMaxLines(1)
        .setFontStyle(
            FontStyle.Builder().setSize(sp(size)).setColor(argb(color))
                .setWeight(if (strong) FONT_WEIGHT_MEDIUM else FONT_WEIGHT_NORMAL).build(),
        ).build()

    private companion object {
        const val INK = 0xFFEEF1F4.toInt()
        const val SOFT = 0xFFA9B2BC.toInt()
        const val LAMP = 0xFFF5AD4B.toInt()
        const val LAMP_INK = 0xFF241602.toInt()
    }
}

class FaceValue : ComplicationDataSourceService() {
    override fun onComplicationRequest(request: ComplicationRequest, listener: ComplicationRequestListener) {
        val seen = Glance.seen(this)
        listener.onComplicationData(data(request.complicationType, seen?.clock, seen?.values?.firstOrNull(), seen?.title))
    }

    override fun getPreviewData(type: ComplicationType) = data(type, "28:14", "5.02 km", "Morning run")

    private fun data(type: ComplicationType, clock: String?, way: String?, title: String?): ComplicationData? {
        val main = text(way ?: clock ?: "Run")
        val says = text(listOfNotNull(title, way, clock).joinToString(", ").ifEmpty { "Open Paceborne" })
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val icon = MonochromaticImage.Builder(Icon.createWithResource(this, R.drawable.ic_track)).build()
        return when (type) {
            ComplicationType.SHORT_TEXT -> ShortTextComplicationData.Builder(main, says).setMonochromaticImage(icon)
                .setTitle(if (way != null && clock != null) text(clock) else null).setTapAction(open).build()
            ComplicationType.LONG_TEXT -> LongTextComplicationData.Builder(text(listOfNotNull(way, clock).joinToString("  ").ifEmpty { "Ready to run" }), says)
                .setTitle(title?.let(::text)).setMonochromaticImage(icon).setTapAction(open).build()
            else -> null
        }
    }

    private fun text(text: String) = PlainComplicationText.Builder(text).build()
}
