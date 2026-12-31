// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.content.Context
import android.content.Intent
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Handler
import android.view.KeyEvent
import androidx.core.content.IntentCompat

/** The button of a headset, for as long as the recording has a use for it. Otherwise the music keeps it. */
class HeadsetButton(context: Context, private val handler: Handler) {
    private var presses = 0
    private val tell = Runnable {
        Native.command("press:$presses")
        presses = 0
    }

    private val session = MediaSession(context, "paceborne").apply {
        setCallback(object : MediaSession.Callback() {
            override fun onMediaButtonEvent(intent: Intent): Boolean {
                val event = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_KEY_EVENT, KeyEvent::class.java) ?: return false
                val times = when (event.keyCode) {
                    KeyEvent.KEYCODE_HEADSETHOOK, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE,
                    KeyEvent.KEYCODE_MEDIA_PLAY, KeyEvent.KEYCODE_MEDIA_PAUSE -> 1
                    // What many earbuds make of two presses.
                    KeyEvent.KEYCODE_MEDIA_NEXT -> 2
                    else -> return false
                }
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) count(times)
                return true
            }
        }, handler)
        val actions = PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_PLAY or
            PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT
        // The system gives the button to a session that plays.
        setPlaybackState(PlaybackState.Builder().setActions(actions).setState(PlaybackState.STATE_PLAYING, 0, 1f).build())
    }

    private fun count(times: Int) {
        presses += times
        handler.removeCallbacks(tell)
        handler.postDelayed(tell, 500)
    }

    fun want(on: Boolean) {
        if (session.isActive != on) session.isActive = on
    }

    fun close() {
        handler.removeCallbacks(tell)
        session.release()
    }
}
