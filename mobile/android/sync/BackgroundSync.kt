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
    // JNI boot-time guard (v2.9.1 device logcat): a BOOT_COMPLETED WorkManager
    // worker can start this process with NO Activity ever running, and Tauri only
    // loads libvalkyriessh_gui.so through the Activity path — so SyncWorker's
    // nativeRunOnce dies with UnsatisfiedLinkError on a boot-received sync.
    // System.loadLibrary is idempotent per classloader: when Tauri already loaded
    // the library (normal launch), this is a no-op; on the headless path it runs
    // from this object's <clinit>, i.e. BEFORE any external fun can be linked.
    // Deliberately NOT wrapped in runCatching — #251 forbids silent failures: if
    // the library cannot load, crash loudly here at init instead of surfacing an
    // opaque UnsatisfiedLinkError on a device months later.
    init {
        System.loadLibrary("valkyriessh_gui")
    }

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
