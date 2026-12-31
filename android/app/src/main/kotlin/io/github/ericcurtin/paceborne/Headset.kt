// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.content.Context
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Handler
import android.os.SystemClock

/** The buttons of a headset, for the music or for the recording. */
class Headset(context: Context, handler: Handler, private val recording: Boolean) {
    private val session = MediaSession(context, "Paceborne")
    private var plays: Boolean? = null

    init {
        session.setCallback(object : MediaSession.Callback() {
            override fun onPlay() = press("resume", "music-go")
            override fun onPause() = press("pause", "music-stop")
            override fun onSkipToNext() = press("lap", "music-next")
        }, handler)
        session.isActive = true
    }

    private fun press(run: String, music: String) = Native.command(if (recording) run else music)

    /** Called once a second. The system turns one button into play or pause by what is shown here. */
    fun show(runs: Boolean, music: Boolean) {
        val now = if (recording) runs else music
        if (now == plays) return
        plays = now
        session.setPlaybackState(
            PlaybackState.Builder()
                .setActions(
                    PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                        PlaybackState.ACTION_SKIP_TO_NEXT,
                )
                .setState(
                    if (now) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                    PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1f, SystemClock.elapsedRealtime(),
                )
                .build(),
        )
    }

    fun close() = session.release()
}
