package dev.valkyruessh.mobile

import android.app.Activity
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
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
 * Uses the literal permission string so this helper compiles cleanly against
 * compileSdk <= 36 and safely no-ops on older Android versions.
 */
object LocalNetworkPermission {
    private const val TAG = "ValkyrieSSH"
    private const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val REQUEST_CODE = 10042
    private const val PROMPT_DELAY_MS = 350L
    private val promptedThisLaunch = AtomicBoolean(false)

    @JvmStatic
    fun requestIfNeeded(activity: Activity) {
        val supported = Build.VERSION.SDK_INT >= 37 || isPermissionDefined(activity)
        if (!supported) {
            Log.d(TAG, "ACCESS_LOCAL_NETWORK not defined on API ${Build.VERSION.SDK_INT}; skipping")
            return
        }

        if (ContextCompat.checkSelfPermission(activity, PERMISSION)
            == PackageManager.PERMISSION_GRANTED
        ) {
            Log.d(TAG, "ACCESS_LOCAL_NETWORK already granted")
            return
        }

        if (!promptedThisLaunch.compareAndSet(false, true)) {
            return
        }

        val decorView = activity.window?.decorView
        val launchPrompt = Runnable {
            if (activity.isFinishing || activity.isDestroyed) return@Runnable
            if (ContextCompat.checkSelfPermission(activity, PERMISSION)
                == PackageManager.PERMISSION_GRANTED
            ) {
                return@Runnable
            }
            Log.i(TAG, "Requesting runtime permission $PERMISSION")
            ActivityCompat.requestPermissions(activity, arrayOf(PERMISSION), REQUEST_CODE)
        }

        if (decorView != null) {
            decorView.postDelayed(launchPrompt, PROMPT_DELAY_MS)
        } else {
            launchPrompt.run()
        }
    }

    private fun isPermissionDefined(activity: Activity): Boolean =
        try {
            @Suppress("DEPRECATION")
            activity.packageManager.getPermissionInfo(PERMISSION, 0)
            true
        } catch (_: PackageManager.NameNotFoundException) {
            false
        }
}
