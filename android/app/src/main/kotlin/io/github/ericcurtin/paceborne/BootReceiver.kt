// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import java.io.File

/** After a restart of the phone the position may not be used in the background, so somebody has to tap. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (File(context.filesDir, "run.journal").isFile) TrackService.interrupted(context)
        NightService.again(context)
        if (HealthJob.counts(context)) goAsync().let { Steps.look(context, it::finish) }
    }
}
