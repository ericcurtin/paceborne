// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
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
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Records an activity. It has its own process and needs no screen. */
class TrackService : Service(), LocationListener, SensorEventListener {
    private val thread = HandlerThread("track")
    private lateinit var handler: Handler
    private lateinit var wake: PowerManager.WakeLock
    private var sound: Sound? = null
    private var sensors: Sensors? = null
    private var talk: Talk? = null
    private var button: HeadsetButton? = null
    private var pulse: Pulse? = null
    private var running = false
    private var listening = false

    /** The newest request that was carried out. */
    private var last = 0
    private var shown = ""
    private var pressed = 0L

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        App.unpackVoices(this)
        thread.start()
        handler = Handler(thread.looper)
        wake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "paceborne:track")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action ?: "resume"
        val full = try {
            foreground()
        } catch (_: IllegalStateException) {
            // Started again from the background, which this system does not allow. The run is on disk.
            interrupted(this)
            stopSelf()
            return START_NOT_STICKY
        }
        handler.post {
            last = startId
            when (action) {
                "begin" -> {
                    // One that was thrown away or has ended makes room at once.
                    if (running && Native.room()) close()
                    if (!running) start(Native.begin(filesDir.path))
                }
                "resume" -> if (!running) start(Native.resume(filesDir.path))
                // A button of a notification whose recording is over.
                else -> if (running) Native.command(if (action == "go") "resume" else action) else finish()
            }
            if (running && full) listen()
            if (running && !full) interrupted(this)
        }
        return START_STICKY
    }

    /** False when the system does not let the app use the position now, as after a restart in the background. */
    private fun foreground(): Boolean {
        val note = note("Paceborne", getString(R.string.getting_ready), null, false)
        val play = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
        if (Build.VERSION.SDK_INT < 30) {
            startForeground(ID, note)
            return true
        }
        val positions = has(Manifest.permission.ACCESS_FINE_LOCATION) || has(Manifest.permission.ACCESS_COARSE_LOCATION)
        if (positions) {
            try {
                startForeground(ID, note, play or ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION)
                return true
            } catch (_: SecurityException) {
                // Steps and time are still recorded until somebody opens the app.
            }
        }
        startForeground(ID, note, play)
        return !positions
    }

    private fun has(name: String) = checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("WakelockTimeout")
    private fun start(ready: Boolean) {
        if (!ready) return finish()
        running = true
        wake.acquire()
        getSystemService(NotificationManager::class.java).cancel(ALERT_ID)
        val launch = JSONObject(Native.launch(filesDir.path))
        sound = Sound(this, handler, launch.optString("other_sound", "lower"))
        button = HeadsetButton(this, handler)
        talk = Talk(this, File(filesDir, "spoken"), JSONArray(Native.unrecorded()))
        sensors = Sensors(this, handler, object : Sensors.Out {
            override fun state(address: String, name: String, state: Int) = Native.device(address, name, state)
            override fun value(address: String, number: Int, bytes: ByteArray) = Native.bytes(address, number, bytes)
        }).also { all ->
            val devices = launch.optJSONArray("devices") ?: JSONArray()
            for (i in 0 until devices.length()) {
                val device = devices.getJSONObject(i)
                all.connect(device.getString("address"), device.optString("name"))
            }
        }
        if (launch.optBoolean("share_heart")) pulse = Pulse(this, handler).also { it.open() }
        val manager = getSystemService(SensorManager::class.java)
        val feet = manager.getDefaultSensor(Sensor.TYPE_STEP_DETECTOR)
        if (feet == null) {
            manager.getDefaultSensor(Sensor.TYPE_ACCELEROMETER)?.let { manager.registerListener(this, it, 20_000, 0, handler) }
        } else if (Build.VERSION.SDK_INT < 29 || has(Manifest.permission.ACTIVITY_RECOGNITION)) {
            manager.registerListener(this, feet, 0, 0, handler)
        }
        manager.getDefaultSensor(Sensor.TYPE_PRESSURE)?.let {
            manager.registerListener(this, it, 2_000_000, 0, handler)
        }
        handler.post(second)
    }

    @SuppressLint("MissingPermission")
    private fun listen() {
        if (listening || !has(Manifest.permission.ACCESS_FINE_LOCATION)) return
        if (!JSONObject(Native.launch(filesDir.path)).optBoolean("gps", true)) return
        val manager = getSystemService(LocationManager::class.java)
        if (!manager.allProviders.contains(LocationManager.GPS_PROVIDER)) return
        manager.requestLocationUpdates(LocationManager.GPS_PROVIDER, 1000, 0f, this, thread.looper)
        listening = true
    }

    private val second = object : Runnable {
        override fun run() {
            if (!running) return
            handler.postAtTime(this, SystemClock.uptimeMillis() / 1000 * 1000 + 1000)
            val now = JSONObject(Native.tick())
            sound?.want(now.optBoolean("sound"))
            button?.want(now.optBoolean("button"))
            pulse?.send(if (now.isNull("heart")) null else now.getInt("heart"))
            val orders = now.optJSONArray("orders") ?: JSONArray()
            for (i in 0 until orders.length()) {
                when (val order = orders.get(i)) {
                    "close" -> return finish()
                    is JSONObject -> order.optJSONObject("write")?.let(::write) ?: buzz(order.optString("buzz"))
                }
            }
            show(now)
        }
    }

    /** The system redraws a notification at some cost, so only when the text has changed. */
    private fun show(now: JSONObject) {
        val text = now.optString("text")
        val phase = now.optString("phase")
        val title = now.optString("title")
        if (title + text + phase == shown) return
        shown = title + text + phase
        val note = note(title, text, now.optLong("since").takeIf { it > 0 }, phase == "paused")
        getSystemService(NotificationManager::class.java).notify(ID, note)
    }

    private fun note(title: String, text: String, since: Long?, paused: Boolean): Notification {
        val builder = Notification.Builder(this, App.TRACK)
            .setSmallIcon(R.drawable.ic_track)
            .setContentTitle(title)
            .setContentText(text)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(Notification.CATEGORY_WORKOUT)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setShowWhen(since != null)
            .setContentIntent(open(this, "live"))
        if (Build.VERSION.SDK_INT >= 31) builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        if (since != null) {
            builder.setUsesChronometer(!paused).setWhen(since)
            val (name, action) = if (paused) getString(R.string.resume) to "go" else getString(R.string.pause) to "pause"
            builder.addAction(Notification.Action.Builder(null, name, command(action)).build())
            if (!paused) builder.addAction(Notification.Action.Builder(null, getString(R.string.lap), command("lap")).build())
        }
        if (Build.VERSION.SDK_INT >= 36) {
            // A live update: first on the lock screen, and with the time in the status bar.
            builder.addExtras(Bundle().apply { putBoolean("android.requestPromotedOngoing", true) })
            if (paused) builder.setShortCriticalText(getString(R.string.paused))
        }
        return builder.build()
    }

    private fun command(action: String) = PendingIntent.getForegroundService(
        this, action.hashCode(), intent(this, action), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun write(order: JSONObject) {
        val bytes = order.getJSONArray("bytes")
        sensors?.write(order.getString("address"), order.getInt("number"), ByteArray(bytes.length()) { bytes.getInt(it).toByte() })
    }

    private fun buzz(kind: String) {
        @Suppress("DEPRECATION")
        val vibrator = getSystemService(VIBRATOR_SERVICE) as Vibrator
        val times = when (kind) {
            "alarm" -> longArrayOf(0, 180, 90, 180, 90, 360)
            "long" -> longArrayOf(0, 420)
            else -> longArrayOf(0, 90)
        }
        vibrator.vibrate(VibrationEffect.createWaveform(times, -1))
    }

    override fun onLocationChanged(location: Location) {
        val alt = if (location.hasAltitude()) location.altitude else Double.NaN
        val speed = if (location.hasSpeed()) location.speed else Float.NaN
        val accuracy = if (location.hasAccuracy()) location.accuracy else 30f
        Native.fix(System.currentTimeMillis(), location.latitude, location.longitude, alt, accuracy, speed)
    }

    @Deprecated("For Android 9 and 10, which call it")
    override fun onStatusChanged(provider: String?, status: Int, extras: Bundle?) = Unit

    override fun onProviderEnabled(provider: String) = Unit

    override fun onProviderDisabled(provider: String) = Unit

    override fun onSensorChanged(event: SensorEvent) {
        when (event.sensor.type) {
            Sensor.TYPE_STEP_DETECTOR -> Native.steps(1)
            Sensor.TYPE_ACCELEROMETER -> Native.moved(event.timestamp, event.values[0], event.values[1], event.values[2])
            // Some phones send far more often than asked.
            Sensor.TYPE_PRESSURE -> if (event.timestamp - pressed > 1_800_000_000) {
                pressed = event.timestamp
                Native.pressure(event.values[0])
            }
        }
    }

    override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit

    private fun finish() {
        close()
        // Not when the next recording was asked for in the meantime.
        if (stopSelfResult(last)) stopForeground(STOP_FOREGROUND_REMOVE)
    }

    private fun close() {
        if (!running) return
        running = false
        handler.removeCallbacks(second)
        getSystemService(LocationManager::class.java).removeUpdates(this)
        getSystemService(SensorManager::class.java).unregisterListener(this)
        sensors?.close()
        sound?.close()
        talk?.close()
        button?.close()
        pulse?.close()
        if (wake.isHeld) wake.release()
        listening = false
    }

    // The screen was swiped away. The recording goes on.
    override fun onTaskRemoved(rootIntent: Intent?) = Unit

    override fun onDestroy() {
        close()
        thread.quitSafely()
        super.onDestroy()
    }

    companion object {
        private const val ID = 1
        const val ALERT_ID = 2

        fun intent(context: Context, action: String): Intent =
            Intent(context, TrackService::class.java).setAction(action)

        fun open(context: Context, screen: String): PendingIntent = PendingIntent.getActivity(
            context,
            screen.hashCode(),
            Intent(context, Screen::class.java).putExtra("open", screen).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        /** Tells that a run waits. A tap brings the app to the front, which may use the position again. */
        fun interrupted(context: Context) {
            val note = Notification.Builder(context, App.ALERT)
                .setSmallIcon(R.drawable.ic_track)
                .setContentTitle(context.getString(R.string.interrupted_yours))
                .setContentText(context.getString(R.string.interrupted_go_on))
                .setContentIntent(open(context, "live"))
                .setAutoCancel(true)
                .build()
            context.getSystemService(NotificationManager::class.java).notify(ALERT_ID, note)
        }
    }
}
