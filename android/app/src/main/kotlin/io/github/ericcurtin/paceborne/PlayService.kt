// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import org.json.JSONObject

/**
 * Stands for what the page plays. Without it Android lets no sound begin once the screen is dark, so a
 * guided session would end after its first part. The page does all the playing and hears of the buttons here.
 */
class PlayService : Service() {
    private val handler = Handler(Looper.getMainLooper())
    private val rest = Runnable { end() }
    private lateinit var session: MediaSession

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        running = this
        session = MediaSession(this, "paceborne-play").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = tell("play")
                override fun onPause() = tell("pause")
                override fun onSkipToNext() = tell("next")
                override fun onStop() = tell("stop")
            }, handler)
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        intent?.action?.let { tell(it) }
        intent?.getStringExtra("what")?.let { show(JSONObject(it)) }
        // It has to be shown once even when it ended before it began.
        if (!wanted) end()
        return START_NOT_STICKY
    }

    private fun show(what: JSONObject) {
        val playing = what.getBoolean("on")
        val more = what.getBoolean("more")
        session.setMetadata(
            MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, what.getString("title"))
                .putString(MediaMetadata.METADATA_KEY_ARTIST, what.getString("text")).build(),
        )
        var actions = PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_STOP or PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PLAY_PAUSE
        if (more) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT
        val state = if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED
        session.setPlaybackState(
            PlaybackState.Builder().setActions(actions)
                .setState(state, PlaybackState.PLAYBACK_POSITION_UNKNOWN, if (playing) 1f else 0f).build(),
        )
        session.isActive = true
        val note = note(what.getString("title"), what.getString("text"), playing, more)
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(ID, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } else {
            startForeground(ID, note)
        }
        handler.removeCallbacks(rest)
        if (!playing) handler.postDelayed(rest, 600_000)
    }

    private fun note(title: String, text: String, playing: Boolean, more: Boolean): Notification {
        val builder = Notification.Builder(this, App.PLAY)
            .setSmallIcon(R.drawable.ic_track)
            .setContentTitle(title)
            .setContentText(text)
            .setShowWhen(false)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(
                PendingIntent.getActivity(this, ID, packageManager.getLaunchIntentForPackage(packageName)!!, PendingIntent.FLAG_IMMUTABLE),
            )
        if (Build.VERSION.SDK_INT >= 31) builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        when {
            playing -> builder.addAction(button(android.R.drawable.ic_media_pause, getString(R.string.pause), "pause"))
            else -> builder.addAction(button(android.R.drawable.ic_media_play, getString(R.string.play), "play"))
        }
        if (more) builder.addAction(button(android.R.drawable.ic_media_next, getString(R.string.play_next), "next"))
        return builder.setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0)).build()
    }

    private fun button(icon: Int, title: String, action: String) = Notification.Action.Builder(
        Icon.createWithResource(this, icon), title,
        PendingIntent.getService(this, action.hashCode(), Intent(this, PlayService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE),
    ).build()

    private fun tell(button: String) = Native.event(JSONObject().put("player", button).toString())

    private fun end() {
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        running = null
        handler.removeCallbacks(rest)
        session.release()
        super.onDestroy()
    }

    companion object {
        private const val ID = 31

        @Volatile
        private var running: PlayService? = null

        @Volatile
        private var wanted = false

        /** Nothing ends it. */
        fun set(context: Context, what: JSONObject?) {
            wanted = what != null
            if (what == null) {
                running?.let { service -> service.handler.post { if (!wanted) service.end() } }
                return
            }
            // In the dark it may go on, but not begin.
            running?.let { service ->
                service.handler.post { if (running === service) service.show(what) }
                return
            }
            try {
                context.startForegroundService(Intent(context, PlayService::class.java).putExtra("what", what.toString()))
            } catch (_: IllegalStateException) {
                // Begun while the app was not in front. The sound then plays for as long as Android lets it.
            }
        }
    }
}
