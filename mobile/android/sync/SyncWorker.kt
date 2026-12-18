package dev.valkyruessh.mobile

import android.content.Context
import android.util.Log
import androidx.work.Worker
import androidx.work.WorkerParameters

/**
 * One WorkManager tick = one headless sync round (issue #169 remainder / #182).
 * All logic lives in Rust (`nativeRunOnce`); this class only maps the outcome code
 * to WorkManager semantics: skipped and ran are successes (no retry pressure),
 * failures retry with exponential backoff. Nothing here reads config or touches keys.
 */
class SyncWorker(appContext: Context, params: WorkerParameters) : Worker(appContext, params) {
    override fun doWork(): Result {
        Log.i("VSK-SYNC", "round start (attempt ${runAttemptCount + 1})")
        return when (BackgroundSync.nativeRunOnce()) {
            1 -> {
                Log.i("VSK-SYNC", "round done")
                Result.success()
            }
            0 -> {
                Log.i("VSK-SYNC", "round skipped (off / not due / no persisted key)")
                Result.success()
            }
            else -> {
                Log.w("VSK-SYNC", "round failed — retrying with backoff")
                Result.retry()
            }
        }
    }
}
