package dev.valkyruessh.mobile

/**
 * Pure lifecycle & timeout policy for [SessionKeepAliveService] (#365).
 *
 * Kept free of Android framework types so JUnit tests can deterministically
 * verify start, update, stop, and OS timeout (`onTimeout`) cleanup without an
 * emulator: every shutdown path releases the wake lock, removes the foreground
 * notification, and stops the service exactly once.
 */
class KeepAliveLifecycle(
    private val onStartForeground: (count: Int) -> Boolean,
    private val onAcquireWakeLock: () -> Unit,
    private val onReleaseWakeLock: () -> Unit,
    private val onStopForeground: () -> Unit,
    private val onStopSelf: () -> Unit,
) {
    var running: Boolean = false
        private set

    var wakeLockHeld: Boolean = false
        private set

    var timedOut: Boolean = false
        private set

    /** Handles an incoming start/update/stop command. */
    fun handleCommand(isStopAction: Boolean, activeCount: Int) {
        if (isStopAction || activeCount <= 0) {
            stopCleanly()
            return
        }
        timedOut = false
        val started = onStartForeground(activeCount)
        if (!started) {
            stopCleanly()
            return
        }
        running = true
        if (!wakeLockHeld) {
            onAcquireWakeLock()
            wakeLockHeld = true
        }
    }

    /**
     * Handles Android 14/15+ `Service.onTimeout(...)` (#365).
     * Must stop promptly to avoid a fatal `RemoteServiceException` and leave
     * no stale notification or leaked wake lock behind.
     */
    fun handleTimeout() {
        timedOut = true
        stopCleanly()
    }

    /** Handles `onTaskRemoved` / `onDestroy` / explicit stop cleanly and idempotently. */
    fun stopCleanly() {
        if (wakeLockHeld) {
            onReleaseWakeLock()
            wakeLockHeld = false
        }
        if (running) {
            onStopForeground()
            running = false
        }
        onStopSelf()
    }
}
