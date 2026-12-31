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
            NotificationChannel(TRACK, "Recording", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "Time and distance while an activity is recorded"
                setShowBadge(false)
                setSound(null, null)
            },
        )
        manager.deleteNotificationChannel("track")
        manager.createNotificationChannel(
            NotificationChannel(ALERT, "Recording was interrupted", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "Shown when the phone stopped a recording that can go on"
            },
        )
        manager.createNotificationChannel(
            NotificationChannel(REMIND, "Reminders", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "The reminders that you switched on"
            },
        )
        manager.createNotificationChannel(
            NotificationChannel(CARD, "Emergency card", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "The card on the lock screen, when you switched it on"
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
        const val CARD = "card"

        /** Copies the voices out of the package once for each version. */
        fun unpackVoices(context: Context) {
            val dir = File(context.filesDir, "voices").apply { mkdirs() }
            val mark = File(dir, "version")
            if (mark.isFile && mark.readText() == BuildConfig.VERSION_NAME) return
            for (name in context.assets.list("").orEmpty().filter { it.endsWith(".pack") }) {
                // Packs of the app come first in the order of names, downloaded ones win over them.
                val to = File(dir, "0-$name")
                val part = File(dir, "$name.part")
                context.assets.open(name).use { from -> part.outputStream().use { from.copyTo(it) } }
                part.renameTo(to)
            }
            mark.writeText(BuildConfig.VERSION_NAME)
        }
    }
}
