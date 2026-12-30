# Android physical-device qualification checklist (#289)

Repeatable qualification for the OS-scheduled background sync and Keystore-persisted
sync key that shipped under issues #169 / #172 (tracked in #182). This document is the
release gate: **no release may claim durable background behaviour or hardware-backed
key recovery until the relevant device tests below pass and are recorded.**

Design split reminder: Rust owns every decision (config gates, cadence, key sealing —
`crates/valkyriessh-gui/src/headless.rs`); Kotlin is a thin trigger
(`mobile/android/sync/BackgroundSync.kt`, `SyncWorker.kt`). Verified behaviour and
platform-dependent limits must be documented separately — never merge them into one claim.

## What CI already automates (`.github/workflows/android.yml`)

| Gate | What it proves | What it does NOT prove |
|---|---|---|
| Core cross-compile (`aarch64-linux-android`) | The Rust core builds for the device ABI | Any runtime behaviour |
| APK build + dex verify gate | Packaging integrity, no stripped JNI surface | Scheduling, Keystore, permissions |
| Kotlin unit tests (PR #300, extended for the #288 follow-up) | `PermissionPolicy.shouldRequest` / `classifyDenial` decision logic incl. Android 17 states and per-instance guard semantics | OS enforcement of the permission dialog |

CI cannot exercise WorkManager timing, process death, Keystore invalidation, foreground-service lifetime, wake-lock behaviour or OEM battery policy — those are manual-matrix items only.

## Manual device matrix (run per release candidate)

Record for every row: **device model · Android version · build commit · date · result**.
Expected behaviour column cites the code that defines it, so a mismatch is diagnosable.

| # | Test | Steps | Expected (per current code) |
|---|---|---|---|
| 1 | Reboot durability | Reboot device with sync enabled | BOOT_COMPLETED reschedules via `enqueueUniquePeriodicWork(KEEP)`; no duplicate work chains after repeated launches |
| 2 | Force-stop + relaunch | `adb shell am force-stop`, relaunch app | Periodic work survives the kill (WorkManager contract); headless path loads `libvalkyriessh_gui.so` via the boot guard in `BackgroundSync.init` — if it cannot load, it must crash loudly at init (#251), never an opaque `UnsatisfiedLinkError` later |
| 3 | Backgrounding / process eviction | Background app, let OS evict it, wait one cadence | Round runs headless; skipped/ran counts as success (no retry pressure) |
| 4 | Battery optimisation | Enable doze/battery optimization for the app | WorkManager defers until allowed; rounds never fire in a tight loop — verify gap between rounds ≥ configured cadence (worker self-throttles under the 15-min OS floor) |
| 5 | Network loss / recovery | Disable network, observe, restore | Network constraint `CONNECTED` blocks rounds offline; first round after reconnect succeeds |
| 6 | Persisted key after process death + reboot | Enable persisted session key, kill, reboot, trigger round | Keystore-backed retrieval works without passphrase prompt |
| 7 | Persistence disabled → key deletion | Disable the flag, verify | Stored key bytes deleted from Keystore; rounds fall back to per-run passphrase |
| 8 | Keystore invalidation / recovery | Invalidate Keystore entry (e.g. clear app data path for the secret) | Recovery path surfaces a clear prompt, not silent failure |
| 9 | Retry/backoff sanity | Force repeated failures (bad URL), watch logcat `VSK-SYNC` | Exponential backoff on failures only; no battery drain loop; skips are logged as successes |
| 10 | Android 17 local-network permission | Fresh install, deny/allow prompt interplay with sync + LAN connections | Prompt lifecycle per PR #300 + follow-up: destroy cancels the pending callback (guard released), denied prompts route to a reprompt toast or Settings deep-link copy when re-prompting is unavailable; state always re-read from the OS |
| 11 | Active SSH session keep-alive (v2.9.10) | Open a terminal, SFTP session and tunnel; background the app and switch apps; close sessions one by one; finally swipe the app away from Recents | Foreground service starts while active-session count is above zero, updates the ongoing notification, and holds a partial wake lock; it stops at zero and on task removal. Confirm SSH/SFTP/tunnel sockets remain usable while backgrounded and that the notification/wake lock are released cleanly. Record OEM battery-policy behaviour. |

## Release checklist rule

A release candidate is blocked from claiming "durable background sync" until rows 1–5
pass on at least one physical device and are recorded with model/version/build. Claiming
hardware-backed key recovery additionally requires rows 6–8. Row 10 must pass for any
Android 17 build claim. Row 11 must pass before claiming verified background preservation of live SSH/SFTP/tunnel sessions on a device.

## Documentation discipline

Until a matrix row is recorded, docs must describe the behaviour as *platform-dependent
with proof outstanding* (as `docs/README.md`'s Android status section does today), never
as verified. After recording, move the claim to verified and keep the record linked from
tracking issue #182.

## Recorded device runs

### 2026-12-25 · POCO F9 Ultra (`26077PC53G`) · Android 17 (API 37) · `v2.9.6` (`7a62623`)

Tested via wireless ADB on signed release `Valkyriessh.2.9.6.apk` (`versionCode=2009006`, `targetSdk=37`) upgraded in place over `2.9.4`. **Limitation (#341):** background cloud sync was switched off on the test device (`round skipped: background sync off`), so rows 1–5 verified startup, JNI loading, WorkManager registration/rescheduling, and OS JobScheduler constraints only — **not** end-to-end cloud-sync rounds.

| Row | Result | Evidence |
|---|---|---|
| 1 — Reboot durability | **PARTIAL** *(scheduler/boot only; sync off)* | After `adb reboot` (`uptime: 0 min`, before launching any Activity), OS started `com.mwbreur.valkyriessh` headlessly, initialized WorkManager (`WM-WrkMgrInitializer` → `SystemJobScheduler`), and preserved the single unique periodic job (`EXTRA_WORK_SPEC_ID=310d7bfb-836f-4d81-b951-6ee53cfe3972`, `EXTRA_IS_PERIODIC=true`). Two subsequent relaunches with `am force-stop` kept the exact same `EXTRA_WORK_SPEC_ID` (no duplicate chains). `ACCESS_LOCAL_NETWORK: granted=true` survived reboot. End-to-end sync round after reboot remains outstanding. |
| 2 — Force-stop + relaunch | **PARTIAL** *(JNI boot guard + worker skip only; sync off)* | After `am force-stop` and relaunch, `BackgroundSync` loaded `libvalkyriessh_gui.so` cleanly (no `UnsatisfiedLinkError`), scheduled unique periodic work, and `SyncWorker` invoked Rust `nativeRunOnce()` (`[vsk-sync] round skipped: background sync off` → `jobFinished` with no retry pressure). |
| 3 — Backgrounding / process eviction | **PARTIAL** *(headless process start only; sync off)* | Backgrounded (`KEYCODE_HOME`), evicted process (`am kill`, verified PID gone), and triggered `cmd jobscheduler run -f` — Android booted a fresh headless process with no Activity and zero crashes. Full cadence wait with sync enabled remains outstanding. |
| 4 — Battery optimisation / cadence floor | **PARTIAL** *(scheduler metadata only; doze not exercised)* | JobScheduler recorded `Minimum latency: +14m59s998ms` (15-min OS floor) and WorkManager cancelled a premature forced run and rescheduled for the remaining cadence window. Live Doze/battery-optimisation deferral over multiple cadences remains outstanding. |
| 5 — Network constraint | **PARTIAL** *(scheduler metadata only; offline toggle not exercised)* | JobScheduler recorded `Required constraints: TIMING_DELAY CONNECTIVITY FLEXIBILITY` with `Capabilities: INTERNET&TRUSTED&VALIDATED` (`NetworkType.CONNECTED`) and exponential backoff (`policy=1 initial=+30s0ms`). Live offline→online reconnect round remains outstanding. |
| 6–9 — Keystore persisted key & failure backoff | **NOT RUN** | Background cloud sync was disabled on the test device (`round skipped: background sync off`); Keystore sealing/invalidation and network-failure retry backoff remain outstanding until exercised with cloud sync enabled. |
| 10 — Android 17 `ACCESS_LOCAL_NETWORK` permission | **PASS** | After `pm revoke` + `am force-stop` + relaunch, `LocalNetworkPermission` fired the deferred runtime prompt on Xiaomi HyperOS (`Requesting runtime permission android.permission.ACCESS_LOCAL_NETWORK`). User tapped Allow; `handleResult` logged `ACCESS_LOCAL_NETWORK granted` (`USER_SET\|USER_SENSITIVE_WHEN_GRANTED`), and subsequent launch re-read `ACCESS_LOCAL_NETWORK already granted` from the OS. |