package dev.valkyruessh.mobile

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import android.widget.Toast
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
 * Issue #288 — lifecycle safety and retryability:
 *  - each Activity instance gets its own in-flight guard (recreation ⇒ fresh
 *    guard ⇒ retry allowed); nothing process-wide is ever marked attempted;
 *  - `cancelPending` (wired into the scaffold's onDestroy) removes the pending
 *    callback outright and releases its guard, so a destroy inside the delay
 *    window can neither fire nor suppress a needed request;
 *  - the permission state is re-read from the OS at issue time, never inferred
 *    from an in-memory flag (PermissionPolicy.shouldRequest);
 *  - `handleResult` (wired into onRequestPermissionsResult) routes a denial to
 *    the reprompt toast while Android still permits it, or deep-links system
 *    settings with explanatory copy once re-prompting is unavailable;
 *  - `retry` is the explicit user-visible retry affordance: it re-reads OS
 *    state and either re-prompts (when permitted) or opens the settings page.
 *
 * Decision semantics live in PermissionPolicy.kt — pure Kotlin, JVM-testable.
 * Uses the literal permission string so this helper compiles cleanly against
 * compileSdk <= 36 and safely no-ops on older Android versions.
 */
object LocalNetworkPermission {
    private const val TAG = "ValkyrieSSH"
    private const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val REQUEST_CODE = 10042
    private const val PROMPT_DELAY_MS = 350L

    /** Issue #288 copy: Android still permits a re-prompt on the next launch. */
    internal const val COPY_REPROMPT = "Local network access was declined — reopen ValkyrieSSH to be asked again."
    /** Issue #288 copy: re-prompt unavailable; system settings is the only path. */
    internal const val COPY_SETTINGS = "Local network access is off and Android will not ask again. Enable it in Settings → Apps → ValkyrieSSH → Permissions."

    /** Per-instance in-flight guards, keyed by Activity identity (release on cancel/skip). */
    private val guards: MutableMap<Activity, AtomicBoolean> =
        Collections.synchronizedMap(IdentityHashMap())

    /** Pending delayed callbacks per instance so destroy can cancel them outright. */
    private val pending: MutableMap<Activity, Runnable> =
        Collections.synchronizedMap(IdentityHashMap())

    @JvmStatic
    fun requestIfNeeded(activity: Activity) {
        if (!isSupported(activity)) {
            Log.d(TAG, "ACCESS_LOCAL_NETWORK not defined on API ${Build.VERSION.SDK_INT}; skipping")
            return
        }
        if (isGranted(activity)) {
            release(activity)
            Log.d(TAG, "ACCESS_LOCAL_NETWORK already granted")
            return
        }

        val guard = guards.computeIfAbsent(activity) { AtomicBoolean(false) }
        // Per-instance dedupe only: a recreated Activity gets a fresh guard.
        if (!guard.compareAndSet(false, true)) {
            Log.d(TAG, "prompt already scheduled for this instance; not re-scheduling")
            return
        }

        val decorView = activity.window?.decorView
        val launchPrompt = Runnable { fire(activity) }
        if (decorView != null) {
            pending[activity] = launchPrompt
            decorView.postDelayed(launchPrompt, PROMPT_DELAY_MS)
        } else {
            fire(activity)
        }
    }

    /** Delay fired: re-read OS state + lifecycle, then act on the pure policy. */
    private fun fire(activity: Activity) {
        pending.remove(activity)
        val osState = if (isGranted(activity)) OsState.GRANTED else OsState.NOT_GRANTED
        val lifecycle =
            if (activity.isFinishing || activity.isDestroyed) Lifecycle.DESTROYED_OR_FINISHING else Lifecycle.LIVE
        when (PermissionPolicy.shouldRequest(osState, lifecycle)) {
            // Destroyed/finishing or granted meanwhile: release the guard so a
            // recreation or retry is never silently suppressed.
            PromptAction.SKIP -> {
                release(activity)
                Log.d(TAG, "prompt skipped (destroyed or granted meanwhile); guard released")
            }
            PromptAction.ISSUE -> {
                Log.i(TAG, "Requesting runtime permission $PERMISSION")
                ActivityCompat.requestPermissions(activity, arrayOf(PERMISSION), REQUEST_CODE)
                // Guard stays held only once the request is actually issued —
                // that dedupes a second schedule of this live instance.
            }
        }
    }

    /**
     * Cancel-on-destroy hook (scaffold MainActivity.onDestroy): removes the
     * pending callback outright and releases its guard, so nothing destroyed
     * inside the delay window can suppress a later request.
     */
    @JvmStatic
    fun cancelPending(activity: Activity) {
        val run = pending.remove(activity)
        if (run != null) {
            activity.window?.decorView?.removeCallbacks(run)
            Log.d(TAG, "cancelled pending local-network prompt on destroy")
        }
        release(activity)
    }

    /**
     * Result hook (scaffold MainActivity.onRequestPermissionsResult): routes a
     * result through PermissionPolicy.decideDenial: a grant that landed wins
     * over any classification (nothing to explain), a denial routes to the
     * reprompt toast while Android permits it, or deep-links system settings
     * with explanatory copy once re-prompting is unavailable.
     */
    @JvmStatic
    fun handleResult(activity: Activity, requestCode: Int, granted: Boolean) {
        if (requestCode != REQUEST_CODE) return
        // Attempt over: release so the next entry/retry re-reads OS state fresh.
        release(activity)
        val decision = PermissionPolicy.decideDenial(
            ActivityCompat.shouldShowRequestPermissionRationale(activity, PERMISSION), granted,
        )
        when (decision) {
            // Grant won: nothing to explain.
            null -> Log.i(TAG, "ACCESS_LOCAL_NETWORK granted")
            DenialPath.REPROMPT_ON_NEXT_LAUNCH -> toast(activity, COPY_REPROMPT)
            DenialPath.SETTINGS_ONLY -> {
                openAppDetailsSettings(activity)
                toast(activity, COPY_SETTINGS)
            }
        }
    }

    /** Explicit user-visible retry affordance: re-reads OS state, then reprompts when Android permits or deep-links settings. */
    @JvmStatic
    fun retry(activity: Activity) {
        release(activity)
        if (isGranted(activity)) {
            Log.d(TAG, "ACCESS_LOCAL_NETWORK already granted")
            return
        }
        val canReprompt = ActivityCompat.shouldShowRequestPermissionRationale(activity, PERMISSION)
        when (PermissionPolicy.classifyDenial(canReprompt)) {
            DenialPath.REPROMPT_ON_NEXT_LAUNCH -> requestIfNeeded(activity)
            DenialPath.SETTINGS_ONLY -> {
                openAppDetailsSettings(activity)
                toast(activity, COPY_SETTINGS)
            }
        }
    }

    /** Drops an instance's guard and pending callback — used when an attempt ends without issuing. */
    internal fun release(activity: Activity) {
        guards.remove(activity)
        pending.remove(activity)
    }

    private fun toast(activity: Activity, message: String) {
        Toast.makeText(activity, message, Toast.LENGTH_LONG).show()
    }

    private fun openAppDetailsSettings(activity: Activity) {
        try {
            activity.startActivity(
                // ACTION_APP_DETAILS_SETTINGS is API 24+; the classic action opens
                // the same App-Info screen on every SDK level.
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", activity.packageName, null)),
            )
        } catch (e: Exception) {
            // OEMs vary on settings intents; the copy toast still tells the user where to go.
            Log.w(TAG, "app-details settings intent failed; copy still shown", e)
        }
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