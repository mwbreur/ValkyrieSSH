package dev.valkyruessh.mobile

import android.app.Activity
import android.content.pm.PackageManager
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat

/**
 * Requests Android 17's Local Network Protection runtime permission
 * (`android.permission.ACCESS_LOCAL_NETWORK`) when supported by the host OS.
 *
 * Starting with Android 17 (API 37) — and on OEM builds that enforce Local
 * Network Protection — raw TCP sockets to RFC1918 LAN addresses (192.168.x.x,
 * 10.x.x.x, 172.16.x.x) are silently dropped (timing out after 10 s) until
 * the user grants `ACCESS_LOCAL_NETWORK`, even though `INTERNET` is declared.
 *
 * Uses the literal permission string and probes `PackageManager.getPermissionInfo`
 * so this helper compiles cleanly against compileSdk <= 36 and safely no-ops on
 * older Android versions where the permission does not exist.
 */
object LocalNetworkPermission {
    private const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val REQUEST_CODE = 10042

    @JvmStatic
    fun requestIfNeeded(activity: Activity) {
        val defined = try {
            @Suppress("DEPRECATION")
            activity.packageManager.getPermissionInfo(PERMISSION, 0)
            true
        } catch (_: PackageManager.NameNotFoundException) {
            false
        }
        if (!defined) return

        if (ContextCompat.checkSelfPermission(activity, PERMISSION)
            != PackageManager.PERMISSION_GRANTED
        ) {
            ActivityCompat.requestPermissions(activity, arrayOf(PERMISSION), REQUEST_CODE)
        }
    }
}
