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

    /** What the step counter shows, and how often and when the phone was started. True when there are new steps. */
    @JvmStatic external fun counted(dir: String, ms: Long, total: Long, bootMs: Long, boots: Int): Boolean

    /** Brings glance.json, the numbers of the widgets, up to date. */
    @JvmStatic external fun glance(dir: String): Boolean

    /** Writes down a glass of water, and the numbers of the widgets anew. */
    @JvmStatic external fun drink(dir: String): Boolean

    /** The digits of the barcode in a grey picture. Empty when there is none. */
    @JvmStatic external fun barcode(grey: ByteArray, width: Int, height: Int, stride: Int): String

    // The process of the recording.

    /** Begins the run that the screen has written to the data folder. */
    @JvmStatic external fun begin(dir: String): Boolean

    /** Puts a run away that was thrown away or has ended. False when one is still on. */
    @JvmStatic external fun room(): Boolean

    /** Goes on with a run that was cut off. */
    @JvmStatic external fun resume(dir: String): Boolean

    /** The devices and settings of this run, as JSON. */
    @JvmStatic external fun launch(dir: String): String

    /** Lines of this run without a recorded voice, as JSON. */
    @JvmStatic external fun unrecorded(): String

    @JvmStatic external fun fix(ms: Long, lat: Double, lon: Double, alt: Double, accuracy: Float, speed: Float)

    @JvmStatic external fun steps(count: Int)

    /** The acceleration, from a phone without a step sensor. */
    @JvmStatic external fun moved(nanos: Long, x: Float, y: Float, z: Float)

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

    // The process of the night. Times are in milliseconds since 1970.

    /** Goes on with the night whose plan the screen has written to the data folder. Returns JSON. */
    @JvmStatic external fun nightStart(dir: String, ms: Long): String

    /** The acceleration in g. */
    @JvmStatic external fun nightMove(ms: Long, x: Float, y: Float, z: Float)

    @JvmStatic external fun nightLight(ms: Long, lux: Float)

    /** Somebody unlocked the phone, or the screen went dark. */
    @JvmStatic external fun nightScreen(ms: Long, on: Boolean)

    /** A tenth of a second of sound. It is measured and forgotten. */
    @JvmStatic external fun nightSound(ms: Long, samples: ShortArray, rate: Int)

    /** A few times a minute, and when the alarm clock goes off. Returns what to do, as JSON. */
    @JvmStatic external fun nightTick(dir: String, ms: Long): String

    @JvmStatic external fun nightSnooze(dir: String, ms: Long)

    @JvmStatic external fun nightStop(dir: String, ms: Long)
}
