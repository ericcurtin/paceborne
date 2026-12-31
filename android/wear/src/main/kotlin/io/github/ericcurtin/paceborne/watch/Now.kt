// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne.watch

import android.os.SystemClock

/** What the watch knows now. Used on the main thread only. */
object Now {
    /** Empty while no phone is there. */
    var phase = ""
        private set
    var title = ""
        private set
    var values = emptyList<String>()
        private set
    /** What matters most now: what is left of a step, the next turn, the gap in a race. */
    var hints = emptyList<String>()
        private set
    /** Whether others see where I am, or null when it cannot be begun here. */
    var shown: Boolean? = null
        private set
    /** Beats per minute, or 0. */
    var heart = 0
    /** Why the watch cannot be found, or empty. */
    var trouble = ""
    private var seconds = 0L
    private var heard = 0L
    var changed: () -> Unit = {}

    val isOn get() = phase == "running" || phase == "resting" || phase == "paused"

    /** The phone says something every few seconds. */
    val isAway get() = SystemClock.elapsedRealtime() - heard > 15_000

    /** Longer than a phone is likely to be out of reach. */
    val isLost get() = SystemClock.elapsedRealtime() - heard > 900_000

    /** The first line is the phase, then the seconds of motion, the title and the values. One with `>` is a hint, `@` says whether others see the place. */
    fun take(text: String) {
        val lines = text.split('\n')
        heard = SystemClock.elapsedRealtime()
        phase = lines[0]
        seconds = lines.getOrNull(1)?.toLongOrNull() ?: 0
        title = lines.getOrElse(2) { "" }
        val (about, more) = lines.drop(3).partition { it.startsWith("@") }
        shown = about.firstOrNull()?.let { it == "@on" }
        val (first, rest) = more.partition { it.startsWith(">") }
        hints = first.map { it.drop(1) }
        values = rest
        changed()
    }

    fun gone() {
        phase = ""
        changed()
    }

    /** The clock goes on between two messages, and when the phone is out of reach for a while. */
    fun clock(): String {
        val more = if (phase == "running") (SystemClock.elapsedRealtime() - heard) / 1000 else 0
        val s = seconds + more
        return if (s >= 3600) String.format("%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60)
        else String.format("%d:%02d", s / 60, s % 60)
    }
}
