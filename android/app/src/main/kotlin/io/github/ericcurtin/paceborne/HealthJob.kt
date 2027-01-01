// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.PersistableBundle

/** Reads new health records and the step counter every quarter of an hour, the shortest time that Android allows. */
class HealthJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        val health = { Health.read(applicationContext, false) { jobFinished(params, false) } }
        when {
            !params.extras.getBoolean(STEPS) -> health()
            params.extras.getBoolean(HEALTH) -> Steps.look(this, health)
            else -> Steps.look(this) { jobFinished(params, false) }
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean = true

    companion object {
        private const val ID = 7
        private const val EVERY = 15 * 60 * 1000L
        private const val HEALTH = "health"
        private const val STEPS = "steps"

        fun counts(context: Context) =
            context.getSystemService(JobScheduler::class.java).getPendingJob(ID)?.extras?.getBoolean(STEPS) == true

        fun plan(context: Context, health: Boolean, steps: Boolean) {
            val scheduler = context.getSystemService(JobScheduler::class.java)
            if (!health && !steps) return scheduler.cancel(ID)
            val now = scheduler.getPendingJob(ID)
            // Older versions had planned it once an hour, and without the steps.
            if (now?.intervalMillis == EVERY && now.extras.getBoolean(HEALTH) == health && now.extras.getBoolean(STEPS) == steps) return
            val parts = PersistableBundle().apply { putBoolean(HEALTH, health); putBoolean(STEPS, steps) }
            val job = JobInfo.Builder(ID, ComponentName(context, HealthJob::class.java))
                .setPeriodic(EVERY)
                .setExtras(parts)
                .setRequiresBatteryNotLow(true)
                .setPersisted(true)
                .build()
            scheduler.schedule(job)
        }
    }
}
