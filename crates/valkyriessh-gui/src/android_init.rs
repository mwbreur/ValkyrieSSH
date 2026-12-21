//! Issue #172(b) — the documented startup injection point from
//! docs/design/mobile-companion.md §3.1, implemented as a JNI trampoline.
//!
//! `MainActivity.onCreate` calls `KeystoreBridge.nativeInit(applicationContext)`
//! (wired into the generated scaffold by `.github/workflows/android.yml`); this
//! export captures the JavaVM plus a GC-pinned application-Context reference
//! exactly once (`valkyriessh_core::secrets::android::capture`). Production code
//! then builds the Keystore-backed secret store via `secrets::android::
//! from_captured()` — no manual injection, and no dependency on `ndk_context`
//! (which panics on current tao builds). Compiled for Android targets only;
//! desktop builds never see this file.
//!
//! Panic safety (#205): unwinding across a JNI frame is undefined behaviour /
//! abort, so EVERY export body below is contained with `catch_unwind` and maps a
//! caught panic onto the file's established failure convention — code 2 for the
//! outcome-returning export, and the (still empty) capture slot for the
//! Unit-returning one, whose pinned `V` descriptor leaves no room for a code.

use jni::{sys, EnvUnowned};
use std::panic::{self, AssertUnwindSafe};
use valkyriessh_core::secrets;

/// JNI export backing Kotlin's `@JvmStatic external fun
/// dev.valkyruessh.mobile.KeystoreBridge.nativeInit(context)`.
///
/// Never panics across the JNI boundary: a failed capture leaves the static slot
/// empty, and every later consumer gets a clear "capture missing" error instead.
/// A panic inside this frame is contained by `catch_unwind` (#205); because the
/// export's pinned descriptor returns Unit (`V`, see `SIG_NATIVE_INIT`), there is
/// no code to return — the empty capture slot IS the error signal, exactly the
/// same downstream outcome as a failed capture.
#[no_mangle]
pub unsafe extern "system" fn Java_dev_valkyruessh_mobile_KeystoreBridge_nativeInit(
    env: *mut sys::JNIEnv,
    _class: sys::jclass, // static method: the receiving class object — unused here
    context: sys::jobject,
) {
    // #205 panic safety: contain the frame so a panic can never unwind across JNI.
    // AssertUnwindSafe is deliberate: the closure only touches raw JNI pointers whose
    // validity the JVM guarantees for this call (JNI spec ch. 2/4), so there is no
    // borrowable state to protect — the wrapper makes that intent explicit.
    let captured = panic::catch_unwind(AssertUnwindSafe(|| {
        if env.is_null() || context.is_null() {
            return;
        }
        // SAFETY: JNI guarantees `env` is a valid non-null JNIEnv* for this call and
        // `context` a valid jobject local reference (JNI spec ch. 2/4). `EnvUnowned::from_raw`
        // wraps the pointer without taking ownership, and `with_env` yields an `Env`
        // for `secrets::android::capture` which immediately pins `context` via NewGlobalRef.
        let mut unowned = unsafe { EnvUnowned::from_raw(env) };
        let outcome = unowned.with_env(|env| -> Result<(), jni::errors::Error> {
            if let Err(err) = secrets::android::capture(env, context) {
                // Log-only: panicking here would abort the app at startup. The vault layer
                // surfaces a typed error later if capture never succeeded.
                eprintln!("KeystoreBridge.nativeInit capture failed: {err}");
            }
            Ok(())
        });
        let _ = outcome.into_outcome();
    }));
    if captured.is_err() {
        // Same downstream outcome as a failed capture: the slot stays empty and every
        // later consumer gets the typed "capture missing" error instead of an abort.
        eprintln!(
            "KeystoreBridge.nativeInit panicked — contained at the JNI boundary; capture slot left empty"
        );
    }
}

/// JNI export backing Kotlin's `external fun nativeRunOnce(): Int` (#169 remainder,
/// tracking #182). Runs ONE headless sync round on the WorkManager worker thread —
/// blocking until it finishes so WorkManager can track success and retry — and
/// returns the outcome as a code: 0 skipped (off / not due / no persisted key),
/// 1 ran, 2 failed. Never panics across the boundary: every failure becomes code 2,
/// which Kotlin turns into `Result.retry()` with exponential backoff. Since #205 a
/// panic inside the round is also contained and mapped to code 2 by the same rule.
#[no_mangle]
pub unsafe extern "system" fn Java_dev_valkyruessh_mobile_BackgroundSync_nativeRunOnce(
    _env: *mut sys::JNIEnv,
    _class: sys::jclass,
) -> i32 {
    // #205 panic safety: a panic inside the future would otherwise unwind across JNI
    // (UB/abort). Contain it and map to code 2 — this file's established failure code,
    // which SyncWorker.kt turns into `Result.retry()` with exponential backoff. The
    // behavior is identical when nothing panics. AssertUnwindSafe: the closure only
    // captures raw JNI pointers (no borrowable state).
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
        match tauri::async_runtime::block_on(crate::headless::run_once()) {
            Ok(crate::headless::HeadlessRound::Skipped(reason)) => {
                eprintln!("[vsk-sync] round skipped: {reason}");
                0
            }
            Ok(crate::headless::HeadlessRound::Ran(pushed, warnings)) => {
                eprintln!(
                    "[vsk-sync] round pushed {} entries; {} warning(s)",
                    pushed.len(),
                    warnings.len()
                );
                for warning in &warnings {
                    eprintln!("[vsk-sync] warning: {warning}");
                }
                1
            }
            Err(message) => {
                eprintln!("[vsk-sync] round failed: {message}");
                2
            }
        }
    }));
    match outcome {
        Ok(code) => code,
        Err(_) => {
            eprintln!(
                "[vsk-sync] round panicked — contained at the JNI boundary; reported as failure (code 2)"
            );
            2
        }
    }
}
