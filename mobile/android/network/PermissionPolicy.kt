package dev.valkyruessh.mobile

/**
 * Issue #288 decision core — pure Kotlin with zero Android imports, so the JVM
 * unit tests in LocalNetworkPermissionTest.kt run without mocks or Robolectric.
 * The app-facing helper (LocalNetworkPermission.kt) feeds this policy with state
 * re-read from the OS at decision time; nothing here infers permission from an
 * in-memory flag.
 */

/** ACCESS_LOCAL_NETWORK as the OS reports it when a decision is made. */
enum class OsState { NOT_GRANTED, GRANTED }

/** The Activity as the delayed callback sees it when it fires. */
enum class Lifecycle { LIVE, DESTROYED_OR_FINISHING }

/** What the delayed callback does once OS state and lifecycle are known. */
enum class PromptAction { ISSUE, SKIP }

/** What Android still permits after a denial — drives the user-visible retry path. */
enum class DenialPath { REPROMPT_ON_NEXT_LAUNCH, SETTINGS_ONLY }

object PermissionPolicy {
    /**
     * Should the delayed callback issue the runtime request? A destroyed or
     * finishing Activity never issues (its guard is released elsewhere, so a
     * recreation retries); a grant re-read from the OS wins over issuing.
     */
    fun shouldRequest(osState: OsState, lifecycle: Lifecycle): PromptAction = when {
        lifecycle == Lifecycle.DESTROYED_OR_FINISHING -> PromptAction.SKIP
        osState == OsState.GRANTED -> PromptAction.SKIP
        else -> PromptAction.ISSUE
    }

    /**
     * After a denial: Android shows the dialog again only while
     * shouldShowRequestPermissionRationale holds. Once it does not (permanent
     * deny / "don't ask"), the only user-visible path is system settings — the
     * caller must deep-link there and say so, never leave a silent dead end.
     */
    fun classifyDenial(shouldShowRequestPermissionRationale: Boolean): DenialPath =
        if (shouldShowRequestPermissionRationale) DenialPath.REPROMPT_ON_NEXT_LAUNCH else DenialPath.SETTINGS_ONLY

    /**
     * Issue #288 AC4 landing decision for a permission RESULT: a grant that
     * landed wins over any denial classification — null, nothing to explain.
     * Only a still-ungranted result routes through [classifyDenial] (reprompt
     * while Android permits it, settings-only once it does not). Pure and
     * JVM-testable alongside the denial-classification tests.
     */
    fun decideDenial(shouldShowRequestPermissionRationale: Boolean, grantedNow: Boolean): DenialPath? =
        if (grantedNow) null else classifyDenial(shouldShowRequestPermissionRationale)
}