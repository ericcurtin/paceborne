// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne.watch

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator

/** Measures the heart rate and talks to the phone, also when the screen of the watch is dark. */
class WatchService : Service(), SensorEventListener, Link.Out {
    private val main = Handler(Looper.getMainLooper())
    private var link: Link? = null
    private var awake: PowerManager.WakeLock? = null
    private var measures = false
    private var measured = 0L

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        front()
        when (intent?.action) {
            WISH -> link?.wish(intent.getIntExtra(WISH, Link.HELLO))
            else -> begin()
        }
        return START_NOT_STICKY
    }

    private fun begin() {
        main.removeCallbacks(check)
        main.postDelayed(check, 30_000)
        if (link == null && has(this, BLUETOOTH)) {
            Now.trouble = ""
            link = Link(this, this).also { it.open() }
        }
        val sensors = getSystemService(SensorManager::class.java)
        val heart = sensors.getDefaultSensor(Sensor.TYPE_HEART_RATE)
        if (!measures && heart != null && has(this, HEART)) {
            measures = sensors.registerListener(this, heart, SensorManager.SENSOR_DELAY_NORMAL)
        }
        if (awake == null) {
            awake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "paceborne:watch")
        }
        awake?.acquire(LONGEST)
    }

    private fun front() {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(NotificationChannel(CHANNEL, "Heart rate for the phone", NotificationManager.IMPORTANCE_LOW))
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val note = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_track)
            .setContentTitle("Paceborne")
            .setContentText("Sends your heart rate to your phone")
            .setOngoing(true)
            .setContentIntent(open)
            .build()
        var kinds = 0
        if (has(this, BLUETOOTH)) kinds = kinds or ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE
        if (Build.VERSION.SDK_INT >= 34 && has(this, HEART)) kinds = kinds or ServiceInfo.FOREGROUND_SERVICE_TYPE_HEALTH
        startForeground(1, note, kinds)
    }

    /** Without the page and without a recording there is nothing to do. */
    private val check = object : Runnable {
        override fun run() {
            if (Now.isAway && Now.phase.isNotEmpty() && !Now.isOn) Now.gone()
            if (!MainActivity.isOpen && !Now.isOn) return stopSelf()
            // The phone is out of reach for a quarter of an hour.
            if (!MainActivity.isOpen && Now.isLost) {
                Now.gone()
                return stopSelf()
            }
            main.postDelayed(this, 30_000)
        }
    }

    override fun onDestroy() {
        main.removeCallbacksAndMessages(null)
        getSystemService(SensorManager::class.java).unregisterListener(this)
        link?.close()
        link = null
        if (awake?.isHeld == true) awake?.release()
        Now.heart = 0
        Glance.follow(this)
    }

    /** Many watches speak only when the value changes. The phone hears a steady heart too, but no value that is old. */
    private val again = object : Runnable {
        override fun run() {
            if (Now.heart == 0) return
            if (SystemClock.elapsedRealtime() - measured > OLD) {
                Now.heart = 0
                return Now.changed()
            }
            link?.beat(Now.heart)
            main.postDelayed(this, 2_000)
        }
    }

    override fun onSensorChanged(event: SensorEvent) {
        measured = SystemClock.elapsedRealtime()
        main.removeCallbacks(again)
        main.postDelayed(again, 2_000)
        val bpm = event.values[0].toInt()
        val good = event.accuracy > SensorManager.SENSOR_STATUS_UNRELIABLE && bpm in 25..240
        Now.heart = if (good) bpm else 0
        // An unsure value is not passed on.
        if (good) link?.beat(bpm)
        else if (event.accuracy == SensorManager.SENSOR_STATUS_NO_CONTACT) link?.beat(null)
        Now.changed()
    }

    override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) {
        if (accuracy != SensorManager.SENSOR_STATUS_NO_CONTACT) return
        Now.heart = 0
        link?.beat(null)
        Now.changed()
    }

    override fun told(text: String) {
        if (!text.startsWith("!")) {
            Now.take(text)
            return Glance.follow(this)
        }
        val lines = text.split('\n')
        buzz(lines[0])
        lines.getOrNull(1)?.let { MainActivity.say(it) }
    }

    override fun gone() {
        // A recording goes on on the phone. The page says that it is out of reach.
        if (!Now.isOn) Now.gone()
    }

    override fun trouble(text: String) {
        Now.trouble = text
        Now.changed()
    }

    private fun buzz(kind: String) {
        val times = when (kind) {
            "!alarm" -> longArrayOf(0, 200, 100, 200, 100, 400)
            "!long" -> longArrayOf(0, 450)
            else -> longArrayOf(0, 120)
        }
        @Suppress("DEPRECATION")
        val vibrator = getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
        vibrator.vibrate(VibrationEffect.createWaveform(times, -1))
    }

    companion object {
        private const val CHANNEL = "run"
        private const val WISH = "wish"
        private const val OLD = 20_000L
        /** Longer than any recording is likely to be, so that a mistake cannot empty the battery for days. */
        private const val LONGEST = 12 * 3_600_000L

        val BLUETOOTH = if (Build.VERSION.SDK_INT >= 31) Manifest.permission.BLUETOOTH_CONNECT else Manifest.permission.BLUETOOTH
        val HEART = if (Build.VERSION.SDK_INT >= 36) "android.permission.health.READ_HEART_RATE" else Manifest.permission.BODY_SENSORS

        fun has(context: Context, permission: String) =
            context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

        /** Needs one of the two rights; without them there is nothing to do. */
        fun begin(context: Context) {
            if (has(context, BLUETOOTH)) context.startForegroundService(Intent(context, WatchService::class.java))
        }

        fun wish(context: Context, which: Int) {
            context.startForegroundService(Intent(context, WatchService::class.java).setAction(WISH).putExtra(WISH, which))
        }
    }
}
