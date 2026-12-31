// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

/** The Rust library. Everything that decides anything is on the other side. */
object Native {
    init {
        System.loadLibrary("paceborne")
    }

    // The process of the screen.

    @JvmStatic external fun attach(dir: String, bridge: Class<*>)

    /** Something happened that the screen should know, as JSON. */
    @JvmStatic external fun event(json: String)

    /** Health records that were read, as JSON. True when they were stored. */
    @JvmStatic external fun health(dir: String, json: String): Boolean

    /** Brings glance.json, the numbers of the widgets, up to date. */
    @JvmStatic external fun glance(dir: String): Boolean

    /** Writes down a glass of water, and the numbers of the widgets anew. */
    @JvmStatic external fun drink(dir: String): Boolean

    // The process of the recording.

    /** Begins the run that the screen has written to the data folder. */
    @JvmStatic external fun begin(dir: String): Boolean

    /** Goes on with a run that was cut off. */
    @JvmStatic external fun resume(dir: String): Boolean

    /** The devices and settings of this run, as JSON. */
    @JvmStatic external fun launch(dir: String): String

    /** Lines of this run without a recorded voice, as JSON. */
    @JvmStatic external fun unrecorded(): String

    @JvmStatic external fun fix(ms: Long, lat: Double, lon: Double, alt: Double, accuracy: Float, speed: Float)

    @JvmStatic external fun steps(count: Int)

    @JvmStatic external fun pressure(hpa: Float)

    /** A value from a Bluetooth sensor; the short number names the characteristic. */
    @JvmStatic external fun bytes(address: String, characteristic: Int, value: ByteArray)

    /** 0 searching, 1 connected, 2 lost. */
    @JvmStatic external fun device(address: String, name: String, state: Int)

    /** pause, resume, lap, finish, or press: with how often the button of the headset was pressed */
    @JvmStatic external fun command(name: String)

    /** Once a second. Returns what to show and to do, as JSON. */
    @JvmStatic external fun tick(): String

    /** 48,000 frames a second, left and right in turn. False when there is nothing to play. */
    @JvmStatic external fun fill(buffer: ShortArray): Boolean

    @JvmStatic external fun hold(held: Boolean)
}
