// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.Manifest
import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener2
import android.hardware.SensorManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.provider.Settings

/**
 * The step counter of the phone, which counts by itself. It is asked for its number with every background
 * look and while the app is open. Nothing runs in between.
 */
object Steps : SensorEventListener2 {
    private const val PATIENCE = 3000L

    private val handler by lazy { Handler(HandlerThread("steps").apply { start() }.looper) }
    private val waiting = ArrayList<() -> Unit>()
    private var context: Context? = null
    private var on = false
    private var total = -1L

    fun may(context: Context) = Build.VERSION.SDK_INT < 29 ||
        context.checkSelfPermission(Manifest.permission.ACTIVITY_RECOGNITION) == PackageManager.PERMISSION_GRANTED

    /** Calls [done] in any case, on another thread. */
    fun look(context: Context, done: () -> Unit = {}) {
        val app = context.applicationContext
        handler.post {
            val manager = app.getSystemService(SensorManager::class.java)
            val sensor = manager.getDefaultSensor(Sensor.TYPE_STEP_COUNTER)
            if (sensor == null || !may(app)) return@post done()
            // It stays registered as long as the process lives: many phones count only for somebody who listens.
            // The numbers are gathered in the sensor, so the phone does not wake up for them.
            if (!on) on = manager.registerListener(this, sensor, SensorManager.SENSOR_DELAY_NORMAL, 600_000_000, handler)
            if (!on) return@post done()
            val first = waiting.isEmpty()
            waiting.add(done)
            if (!first) return@post
            manager.flush(this)
            this.context = app
            handler.postDelayed(answer, PATIENCE)
        }
    }

    /**
     * Android gives no value of a sensor to an app in the background, a job included. After an exact alarm it
     * does for some seconds. The alarm does not wake the phone.
     */
    fun lookSoon(context: Context) {
        val alarms = context.getSystemService(AlarmManager::class.java)
        if (Build.VERSION.SDK_INT >= 31 && !alarms.canScheduleExactAlarms()) return look(context)
        val call = PendingIntent.getBroadcast(context, 0, Intent(context, StepReceiver::class.java), PendingIntent.FLAG_IMMUTABLE)
        alarms.setExactAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME, SystemClock.elapsedRealtime(), call)
    }

    fun stop(context: Context) {
        handler.post {
            context.applicationContext.getSystemService(SensorManager::class.java).unregisterListener(this)
            on = false
            total = -1
        }
    }

    private fun keep(context: Context) {
        if (total < 0) return
        val now = System.currentTimeMillis()
        val boots = Settings.Global.getInt(context.contentResolver, Settings.Global.BOOT_COUNT, 0)
        val new = Native.counted(context.filesDir.path, now, total, now - SystemClock.elapsedRealtime(), boots)
        if (!new) return
        Native.event("{\"steps_counted\":true}")
        Widgets.renew(context, true)
    }

    private val answer = Runnable {
        context?.let(::keep)
        val all = waiting.toList()
        waiting.clear()
        all.forEach { it() }
    }

    override fun onSensorChanged(event: SensorEvent) {
        total = event.values[0].toLong()
    }

    override fun onFlushCompleted(sensor: Sensor?) {
        if (total < 0 || waiting.isEmpty()) return
        handler.removeCallbacks(answer)
        answer.run()
    }

    override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit
}

class StepReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = goAsync().let { Steps.look(context, it::finish) }
}
