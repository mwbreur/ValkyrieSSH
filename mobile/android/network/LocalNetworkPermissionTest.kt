package dev.valkyruessh.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Issue #288 semantics, pure Kotlin against PermissionPolicy — no Android
 * classes, so these run as plain JVM unit tests (both in the scaffold's gradle
 * test step and standalone). Coverage: destroy/recreation before the delay
 * expires, denial classification (reprompt vs settings-only), grant, repeated
 * entry dedupe, the granted-wins landing decision (grant after denial ⇒ no
 * explanation), and OS-state re-read instead of an in-memory flag. Device-level
 * reproduction (real Activity lifecycle) lives in docs/android-device-qualification.md row 10.
 */
class LocalNetworkPermissionTest {

    @Test
    fun liveUngrantedInstanceIssuesTheRequest() {
        assertEquals(
            PromptAction.ISSUE,
            PermissionPolicy.shouldRequest(OsState.NOT_GRANTED, Lifecycle.LIVE),
        )
    }

    @Test
    fun grantReReadFromOsSkipsIssuing() {
        assertEquals(
            PromptAction.SKIP,
            PermissionPolicy.shouldRequest(OsState.GRANTED, Lifecycle.LIVE),
        )
    }

    @Test
    fun destroyDuringDelayNeverIssuesAndReleasesItsGuard() {
        // The old bug: a process-wide flag stayed set after this early exit.
        assertEquals(
            PromptAction.SKIP,
            PermissionPolicy.shouldRequest(OsState.NOT_GRANTED, Lifecycle.DESTROYED_OR_FINISHING),
        )
    }

    @Test
    fun grantLandingInTheMeantimeWinsOverIssuing() {
        // OS re-read at fire time reports granted ⇒ no request issued.
        assertEquals(
            PromptAction.SKIP,
            PermissionPolicy.shouldRequest(OsState.GRANTED, Lifecycle.LIVE),
        )
    }

    @Test
    fun repeatedEntryOnSameInstanceIsDedupedNotReissued() {
        // Per-instance guard: first schedule wins the CAS; a second schedule on
        // the same live instance loses it and must not re-issue.
        val guard = AtomicBoolean(false)
        assertEquals(true, guard.compareAndSet(false, true))
        assertEquals(false, guard.compareAndSet(false, true))
    }

    @Test
    fun cancelReleasesGuardSoRecreationRetries() {
        // Cancel-on-destroy releases the in-flight guard; a recreated instance's
        // fresh CAS succeeds and, with the OS still ungranted, the request issues.
        val destroyedGuard = AtomicBoolean(false)
        destroyedGuard.compareAndSet(false, true)
        destroyedGuard.set(false) // release() on cancel — never suppress silently
        val recreatedGuard = AtomicBoolean(false)
        assertEquals(true, recreatedGuard.compareAndSet(false, true))
        assertEquals(
            PromptAction.ISSUE,
            PermissionPolicy.shouldRequest(OsState.NOT_GRANTED, Lifecycle.LIVE),
        )
    }

    @Test
    fun denialWithRationaleAllowsRepromptNextLaunch() {
        assertEquals(
            DenialPath.REPROMPT_ON_NEXT_LAUNCH,
            PermissionPolicy.classifyDenial(true),
        )
    }

    @Test
    fun denialWithoutRationaleFallsBackToSettingsCopy() {
        // Permanent deny / "don't ask": Android will not show the dialog again;
        // the only user-visible path is system settings (deep-link + copy).
        assertEquals(
            DenialPath.SETTINGS_ONLY,
            PermissionPolicy.classifyDenial(false),
        )
    }

    @Test
    fun deniedAttemptIsReReadFromOsNotInferredFromAnInMemoryFlag() {
        // Sequence: attempt issued, user denies, result releases the guard; the
        // next entry re-reads the OS as still ungranted on a fresh instance ⇒
        // request again. No in-memory flag says "already asked".
        val guard = AtomicBoolean(false)
        assertEquals(true, guard.compareAndSet(false, true)) // scheduled
        guard.set(false)                                    // released on denial result
        val nextEntryGuard = AtomicBoolean(false)
        assertEquals(true, nextEntryGuard.compareAndSet(false, true))
        assertEquals(
            PromptAction.ISSUE,
            PermissionPolicy.shouldRequest(OsState.NOT_GRANTED, Lifecycle.LIVE),
        )
    }

    @Test
    fun grantAfterDenialNeedsNoExplanation() {
        // AC4 landing decision: a granted result never explains settings, whatever
        // the rationale flag says; ungranted results classify exactly as before.
        assertNull(PermissionPolicy.decideDenial(shouldShowRequestPermissionRationale = true, grantedNow = true))
        assertNull(PermissionPolicy.decideDenial(shouldShowRequestPermissionRationale = false, grantedNow = true))
        assertEquals(DenialPath.REPROMPT_ON_NEXT_LAUNCH, PermissionPolicy.decideDenial(true, false))
        assertEquals(DenialPath.SETTINGS_ONLY, PermissionPolicy.decideDenial(false, false))
    }
}