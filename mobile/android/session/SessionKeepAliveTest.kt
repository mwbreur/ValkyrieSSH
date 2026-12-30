package dev.valkyruessh.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Unit tests for [KeepAliveLifecycle] (#365): verifies timeout cleanup,
 * wake-lock balance, and idempotent shutdown without requiring an emulator.
 */
class SessionKeepAliveTest {
    @Test
    fun timeoutReleasesWakeLockStopsForegroundAndStopsService() {
        var fgStarts = 0
        var wakeAcquires = 0
        var wakeReleases = 0
        var fgStops = 0
        var selfStops = 0

        val lifecycle = KeepAliveLifecycle(
            onStartForeground = { fgStarts += 1; true },
            onAcquireWakeLock = { wakeAcquires += 1 },
            onReleaseWakeLock = { wakeReleases += 1 },
            onStopForeground = { fgStops += 1 },
            onStopSelf = { selfStops += 1 },
        )

        lifecycle.handleCommand(isStopAction = false, activeCount = 2)
        assertTrue(lifecycle.running)
        assertTrue(lifecycle.wakeLockHeld)
        assertEquals(1, fgStarts)
        assertEquals(1, wakeAcquires)

        // OS invokes onTimeout: must release wake lock, remove notification, and stop self.
        lifecycle.handleTimeout()
        assertFalse(lifecycle.running)
        assertFalse(lifecycle.wakeLockHeld)
        assertTrue(lifecycle.timedOut)
        assertEquals(1, wakeReleases)
        assertEquals(1, fgStops)
        assertEquals(1, selfStops)

        // Repeated stop/timeout must not double-release wake lock or notification.
        lifecycle.stopCleanly()
        assertEquals(1, wakeReleases)
        assertEquals(1, fgStops)
    }

    @Test
    fun zeroCountAndFailedStartNeverLeakWakeLock() {
        var wakeAcquires = 0
        var wakeReleases = 0
        var selfStops = 0

        val failing = KeepAliveLifecycle(
            onStartForeground = { false },
            onAcquireWakeLock = { wakeAcquires += 1 },
            onReleaseWakeLock = { wakeReleases += 1 },
            onStopForeground = {},
            onStopSelf = { selfStops += 1 },
        )

        failing.handleCommand(isStopAction = false, activeCount = 1)
        assertFalse(failing.running)
        assertFalse(failing.wakeLockHeld)
        assertEquals(0, wakeAcquires)
        assertEquals(0, wakeReleases)
        assertEquals(1, selfStops)

        val normal = KeepAliveLifecycle(
            onStartForeground = { true },
            onAcquireWakeLock = { wakeAcquires += 1 },
            onReleaseWakeLock = { wakeReleases += 1 },
            onStopForeground = {},
            onStopSelf = { selfStops += 1 },
        )

        normal.handleCommand(isStopAction = false, activeCount = 1)
        normal.handleCommand(isStopAction = false, activeCount = 3)
        assertEquals(1, wakeAcquires)

        normal.handleCommand(isStopAction = false, activeCount = 0)
        assertFalse(normal.running)
        assertFalse(normal.wakeLockHeld)
        assertEquals(1, wakeReleases)
    }
}
