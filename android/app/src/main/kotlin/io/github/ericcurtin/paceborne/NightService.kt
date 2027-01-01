// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.Manifest
import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.media.RingtoneManager
import android.media.ToneGenerator
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.text.DateFormat
import java.util.Date
import kotlin.concurrent.thread

/** Measures a night beside the bed and wakes in the morning. It has its own process and needs no screen. */
class NightService : Service(), SensorEventListener {
    private val thread = HandlerThread("night")
    private lateinit var handler: Handler
    private lateinit var wake: PowerManager.WakeLock
    private var running = false

    /** It only rings, because the file of the night could not be read. */
    private var blind = false
    private var moved = 0L
    private var alarm = 0L
    private var shown = ""
    private var player: MediaPlayer? = null
    private var tone: ToneGenerator? = null

    @Volatile private var hearing = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        thread.start()
        handler = Handler(thread.looper)
        wake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "paceborne:night")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action ?: "resume"
        val microphone = try {
            foreground(action == "begin")
        } catch (_: IllegalStateException) {
            // Started again from the background, which this system does not allow. The alarm clock of
            // the phone still has its time.
            stopSelf()
            return START_NOT_STICKY
        }
        handler.post {
            shown = ""
            if (!running) start(microphone, action)
            when (action) {
                "stop" -> if (running) {
                    Native.nightStop(filesDir.path, System.currentTimeMillis())
                    finish()
                }
                "snooze" -> if (blind) {
                    finish(System.currentTimeMillis() + 540_000)
                } else if (running) {
                    Native.nightSnooze(filesDir.path, System.currentTimeMillis())
                    look()
                }
                "ring" -> if (running && !blind) look()
            }
        }
        return START_STICKY
    }

    /** True when the microphone may be used, which the system only allows from an open app. */
    private fun foreground(opened: Boolean): Boolean {
        val note = note(getString(R.string.night_beside))
        val health = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_HEALTH else 0
        if (Build.VERSION.SDK_INT < 30) {
            startForeground(ID, note)
            return has(Manifest.permission.RECORD_AUDIO)
        }
        if (hearing || (opened && has(Manifest.permission.RECORD_AUDIO))) {
            try {
                startForeground(ID, note, health or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
                return true
            } catch (_: SecurityException) {
                // Everything else is still measured.
            }
        }
        startForeground(ID, note, health)
        return false
    }

    private fun has(name: String) = checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("WakelockTimeout")
    private fun start(microphone: Boolean, action: String) {
        val night = JSONObject(Native.nightStart(filesDir.path, System.currentTimeMillis()))
        if (!night.optBoolean("ready")) {
            // Whatever happened to the file, an alarm that was set has to wake.
            if (action == "ring") {
                running = true
                blind = true
                wake.acquire()
                ring()
                handler.postDelayed({ if (running) finish() }, 600_000)
            } else {
                set(0)
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
            }
            return
        }
        running = true
        wake.acquire()
        val manager = getSystemService(SensorManager::class.java)
        manager.getDefaultSensor(Sensor.TYPE_ACCELEROMETER)?.let {
            manager.registerListener(this, it, 100_000, 30_000_000, handler)
        }
        manager.getDefaultSensor(Sensor.TYPE_LIGHT)?.let {
            manager.registerListener(this, it, 5_000_000, 30_000_000, handler)
        }
        val screens = IntentFilter(Intent.ACTION_USER_PRESENT).apply { addAction(Intent.ACTION_SCREEN_OFF) }
        registerReceiver(screen, screens, null, handler)
        if (getSystemService(PowerManager::class.java).isInteractive && action == "begin") {
            Native.nightScreen(System.currentTimeMillis(), true)
        }
        if (microphone && night.optBoolean("sound")) hear()
        handler.post(turn)
    }

    private val turn = object : Runnable {
        override fun run() {
            if (!running) return
            handler.postDelayed(this, 20_000)
            look()
        }
    }

    /** Asks what is to be done now. */
    private fun look() {
        val now = JSONObject(Native.nightTick(filesDir.path, System.currentTimeMillis()))
        if (now.optBoolean("over")) return finish()
        set(now.optLong("alarm"))
        val rings = now.optBoolean("ringing")
        if (rings && player == null) ring()
        if (!rings && player != null) quiet()
        show(rings, now.optLong("rang"))
    }

    private fun set(at: Long) {
        if (at == alarm && at != 0L) return
        alarm = at
        clock(this, at)
    }

    private fun ring() {
        val use = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()
        val kinds = listOf(RingtoneManager.TYPE_ALARM, RingtoneManager.TYPE_RINGTONE, RingtoneManager.TYPE_NOTIFICATION)
        player = kinds.firstNotNullOfOrNull { kind ->
            val sound = RingtoneManager.getDefaultUri(kind) ?: return@firstNotNullOfOrNull null
            val player = MediaPlayer()
            try {
                player.setAudioAttributes(use)
                player.setDataSource(this, sound)
                player.isLooping = true
                player.prepare()
                player.setVolume(0.1f, 0.1f)
                player.start()
                player
            } catch (_: Exception) {
                player.release()
                null
            }
        } ?: MediaPlayer().also {
            // No sound of the phone can be played. An alarm must be heard all the same.
            tone = try { ToneGenerator(AudioManager.STREAM_ALARM, 90).apply { startTone(ToneGenerator.TONE_SUP_RINGTONE) } } catch (_: RuntimeException) { null }
        }
        louder(player, 1)
        @Suppress("DEPRECATION")
        (getSystemService(VIBRATOR_SERVICE) as Vibrator)
            .vibrate(VibrationEffect.createWaveform(longArrayOf(1000, 400, 600, 400, 1600), 0), use)
        rings = true
        show(true)
    }

    /** From low to full within half a minute. */
    private fun louder(ringing: MediaPlayer?, step: Int) {
        if (ringing == null || ringing !== player || step > 10) return
        ringing.setVolume(step / 10f, step / 10f)
        handler.postDelayed({ louder(ringing, step + 1) }, 3_000)
    }

    private fun quiet() {
        player?.release()
        player = null
        tone?.release()
        tone = null
        @Suppress("DEPRECATION")
        (getSystemService(VIBRATOR_SERVICE) as Vibrator).cancel()
        rings = false
        getSystemService(NotificationManager::class.java).cancel(CALL)
        WakeActivity.close()
    }

    /** The sound stays in the memory of this process, a tenth of a second at a time. */
    @SuppressLint("MissingPermission")
    private fun hear() {
        hearing = true
        thread(name = "ears") {
            val least = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
            val recorder = try {
                AudioRecord(
                    MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT, maxOf(least, RATE * 2),
                )
            } catch (_: Exception) {
                hearing = false
                return@thread
            }
            try {
                recorder.startRecording()
                val frame = ShortArray(RATE / 10)
                while (hearing && recorder.read(frame, 0, frame.size) == frame.size) {
                    Native.nightSound(System.currentTimeMillis(), frame, RATE)
                }
            } catch (_: IllegalStateException) {
                // No microphone, or another app holds it.
            } finally {
                recorder.release()
                hearing = false
            }
        }
    }

    override fun onSensorChanged(event: SensorEvent) {
        val ms = System.currentTimeMillis() - (SystemClock.elapsedRealtimeNanos() - event.timestamp) / 1_000_000
        when (event.sensor.type) {
            Sensor.TYPE_LIGHT -> Native.nightLight(ms, event.values[0])
            // Some phones send far more often than asked.
            Sensor.TYPE_ACCELEROMETER -> if (event.timestamp - moved > 80_000_000) {
                moved = event.timestamp
                val g = SensorManager.GRAVITY_EARTH
                Native.nightMove(ms, event.values[0] / g, event.values[1] / g, event.values[2] / g)
            }
        }
    }

    override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit

    private val screen = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) =
            Native.nightScreen(System.currentTimeMillis(), intent.action == Intent.ACTION_USER_PRESENT)
    }

    /** The system redraws a notification at some cost, so only when the text has changed. */
    private fun show(rings: Boolean, rang: Long = 0) {
        val time = { at: Long -> DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(at)) }
        val text = when {
            rings -> getString(R.string.alarm_rings)
            alarm != 0L -> getString(R.string.alarm_latest, time(alarm))
            rang != 0L -> getString(R.string.alarm_rang, time(rang))
            else -> getString(R.string.alarm_none)
        }
        if (text == shown) return
        shown = text
        val manager = getSystemService(NotificationManager::class.java)
        manager.notify(ID, note(text))
        if (rings) manager.notify(CALL, call())
    }

    private fun note(text: String): Notification {
        val builder = Notification.Builder(this, App.NIGHT)
            .setSmallIcon(R.drawable.ic_track)
            .setContentTitle(getString(R.string.night))
            .setContentText(text)
            .setOngoing(true)
            .setShowWhen(false)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(TrackService.open(this, SCREEN))
        if (Build.VERSION.SDK_INT >= 31) builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        return builder.build()
    }

    /** The system opens a screen only for a new notification, so the alarm has one of its own. */
    private fun call(): Notification {
        val page = PendingIntent.getActivity(
            this, 0, Intent(this, WakeActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, App.WAKE)
            .setSmallIcon(R.drawable.ic_track)
            .setContentTitle(getString(R.string.alarm_up))
            .setContentText(getString(R.string.alarm_morning))
            .setCategory(Notification.CATEGORY_ALARM)
            .setOngoing(true)
            .setShowWhen(false)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(page)
            .setFullScreenIntent(page, true)
            .setDeleteIntent(command("snooze"))
            .addAction(Notification.Action.Builder(null, getString(R.string.alarm_stop), command("stop")).build())
            .addAction(Notification.Action.Builder(null, getString(R.string.alarm_more), command("snooze")).build())
            .build()
    }

    private fun command(action: String) = command(this, action)

    private fun finish(again: Long = 0) {
        set(again)
        close()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    private fun close() {
        quiet()
        hearing = false
        if (!running) return
        running = false
        getSystemService(SensorManager::class.java).unregisterListener(this)
        try {
            unregisterReceiver(screen)
        } catch (_: IllegalArgumentException) {
            // It was only ringing.
        }
        if (wake.isHeld) wake.release()
    }

    // The screen was swiped away. The night goes on.
    override fun onTaskRemoved(rootIntent: Intent?) = Unit

    override fun onDestroy() {
        close()
        thread.quitSafely()
        super.onDestroy()
    }

    companion object {
        private const val ID = 30
        private const val CALL = 33

        @Volatile var rings = false
            private set

        private const val RATE = 16_000
        private const val SCREEN = "night"

        fun intent(context: Context, action: String): Intent =
            Intent(context, NightService::class.java).setAction(action)

        private fun command(context: Context, action: String) = PendingIntent.getForegroundService(
            context, action.hashCode(), intent(context, action), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        /** The alarm clock of the phone calls even when this service is gone. It also takes back an old time. */
        private fun clock(context: Context, at: Long) {
            val manager = context.getSystemService(AlarmManager::class.java)
            val call = command(context, "ring")
            val kept = File(context.filesDir, "night.alarm")
            if (at == 0L) {
                kept.delete()
                return manager.cancel(call)
            }
            try {
                kept.writeText(at.toString())
            } catch (_: IOException) {
                // Only needed after a restart of the phone.
            }
            try {
                manager.setAlarmClock(AlarmManager.AlarmClockInfo(at, TrackService.open(context, SCREEN)), call)
            } catch (_: SecurityException) {
                // Android 12 lets people take the right away. This service then rings by its own clock.
            }
        }

        /** After a restart, when the phone has forgotten its alarms. */
        fun again(context: Context) {
            if (!File(context.filesDir, "night.jsonl").isFile) return
            try {
                File(context.filesDir, "night.alarm").readText().toLongOrNull()?.let { clock(context, it) }
            } catch (_: IOException) {
                // No alarm was set.
            }
            try {
                context.startForegroundService(intent(context, "resume"))
            } catch (_: IllegalStateException) {
                // Not allowed just now. The alarm clock starts it at its time.
            }
        }
    }
}
