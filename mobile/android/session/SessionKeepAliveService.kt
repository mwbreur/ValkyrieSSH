package dev.valkyruessh.mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log

/**
 * Keeps live SSH terminals, SFTP sessions, and port-forwarding tunnels alive on
 * Android when the user switches away to another app (e.g. copying text or
 * searching in a browser).
 *
 * Uses `FOREGROUND_SERVICE_TYPE_SPECIAL_USE` on Android 14+ (API 34+) with the
 * required `PROPERTY_SPECIAL_USE_FGS_SUBTYPE` manifest declaration (#365),
 * avoiding Android 15's 6-hour-in-24-hour `dataSync` timeout cap while
 * implementing `onTimeout(...)` defensively so any OS-initiated timeout shuts
 * down cleanly without raising a fatal `RemoteServiceException`.
 *
 * Rust calls [updateActiveSessions] whenever the live session count changes:
 * > 0 starts/updates the foreground notification and holds a partial wake lock;
 * 0 stops the service immediately so zero battery is used while idle.
 */
class SessionKeepAliveService : Service() {
    private var wakeLock: PowerManager.WakeLock? = null

    private val lifecycle = KeepAliveLifecycle(
        onStartForeground = { count -> startForegroundWithNotification(count) },
        onAcquireWakeLock = { acquireWakeLock() },
        onReleaseWakeLock = { releaseWakeLock() },
        onStopForeground = { stopForegroundCompat() },
        onStopSelf = { stopSelf() },
    )

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val isStop = intent?.action == ACTION_STOP
        val count = intent?.getIntExtra(EXTRA_COUNT, 1) ?: 1
        lifecycle.handleCommand(isStopAction = isStop, activeCount = count)
        return START_NOT_STICKY
    }

    override fun onTimeout(startId: Int) {
        Log.w(TAG, "onTimeout(startId=$startId) — stopping keep-alive service cleanly")
        lifecycle.handleTimeout()
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        Log.w(TAG, "onTimeout(startId=$startId, fgsType=$fgsType) — stopping keep-alive service cleanly")
        lifecycle.handleTimeout()
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // User swiped ValkyrieSSH away from Recents: stop cleanly so the
        // notification and wake lock are never left behind.
        lifecycle.stopCleanly()
        super.onTaskRemoved(rootIntent)
    }

    override fun onDestroy() {
        releaseWakeLock()
        super.onDestroy()
    }

    private fun startForegroundWithNotification(count: Int): Boolean {
        ensureChannel()
        val notification = buildNotification(count)
        return try {
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(
                    NOTIFICATION_ID,
                    notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE,
                )
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            true
        } catch (err: Throwable) {
            Log.w(TAG, "startForeground failed: ${err.message}")
            false
        }
    }

    private fun stopForegroundCompat() {
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                stopForeground(STOP_FOREGROUND_REMOVE)
            } else {
                @Suppress("DEPRECATION")
                stopForeground(true)
            }
        }
    }

    private fun acquireWakeLock() {
        if (wakeLock?.isHeld == true) return
        runCatching {
            val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
            val wl = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, WAKE_LOCK_TAG).apply {
                setReferenceCounted(false)
            }
            // Safety cap (12h) in case the process is abruptly killed without onDestroy.
            wl.acquire(12L * 60L * 60L * 1000L)
            wakeLock = wl
        }.onFailure { err ->
            Log.w(TAG, "wake lock acquire failed: ${err.message}")
        }
    }

    private fun releaseWakeLock() {
        runCatching {
            wakeLock?.let { wl ->
                if (wl.isHeld) wl.release()
            }
            wakeLock = null
        }
    }

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (nm.getNotificationChannel(CHANNEL_ID) != null) return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Active SSH Sessions",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = "Keeps SSH terminals, SFTP, and tunnels alive while switching apps."
            setShowBadge(false)
        }
        nm.createNotificationChannel(channel)
    }

    private fun buildNotification(count: Int): Notification {
        val label = if (count == 1) {
            "1 active SSH session — tap to return"
        } else {
            "$count active SSH sessions — tap to return"
        }

        val launchIntent = packageManager.getLaunchIntentForPackage(packageName)?.apply {
            addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        val pendingFlags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
        val contentIntent = launchIntent?.let {
            PendingIntent.getActivity(this, 0, it, pendingFlags)
        }

        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        builder
            .setContentTitle("ValkyrieSSH")
            .setContentText(label)
            .setSmallIcon(applicationInfo.icon)
            .setOngoing(true)
        if (contentIntent != null) {
            builder.setContentIntent(contentIntent)
        }
        return builder.build()
    }

    companion object {
        private const val TAG = "VSK-KEEPALIVE"
        private const val CHANNEL_ID = "vsk_active_sessions"
        private const val NOTIFICATION_ID = 4102
        private const val WAKE_LOCK_TAG = "ValkyrieSSH::ActiveSessions"
        private const val ACTION_UPDATE = "dev.valkyruessh.mobile.action.KEEPALIVE_UPDATE"
        private const val ACTION_STOP = "dev.valkyruessh.mobile.action.KEEPALIVE_STOP"
        private const val EXTRA_COUNT = "active_count"

        /**
         * Called from Rust via JNI whenever the total count of active terminals,
         * SFTP sessions, or tunnels changes. Safe to invoke from any thread.
         */
        @JvmStatic
        fun updateActiveSessions(context: Context, count: Int) {
            val appCtx = context.applicationContext
            runCatching {
                if (count > 0) {
                    val intent = Intent(appCtx, SessionKeepAliveService::class.java).apply {
                        action = ACTION_UPDATE
                        putExtra(EXTRA_COUNT, count)
                    }
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        appCtx.startForegroundService(intent)
                    } else {
                        appCtx.startService(intent)
                    }
                } else {
                    val intent = Intent(appCtx, SessionKeepAliveService::class.java).apply {
                        action = ACTION_STOP
                        putExtra(EXTRA_COUNT, 0)
                    }
                    appCtx.stopService(intent)
                }
            }.onFailure { err ->
                Log.w(TAG, "updateActiveSessions($count) failed: ${err.message}")
            }
        }
    }
}
