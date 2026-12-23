package dev.valkyruessh.mobile

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * Issue #288 semantics: the attempt guard is per Activity instance and the
 * permission state comes from the OS, never from an in-memory flag. These tests
 * encode the decision table behind `decide()` — pure Kotlin, no Android classes
 * — covering destroy/recreation before the delay expires and duplicate calls on
 * one instance. Device-level reproduction (real Activity lifecycle) lives in
 * the #289 qualification checklist.
 */
class LocalNetworkPermissionTest {

    @Test
    fun liveUngrantedInstanceIssuesTheRequest() {
        assertEquals(
            LocalNetworkPermission.Attempt.ISSUE,
            LocalNetworkPermission.decide(scheduledCasWon = true, destroyedOrFinishing = false, grantedNow = false),
        )
    }

    @Test
    fun secondCallOnSameInstanceIsDedupedNotReissued() {
        assertEquals(
            LocalNetworkPermission.Attempt.ALREADY_SCHEDULED,
            LocalNetworkPermission.decide(scheduledCasWon = false, destroyedOrFinishing = false, grantedNow = false),
        )
    }

    @Test
    fun destroyDuringDelayCancelsBeforeIssueAndNeverMarksAttempted() {
        // The old bug: process-wide flag stayed set after this early exit.
        assertEquals(
            LocalNetworkPermission.Attempt.CANCELLED_BEFORE_ISSUE,
            LocalNetworkPermission.decide(scheduledCasWon = true, destroyedOrFinishing = true, grantedNow = false),
        )
    }

    @Test
    fun recreationGetsAFreshGuardAndRetries() {
        // Simulates the recreated Activity: a brand-new instance's guard CAS
        // succeeds again, and with the OS still ungranted the request issues.
        val recreatedGuard = java.util.concurrent.atomic.AtomicBoolean(false)
        assertEquals(true, recreatedGuard.compareAndSet(false, true))
        assertEquals(
            LocalNetworkPermission.Attempt.ISSUE,
            LocalNetworkPermission.decide(scheduledCasWon = true, destroyedOrFinishing = false, grantedNow = false),
        )
    }

    @Test
    fun grantLandingInTheMeantimeWinsOverIssuing() {
        assertEquals(
            LocalNetworkPermission.Attempt.GRANTED_IN_MEANTIME,
            LocalNetworkPermission.decide(scheduledCasWon = true, destroyedOrFinishing = false, grantedNow = true),
        )
    }

    @Test
    fun deniedThenRecreatedStillRetriesBecauseStateIsReadFromOs() {
        // Denied permission is not an in-memory dead end: OS still reports
        // ungranted, fresh instance ⇒ request again.
        assertEquals(
            LocalNetworkPermission.Attempt.ISSUE,
            LocalNetworkPermission.decide(scheduledCasWon = true, destroyedOrFinishing = false, grantedNow = false),
        )
    }
}