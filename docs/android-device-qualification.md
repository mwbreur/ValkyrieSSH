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
| 11 | Active SSH session keep-alive (v2.9.10+, `specialUse` FGS since v2.9.11 / #365) | Run the full row-11 runbook below (#373): terminal + SFTP + tunnel, backgrounding, screen-off, battery-optimisation on/off, network transitions, swipe-away / process death / reboot as separate scenarios | Foreground service starts while active-session count is above zero, updates the ongoing notification, and holds a partial wake lock; it stops at zero, on task removal, and cleanly on OS `onTimeout(...)`. Confirm SSH/SFTP/tunnel sockets remain usable while backgrounded and that the notification/wake lock are released cleanly. Record OEM battery-policy behaviour. |

## Row 11 runbook — live SSH/SFTP/tunnel continuity (#373)

This expands matrix row 11 into a repeatable physical-device run. It exists
because CI can prove the keep-alive code builds and its lifecycle policy unit
tests pass (`mobile/android/session/SessionKeepAliveTest.kt`), but only a real
device can prove socket continuity under an OEM's background policy. Keep the
two kinds of evidence separate in every record: CI green is never a row-11 pass.

### What the code is expected to do (so a mismatch is diagnosable)

- Rust reports the live session count (terminals + SFTP sessions + tunnels) to
  `SessionKeepAliveService` (`mobile/android/session/SessionKeepAliveService.kt`)
  on every lifecycle change. Count above zero starts/updates the foreground
  service; count zero stops it immediately.
- On Android 14+ (API 34+) the service runs as
  `FOREGROUND_SERVICE_TYPE_SPECIAL_USE` with the manifest
  `PROPERTY_SPECIAL_USE_FGS_SUBTYPE` declaration (#365, shipped in v2.9.11;
  v2.9.10 used the `dataSync` type with its Android 15 6-hour-in-24-hour cap).
  Record which type the tested build uses — results do not transfer between them.
- The ongoing, low-importance notification (channel `vsk_active_sessions`,
  id 4102) shows the active-session count and returns to the app when tapped.
- A partial wake lock (`ValkyrieSSH::ActiveSessions`, reference-counted off,
  12-hour safety cap) is held only while the service runs.
- Swipe-away from Recents (`onTaskRemoved`), the final session closing, and an
  OS `onTimeout(...)` must each release the wake lock, remove the notification,
  and stop the service exactly once — no stale notification, no leaked wake
  lock, no crash (`RemoteServiceException`).
- The service is `START_NOT_STICKY`: after process death or reboot it does
  **not** resurrect sessions. Live-session preservation across process death
  and reboot is intentionally unsupported — those scenarios below verify clean
  teardown and honest recovery messaging, not continuity.
- Log tag for evidence: `VSK-KEEPALIVE` (e.g.
  `adb logcat -s VSK-KEEPALIVE`). Useful corroboration:
  `adb shell dumpsys activity services com.mwbreur.valkyriessh`,
  `adb shell dumpsys power | grep -i valkyrie` (wake-lock holder), and the
  server side (`ss -tnp` / sshd log) showing the same TCP connection surviving.

### Run header (record once per device/build)

| Field | Value |
|---|---|
| Date / tester | |
| Device model + OEM skin/version | |
| Android version / API level | |
| App version + versionCode + commit SHA | |
| Install source (release APK name / debug build) | |
| Battery optimisation for ValkyrieSSH (optimised / unrestricted / OEM equivalent, exact setting name) | |
| Background usage / autostart / "allow background activity" OEM toggles | |
| Notification permission granted? | |
| Network at start (Wi-Fi SSID type / mobile / VPN on-off) | |
| Test server (throwaway host; no production credentials in evidence) | |

### Scenarios (record each as PASS / PARTIAL / FAIL / NOT RUN)

Set up first: open one SSH terminal (run something identifiable, e.g.
`while true; do date; sleep 30; done`), one SFTP session, and one
port-forward/tunnel with traffic through it, all to the throwaway host.
Confirm the notification shows the expected session count before starting.

| # | Scenario | Steps | Pass looks like |
|---|---|---|---|
| 11a | App switching | Home, use several other apps for ≥5 min, return via notification tap and via launcher | Terminal output continued (no gap beyond the sleep cadence), SFTP listing/transfer still works on the same session, tunnel still forwards; no reconnect banner |
| 11b | Screen-off | Lock screen ≥15 min (repeat ≥60 min if practical), unlock, use all three sessions | Same as 11a; note any output gap with timestamps |
| 11c | Battery optimisation ON | Set ValkyrieSSH to optimised/restricted (OEM default), repeat 11a + 11b | Record honestly: continuity, delayed/dead sockets, or OEM kill — a FAIL here with PASS in 11d is a valid, publishable result, not a blocker to hide |
| 11d | Battery optimisation OFF | Set unrestricted / "No restrictions" / background usage allowed, repeat 11a + 11b | Continuity as in 11a/11b; this is the configuration the docs may recommend |
| 11e | Network transition | Wi-Fi → mobile data, then mobile → Wi-Fi, while backgrounded; then airplane mode 2 min → off | Sessions either survive or fail with a clear in-app message and a working reconnect path; no silent hang, no crash. Record which |
| 11f | Close one by one | Close tunnel, then SFTP, then terminal, checking the notification count each time | Count decrements each time; after the final close the notification disappears and the wake lock is released (`dumpsys power`) |
| 11g | Swipe-away | Reopen sessions, background, swipe ValkyrieSSH from Recents | Notification and wake lock gone promptly; server sees connections close; relaunch is clean with no stale "connected" state |
| 11h | Process death | Reopen sessions, background, `adb shell am kill com.mwbreur.valkyriessh` (or OEM task killer), wait, relaunch | Intentionally unsupported for continuity: no stale notification/wake lock, relaunch shows sessions disconnected with honest messaging, no crash loop |
| 11i | Reboot | Reopen sessions, reboot device, unlock, wait 2 min before launching | No resurrected sessions or notification (unsupported by design); first launch is clean; background-sync scheduling (rows 1–5) is judged separately |
| 11j | Long background / timeout | Leave sessions backgrounded for several hours (overnight if practical); check `VSK-KEEPALIVE` log for `onTimeout` | Either still connected, or `onTimeout` logged and teardown was clean (notification/wake lock released, no crash, clear state on return). Never claim a foreground service guarantees sockets under every OEM policy |

### Evidence rules

- One row per scenario in the recorded-runs table: result, duration,
  settings that differed from the run header, and concrete evidence
  (timestamps, log lines, server-side connection state) — not "worked fine".
- PARTIAL means some session types survived and others did not, or survival
  needed a settings change mid-run; say which.
- A second OEM/device is strongly preferred before any general claim; a
  single-device PASS supports only "verified on <device>, Android <version>,
  with <battery setting>".
- Scrub evidence: no hostnames/IPs of real servers, usernames, or key
  material in screenshots or pasted logs.
- After recording, update row 11's status here and the Android claims in
  `README.md` / `docs/wiki/Android.md` in the same change, keeping the
  verified configuration attached to the claim.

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

Row 11 (live SSH/SFTP/tunnel keep-alive, #373): **NOT RUN** on any physical
device yet. The v2.9.6 run above predates the foreground keep-alive service
(v2.9.10), and the user-reported background keep-alive success that closed
#356 was not recorded against the row-11 runbook matrix, so it does not count
as row-11 evidence. No verified background-preservation claim may be made
until a runbook run is recorded here.
