// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.app.Activity
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextClock
import android.widget.TextView
import java.lang.ref.WeakReference

/** What a locked phone shows while the alarm rings. Dark in every look, because the room is. */
class WakeActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (!NightService.rings) return finish()
        open = WeakReference(this)
        if (Build.VERSION.SDK_INT < 27) {
            @Suppress("DEPRECATION")
            window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        volumeControlStream = AudioManager.STREAM_ALARM
        @Suppress("DEPRECATION")
        window.decorView.systemUiVisibility = 0
        val clock = TextClock(this).apply {
            format12Hour = "h:mm"
            format24Hour = "H:mm"
            textSize = 88f
            setTextColor(INK)
            gravity = Gravity.CENTER
        }
        val words = TextView(this).apply {
            text = getString(R.string.alarm_up)
            textSize = 20f
            setTextColor(SOFT)
            gravity = Gravity.CENTER
        }
        val all = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(PAGE)
            addView(View(context), LinearLayout.LayoutParams(-1, 0, 2f))
            addView(clock, LinearLayout.LayoutParams(-1, -2))
            addView(words, LinearLayout.LayoutParams(-1, -2))
            addView(View(context), LinearLayout.LayoutParams(-1, 0, 3f))
            addView(button(getString(R.string.alarm_more), SUNK, INK, "snooze"), LinearLayout.LayoutParams(-1, dp(72)).apply { bottomMargin = dp(12) })
            addView(button(getString(R.string.alarm_stop), getColor(R.color.lamp), getColor(R.color.lamp_ink), "stop"), LinearLayout.LayoutParams(-1, dp(72)))
        }
        all.setOnApplyWindowInsetsListener { view, insets ->
            @Suppress("DEPRECATION")
            view.setPadding(
                insets.systemWindowInsetLeft + dp(20), insets.systemWindowInsetTop + dp(20),
                insets.systemWindowInsetRight + dp(20), insets.systemWindowInsetBottom + dp(20),
            )
            insets
        }
        setContentView(all)
    }

    private fun button(what: String, ground: Int, ink: Int, action: String) = Button(this).apply {
        text = what
        isAllCaps = false
        textSize = 20f
        setTextColor(ink)
        stateListAnimator = null
        background = GradientDrawable().apply {
            setColor(ground)
            cornerRadius = dp(20).toFloat()
        }
        setOnClickListener {
            startForegroundService(NightService.intent(this@WakeActivity, action))
            finish()
        }
    }

    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()

    companion object {
        private val PAGE = Color.rgb(0x0E, 0x12, 0x17)
        private val SUNK = Color.rgb(0x1F, 0x26, 0x2F)
        private val INK = Color.rgb(0xEE, 0xF1, 0xF4)
        private val SOFT = Color.rgb(0xA9, 0xB2, 0xBC)
        private var open = WeakReference<WakeActivity>(null)

        /** The alarm was stopped somewhere else. */
        fun close() {
            open.get()?.let { it.runOnUiThread { it.finish() } }
        }
    }
}
