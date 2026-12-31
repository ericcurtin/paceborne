// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager

/** Which of its symbols the app shows on the home screen. */
object Symbol {
    private val names = mapOf("night" to "MainActivity", "dawn" to "Dawn", "day" to "Day", "forest" to "Forest", "plain" to "Plain")

    private fun part(context: Context, name: String) = ComponentName(context, "io.github.ericcurtin.paceborne.${names[name]}")

    private fun isOn(context: Context, name: String) = when (context.packageManager.getComponentEnabledSetting(part(context, name))) {
        PackageManager.COMPONENT_ENABLED_STATE_DEFAULT -> name == "night"
        PackageManager.COMPONENT_ENABLED_STATE_ENABLED -> true
        else -> false
    }

    fun chosen(context: Context) = names.keys.firstOrNull { isOn(context, it) } ?: "night"

    fun choose(context: Context, name: String) {
        if (name !in names || name == chosen(context)) return
        // The new one first, so that the app is never without a symbol.
        for (one in listOf(name) + (names.keys - name)) {
            val state = if (one == name) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            context.packageManager.setComponentEnabledSetting(part(context, one), state, PackageManager.DONT_KILL_APP)
        }
        Widgets.shortcuts(context)
    }
}
