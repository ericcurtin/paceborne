// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne.watch

import android.Manifest
import android.app.Activity
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** One page: what to do on the phone, or the recording with its buttons. */
class MainActivity : Activity() {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var over: TextView
    private lateinit var clock: TextView
    private lateinit var hint: TextView
    private lateinit var values: TextView
    private lateinit var heart: TextView
    private lateinit var first: Button
    private lateinit var second: Button
    private lateinit var third: Button
    private var message = ""

    private val tick = object : Runnable {
        override fun run() {
            show()
            main.postDelayed(this, 1000)
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val side = resources.displayMetrics.widthPixels
        val page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            // Round screens cut the corners.
            val edge = if (resources.configuration.isScreenRound) side / 8 else side / 16
            setPadding(edge, edge, edge, edge)
        }
        over = text(page, 14f, SOFT)
        clock = text(page, 36f, INK).apply { typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL) }
        hint = text(page, 20f, LAMP).apply { typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL) }
        values = text(page, 18f, INK)
        heart = text(page, 18f, ROSE)
        first = button(page, LAMP, LAMP_INK)
        second = button(page, SUNK, INK)
        third = button(page, SUNK, INK)
        setContentView(ScrollView(this).apply {
            isFillViewport = true
            setBackgroundColor(Color.BLACK)
            addView(page)
        })
        ask()
    }

    private fun text(page: LinearLayout, size: Float, color: Int) = TextView(this).apply {
        textSize = size
        setTextColor(color)
        gravity = Gravity.CENTER
        page.addView(this)
    }

    private fun button(page: LinearLayout, back: Int, ink: Int) = Button(this).apply {
        val shape = GradientDrawable().apply { setColor(back); cornerRadius = 100f * resources.displayMetrics.density }
        background = RippleDrawable(ColorStateList.valueOf(0x33FFFFFF), shape, null)
        setTextColor(ink)
        textSize = 16f
        isAllCaps = false
        stateListAnimator = null
        val dp = resources.displayMetrics.density
        minHeight = (48 * dp).toInt()
        val place = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
        place.topMargin = (6 * dp).toInt()
        page.addView(this, place)
    }

    private fun needed(): Array<String> {
        val all = mutableListOf(WatchService.HEART)
        if (Build.VERSION.SDK_INT >= 31) all += listOf(Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.BLUETOOTH_ADVERTISE)
        if (Build.VERSION.SDK_INT >= 33) all += Manifest.permission.POST_NOTIFICATIONS
        return all.filter { !WatchService.has(this, it) }.toTypedArray()
    }

    private fun ask() {
        val needed = needed()
        if (needed.isNotEmpty()) requestPermissions(needed, 1)
    }

    override fun onRequestPermissionsResult(code: Int, names: Array<String>, results: IntArray) {
        if (isOpen) WatchService.begin(this)
        show()
    }

    override fun onStart() {
        super.onStart()
        isOpen = true
        Now.changed = ::show
        say = { text ->
            message = text
            main.postDelayed({ message = ""; show() }, 6000)
            show()
        }
        WatchService.begin(this)
        main.post(tick)
    }

    override fun onStop() {
        super.onStop()
        isOpen = false
        Now.changed = {}
        say = {}
        main.removeCallbacksAndMessages(null)
    }

    private fun set(view: TextView, text: String) {
        if (view.text.toString() != text) view.text = text
        view.visibility = if (text.isEmpty()) View.GONE else View.VISIBLE
    }

    private fun act(button: Button, name: String, works: Boolean = true, action: () -> Unit) {
        set(button, name)
        button.isEnabled = works
        button.alpha = if (works) 1f else 0.4f
        button.setOnClickListener { action() }
    }

    private fun wish(which: Int) = WatchService.wish(this, which)

    private fun show() {
        val mayTalk = WatchService.has(this, WatchService.BLUETOOTH) &&
            (Build.VERSION.SDK_INT < 31 || WatchService.has(this, Manifest.permission.BLUETOOTH_ADVERTISE))
        set(heart, if (Now.heart > 0) "${Now.heart} bpm" else "")
        // A hand on the way to a button must not switch the screen off.
        if (Now.phase == "ready") window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val away = Now.isAway
        val shown = Now.shown.takeIf { Now.isOn && mayTalk }
        act(third, if (shown == null) "" else if (shown) "Stop showing my place" else "Show my place", !away) { wish(Link.SHOW) }
        set(hint, if (Now.isOn && mayTalk && !away) Now.hints.joinToString("\n") else "")
        when {
            !mayTalk -> {
                set(over, "Paceborne sends your heart rate to your phone and to nothing else. It needs the sensor and Bluetooth for that.")
                set(clock, "")
                set(values, "")
                act(first, "Allow") { allow() }
                act(second, "") {}
            }
            Now.isOn -> {
                val paused = Now.phase == "paused"
                set(over, message.ifEmpty { if (away) "Phone out of reach" else if (paused) "Paused" else Now.title })
                set(clock, Now.clock())
                set(values, Now.values.joinToString("\n"))
                if (paused) {
                    act(first, "Resume", !away) { wish(Link.RESUME) }
                    act(second, "Finish", !away) { wish(Link.FINISH) }
                } else {
                    act(first, "Pause", !away) { wish(Link.PAUSE) }
                    act(second, "Lap", !away) { wish(Link.LAP) }
                }
            }
            Now.phase == "ready" && !away -> {
                set(over, message.ifEmpty { "Ready" })
                set(clock, "")
                set(values, Now.title)
                act(first, "Start") { wish(Link.START) }
                act(second, "") {}
            }
            Now.phase == "finished" -> {
                set(over, "Finished")
                set(clock, Now.clock())
                set(values, Now.values.joinToString("\n"))
                act(first, "") {}
                act(second, "") {}
            }
            else -> {
                set(over, Now.trouble.ifEmpty { "Open Start in Paceborne on your phone. The first time, add this watch there as a heart-rate sensor." })
                set(clock, "")
                set(values, "")
                act(first, "") {}
                act(second, "") {}
            }
        }
    }

    /** After two refusals the system asks no more, and only its settings help. */
    private fun allow() {
        val asks = needed().any { shouldShowRequestPermissionRationale(it) }
        if (asks || !asked) {
            asked = true
            ask()
        } else {
            val settings = android.content.Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS)
            startActivity(settings.setData(android.net.Uri.fromParts("package", packageName, null)))
        }
    }

    private var asked = false

    companion object {
        var isOpen = false
            private set
        /** Shows a line for a few seconds, if the page is open. */
        var say: (String) -> Unit = {}
            private set

        private const val INK = 0xFFEEF1F4.toInt()
        private const val SOFT = 0xFFA9B2BC.toInt()
        private const val LAMP = 0xFFF5AD4B.toInt()
        private const val LAMP_INK = 0xFF241602.toInt()
        private const val SUNK = 0xFF1F262F.toInt()
        private const val ROSE = 0xFFF0708C.toInt()
    }
}
