// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.Manifest
import android.annotation.SuppressLint
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Bundle
import android.os.Looper
import org.json.JSONObject

/**
 * Looks for the position before a start, so that a recording begins with a good one. Only while the
 * page that asked for it is on the screen. All calls come on the main thread.
 */
object Place : LocationListener {
    private var wanted = false
    private var on = false

    fun want(activity: MainActivity, want: Boolean) {
        wanted = want
        set(activity, want)
    }

    /** The app came to the front or left it. */
    fun front(activity: MainActivity, front: Boolean) = set(activity, front && wanted)

    @SuppressLint("MissingPermission")
    private fun set(activity: MainActivity, want: Boolean) {
        if (want == on) return
        val manager = activity.applicationContext.getSystemService(LocationManager::class.java)
        if (!want) {
            manager.removeUpdates(this)
            on = false
            return
        }
        if (!activity.has(Manifest.permission.ACCESS_FINE_LOCATION)) return
        if (!manager.allProviders.contains(LocationManager.GPS_PROVIDER)) return
        manager.requestLocationUpdates(LocationManager.GPS_PROVIDER, 1000, 0f, this, Looper.getMainLooper())
        on = true
    }

    override fun onLocationChanged(location: Location) {
        // Only how good it is goes to the page.
        val accuracy = if (location.hasAccuracy()) location.accuracy.toDouble() else 30.0
        Native.event(JSONObject().put("located", accuracy).toString())
    }

    @Deprecated("For Android 9 and 10, which call it")
    override fun onStatusChanged(provider: String?, status: Int, extras: Bundle?) = Unit

    override fun onProviderEnabled(provider: String) = Unit

    override fun onProviderDisabled(provider: String) = Unit
}
