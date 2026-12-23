package dev.valkyruessh.mobile

import android.app.Activity
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import java.util.Collections
import java.util.IdentityHashMap
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Requests Android 17's Local Network Protection runtime permission
 * (`android.permission.ACCESS_LOCAL_NETWORK`) when supported by the host OS.
 *
 * Starting with Android 17 (API 37), raw TCP sockets to RFC1918 LAN addresses
 * (192.168.x.x, 10.x.x.x, 172.16.x.x) are silently dropped (timing out after
 * 10 s) until the user grants `ACCESS_LOCAL_NETWORK`, even though `INTERNET`
 * is declared.
 *
 * Defers `ActivityCompat.requestPermissions` via `decorView.postDelayed` so the
 * activity window is attached and focused before the PermissionController UI is
 * launched (calling `requestPermissions` synchronously inside `onCreate` is
 * silently dropped on some OEM ROMs such as Xiaomi HyperOS on Android 17).
 *
 * Issue #288 — lifecycle safety: the attempt guard is per Activity instance,
 * not process-wide. The old single `promptedThisLaunch` AtomicBoolean was set
 * before scheduling; if the Activity was destroyed or recreated inside the
 * delay window the Runnable exited without ever issuing the request while the
 * process flag stayed true — suppressing every later request for the whole
 * process lifetime. Now:
 *  - each Activity instance gets its own guard (recreation ⇒ fresh guard ⇒
 *    retry allowed), and a cancelled request RELEASES its guard, so nothing
 *    destroyed permanently suppresses a needed prompt;
 *  - the permission state is re-read from the OS at issue time, never inferred
 *    from the in-memory flag, so a denied request can be retried through any
 *    later entry point (a recreated Activity's onCreate) while ungranted;
 *  - the guard is only held after the request is actually issued, deduping a
 *    second schedule of the same live instance.
 *
 * Uses the literal permission string so this helper compiles cleanly against
 * compileSdk <= 36 and safely no-ops on older Android versions.
 */
object LocalNetworkPermission {
    private const val TAG = "ValkyrieSSH"
    private const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val REQUEST_CODE = 10042
    private const val PROMPT_DELAY_MS = 350L

    /** Issue #288 semantics as a pure decision — unit-testable without Android mocks. */
    internal enum class Attempt { ISSUE, ALREADY_SCHEDULED, CANCELLED_BEFORE_ISSUE, GRANTED_IN_MEANTIME }

    internal fun decide(scheduledCasWon: Boolean, destroyedOrFinishing: Boolean, grantedNow: Boolean): Attempt =
        when {
            !scheduledCasWon -> Attempt.ALREADY_SCHEDULED
            destroyedOrFinishing -> Attempt.CANCELLED_BEFORE_ISSUE
            grantedNow -> Attempt.GRANTED_IN_MEANTIME
            else -> Attempt.ISSUE
        }

    /** Per-instance attempt guards, keyed by Activity identity. */
    private val guards: MutableMap<Activity, AtomicBoolean> =
        Collections.synchronizedMap(IdentityHashMap())

    @JvmStatic
    fun requestIfNeeded(activity: Activity) {
        if (!isSupported(activity)) {
            Log.d(TAG, "ACCESS_LOCAL_NETWORK not defined on API ${Build.VERSION.SDK_INT}; skipping")
            return
        }
        if (isGranted(activity)) {
            Log.d(TAG, "ACCESS_LOCAL_NETWORK already granted")
            return
        }

        val guard = guards.computeIfAbsent(activity) { AtomicBoolean(false) }
        // Per-instance dedupe only: a recreated Activity gets a fresh guard.
        val scheduled = guard.compareAndSet(false, true)

        val decorView = activity.window?.decorView
        val launchPrompt = Runnable {
            when (decide(scheduled, activity.isFinishing || activity.isDestroyed, isGranted(activity))) {
                Attempt.ALREADY_SCHEDULED -> Unit
                // Cancelled before issue: release the guard so a recreated or
                // reused Activity can still request — never suppress silently.
                Attempt.CANCELLED_BEFORE_ISSUE -> release(activity)
                // Re-read OS state at issue time; a grant that landed meanwhile wins.
                Attempt.GRANTED_IN_MEANTIME -> {
                    Log.d(TAG, "ACCESS_LOCAL_NETWORK granted before issue")
                    release(activity)
                }
                Attempt.ISSUE -> {
                    Log.i(TAG, "Requesting runtime permission $PERMISSION")
                    ActivityCompat.requestPermissions(activity, arrayOf(PERMISSION), REQUEST_CODE)
                }
            }
        }

        if (decorView != null) {
            decorView.postDelayed(launchPrompt, PROMPT_DELAY_MS)
        } else {
            launchPrompt.run()
        }
    }

    /** Drops an instance's guard — used when a scheduled request never issued. */
    internal fun release(activity: Activity) {
        guards.remove(activity)
    }

    private fun isGranted(activity: Activity): Boolean =
        ContextCompat.checkSelfPermission(activity, PERMISSION) == PackageManager.PERMISSION_GRANTED

    private fun isSupported(activity: Activity): Boolean =
        Build.VERSION.SDK_INT >= 37 || isPermissionDefined(activity)

    private fun isPermissionDefined(activity: Activity): Boolean =
        try {
            @Suppress("DEPRECATION")
            activity.packageManager.getPermissionInfo(PERMISSION, 0)
            true
        } catch (_: PackageManager.NameNotFoundException) {
            false
        }
}