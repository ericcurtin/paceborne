// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import java.io.File

class App : Application() {
    override fun onCreate() {
        super.onCreate()
        if (getProcessName() == packageName) Widgets.shortcuts(this)
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(TRACK, getString(R.string.recording), NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = getString(R.string.recording_about)
                setShowBadge(false)
                setSound(null, null)
            },
        )
        manager.deleteNotificationChannel("track")
        manager.createNotificationChannel(
            NotificationChannel(ALERT, getString(R.string.interrupted), NotificationManager.IMPORTANCE_HIGH).apply {
                description = getString(R.string.interrupted_about)
            },
        )
        manager.createNotificationChannel(
            NotificationChannel(REMIND, getString(R.string.reminders), NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = getString(R.string.reminders_about)
            },
        )
        manager.createNotificationChannel(
            NotificationChannel(NIGHT, getString(R.string.night), NotificationManager.IMPORTANCE_LOW).apply {
                description = getString(R.string.night_about)
                setShowBadge(false)
            },
        )
        // The service plays the sound itself, louder and louder.
        manager.createNotificationChannel(
            NotificationChannel(WAKE, getString(R.string.alarm), NotificationManager.IMPORTANCE_HIGH).apply {
                description = getString(R.string.alarm_about)
                setSound(null, null)
            },
        )
        manager.createNotificationChannel(
            NotificationChannel(PLAY, getString(R.string.listening), NotificationManager.IMPORTANCE_LOW).apply {
                description = getString(R.string.listening_about)
                setShowBadge(false)
            },
        )
        manager.createNotificationChannel(
            NotificationChannel(CARD, getString(R.string.card), NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = getString(R.string.card_about)
                setShowBadge(false)
                setSound(null, null)
            },
        )
    }

    companion object {
        /** Without a sound, but not of low importance: Android keeps those off the lock screen. */
        const val TRACK = "live"
        const val ALERT = "alert"
        const val REMIND = "remind"
        const val NIGHT = "night"
        const val WAKE = "wake"
        const val CARD = "card"
        const val PLAY = "play"

        /** Copies the coach's voice out of the package once for each version, in place of whatever voices were there. */
        fun unpackVoices(context: Context) {
            val dir = File(context.filesDir, "voices").apply { mkdirs() }
            val mark = File(dir, "version")
            if (mark.isFile && mark.readText() == BuildConfig.VERSION_NAME) return
            val inside = context.assets.list("").orEmpty().filter { it.endsWith(".pack") }
            for (name in inside) {
                val part = File(dir, "$name.part")
                context.assets.open(name).use { from -> part.outputStream().use { from.copyTo(it) } }
                part.renameTo(File(dir, name))
            }
            dir.listFiles().orEmpty().filter { it.name !in inside }.forEach { it.deleteRecursively() }
            mark.writeText(BuildConfig.VERSION_NAME)
        }
    }
}
