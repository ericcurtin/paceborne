// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.app.Activity
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.graphics.Typeface
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.io.File
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** The emergency card on the lock screen, for people who help. It is there only when somebody switched it on. */
object Emergency {
    private const val ID = 32

    private fun file(context: Context) = File(context.filesDir, "emergency.json")

    fun set(context: Context, card: JSONObject?) {
        if (card == null) {
            file(context).delete()
            return context.getSystemService(NotificationManager::class.java).cancel(ID)
        }
        val part = File(context.filesDir, "emergency.part")
        part.writeText(card.toString())
        part.renameTo(file(context))
        show(context)
    }

    fun card(context: Context): JSONObject? = try {
        file(context).takeIf { it.isFile }?.readText()?.let { JSONObject(it) }
    } catch (_: JSONException) {
        null
    }

    fun show(context: Context) {
        val card = card(context) ?: return
        val open = PendingIntent.getActivity(
            context, 0, Intent(context, EmergencyActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val note = Notification.Builder(context, App.CARD)
            .setSmallIcon(R.drawable.ic_track)
            .setContentTitle(context.getString(R.string.card))
            .setContentText(context.getString(R.string.card_tap))
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(open)
            .setOngoing(true)
            .setShowWhen(false)
            .build()
        context.getSystemService(NotificationManager::class.java).notify(ID, note)
    }
}

fun JSONArray.arrays() = (0 until length()).map { getJSONArray(it) }

/** Shows the card above the lock screen. It reads nothing but the card. */
class EmergencyActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT < 27) {
            @Suppress("DEPRECATION")
            window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED)
        }
        val card = Emergency.card(this) ?: return finish()
        val list = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(20), dp(20), dp(28))
        }
        list.addView(text(getString(R.string.card), 15f, R.color.soft))
        list.addView(text(card.getString("name"), 28f, R.color.ink, true))
        if (!card.isNull("born")) list.addView(text(card.getString("born"), 17f, R.color.ink))
        for (part in card.getJSONArray("parts").arrays()) {
            list.addView(text(part.getString(0), 15f, R.color.soft, true, 20))
            val lines = part.getJSONArray(1).arrays()
            if (lines.isEmpty()) list.addView(text(getString(R.string.card_nothing), 17f, R.color.soft))
            for (line in lines) {
                list.addView(text(line.getString(0), 19f, R.color.ink, true, 6))
                if (line.getString(1).isNotEmpty()) list.addView(text(line.getString(1), 17f, R.color.ink))
            }
        }
        list.addView(text(getString(R.string.card_call), 15f, R.color.soft, true, 20))
        val calls = card.getJSONArray("calls").arrays()
        if (calls.isEmpty()) list.addView(text(getString(R.string.card_nobody), 17f, R.color.soft))
        else if (getSystemService(android.app.KeyguardManager::class.java).isDeviceLocked) {
            list.addView(text(getString(R.string.card_locked), 15f, R.color.soft))
        }
        for (call in calls) {
            // The number is written out: a locked phone may let nobody dial, but another phone can.
            list.addView(Button(this).apply {
                text = "${call.getString(0)}, ${call.getString(1)}"
                isAllCaps = false
                textSize = 17f
                setTextColor(getColor(R.color.lamp_ink))
                setBackgroundResource(R.drawable.widget_lamp)
                minHeight = dp(52)
                setOnClickListener { dial(call.getString(1)) }
            }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
        }
        val scroll = ScrollView(this).apply {
            setBackgroundColor(getColor(R.color.page))
            addView(list)
        }
        scroll.setOnApplyWindowInsetsListener { view: View, insets ->
            @Suppress("DEPRECATION")
            view.setPadding(
                insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
                insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
            )
            insets
        }
        setContentView(scroll)
    }

    private fun dial(number: String) = try {
        startActivity(Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", number, null)))
    } catch (_: ActivityNotFoundException) {
    }

    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()

    private fun text(what: String, size: Float, colour: Int, bold: Boolean = false, above: Int = 0) = TextView(this).apply {
        text = what
        textSize = size
        setTextColor(getColor(colour))
        if (bold) typeface = Typeface.DEFAULT_BOLD
        setPadding(0, dp(above), 0, 0)
    }
}
