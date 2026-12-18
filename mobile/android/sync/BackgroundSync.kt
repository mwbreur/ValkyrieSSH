package dev.valkyruessh.mobile

import android.content.Context
import android.util.Log
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import java.util.concurrent.TimeUnit

/**
 * Issue #169 remainder / tracking #182 — durable OS-scheduled background cloud sync.
 *
 * The in-process timer (issue #99) dies when Android suspends or kills the app; this
 * schedules the same rounds through WorkManager, which survives process death and
 * reboots. Design split: Rust owns EVERY decision (config gates, cadence, key
 * sealing — see crates/valkyriessh-gui/src/headless.rs); Kotlin is a thin trigger.
 *
 * OS floor: WorkManager's minimum periodic interval is 15 minutes; the worker
 * self-throttles to the user's configured cadence inside `nativeRunOnce`, so a
 * shorter setting simply means "at least this often". Rounds are network-gated and
 * never run without the user's cloud-sync settings being enabled.
 */
object BackgroundSync {
    private const val TAG = "VSK-SYNC"
    private const val WORK_NAME = "vsk-periodic-work-name"

    /** Runs one headless round and returns 0=skipped, 1=ran, 2=failed. */
    @JvmStatic
    external fun nativeRunOnce(): Int

    /** Idempotent: enqueueUniquePeriodicWork(KEEP) dedupes across restarts. */
    fun schedule(context: Context) {
        val request = PeriodicWorkRequestBuilder<SyncWorker>(15, TimeUnit.MINUTES)
            .setConstraints(
                Constraints.Builder()
                    .setRequiredNetworkType(NetworkType.CONNECTED)
                    .build(),
            )
            .build()
        WorkManager.getInstance(context.applicationContext)
            .enqueueUniquePeriodicWork(WORK_NAME, ExistingPeriodicWorkPolicy.KEEP, request)
        Log.i(TAG, "periodic work scheduled (15 min OS floor; worker self-throttles)")
    }
}
