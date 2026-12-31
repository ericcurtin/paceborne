// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.os.Handler
import android.os.Process

/** Plays what Rust mixes, and only then holds the sound device and lowers other sound. */
class Sound(private val context: Context, private val handler: Handler, private val other: String) {
    private val manager = context.getSystemService(AudioManager::class.java)
    private var thread: Thread? = null
    @Volatile private var closed = false

    private val attributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
        .build()

    // A call holds the story; it goes on where it was when the call ends.
    private val focus = AudioFocusRequest.Builder(
        when (other) {
            // The app plays music itself, so the other player ends.
            "own" -> AudioManager.AUDIOFOCUS_GAIN
            "pause" -> AudioManager.AUDIOFOCUS_GAIN_TRANSIENT
            else -> AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK
        },
    ).setAudioAttributes(attributes).setWillPauseWhenDucked(false).setOnAudioFocusChangeListener({ change ->
        when (change) {
            AudioManager.AUDIOFOCUS_GAIN -> {
                lent = false
                Native.hold(false)
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                lent = true
                Native.hold(true)
            }
            AudioManager.AUDIOFOCUS_LOSS -> {
                lent = false
                Native.hold(true)
                wait = true
            }
        }
    }, handler).build()

    /** The focus comes back after the call, but only to somebody who did not give it up. */
    @Volatile private var lent = false

    /** The focus was taken for good, so it has to be asked for again. */
    private var wait = false

    /** Without headphones the story would talk to the whole street. */
    private val unplugged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            Native.hold(true)
            if (lent) {
                lent = false
                manager.abandonAudioFocusRequest(focus)
            }
        }
    }

    init {
        context.registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
    }

    /** Called once a second with the wish of the mixer. */
    fun want(sound: Boolean) {
        if (wait && manager.mode == AudioManager.MODE_NORMAL) {
            wait = false
            Native.hold(false)
        }
        if (!sound || thread?.isAlive == true || closed) return
        // During a call the system refuses, and it is asked again a second later.
        if (other != "mix" && manager.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return
        lent = false
        thread = Thread({ play() }, "sound").apply { start() }
    }

    private fun play() {
        Process.setThreadPriority(Process.THREAD_PRIORITY_AUDIO)
        val format = AudioFormat.Builder().setSampleRate(RATE).setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build()
        val least = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT)
        val track = AudioTrack.Builder().setAudioAttributes(attributes).setAudioFormat(format)
            .setBufferSizeInBytes(maxOf(least, RATE * 4 / 2)).build()
        val buffer = ShortArray(RATE / 10 * 2)
        track.play()
        var quiet = 0
        // Half a second of silence at the end lets the last words out of the buffer.
        while (!closed && quiet < 6) {
            quiet = if (Native.fill(buffer)) 0 else quiet + 1
            if (track.write(buffer, 0, buffer.size) < 0) break
        }
        track.stop()
        track.release()
        if (other != "mix" && !lent) manager.abandonAudioFocusRequest(focus)
    }

    fun close() {
        closed = true
        thread?.join(1500)
        context.unregisterReceiver(unplugged)
        manager.abandonAudioFocusRequest(focus)
    }

    companion object {
        const val RATE = 48_000
    }
}
