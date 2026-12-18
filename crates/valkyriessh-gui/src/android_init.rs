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

use jni::{sys, JNIEnv};
use valkyriessh_core::secrets;

/// JNI export backing Kotlin's `@JvmStatic external fun
/// dev.valkyruessh.mobile.KeystoreBridge.nativeInit(context)`.
///
/// Never panics across the JNI boundary: a failed capture leaves the static slot
/// empty, and every later consumer gets a clear "capture missing" error instead.
#[no_mangle]
pub unsafe extern "system" fn Java_dev_valkyruessh_mobile_KeystoreBridge_nativeInit(
    env: *mut sys::JNIEnv,
    _class: *mut sys::jobject, // static method: the receiving class object — unused here
    context: *mut sys::jobject,
) {
    if env.is_null() || context.is_null() {
        return;
    }
    // SAFETY: JNI guarantees `env` is a valid JNIEnv* for this call and `context`
    // a valid jobject local reference (JNI spec ch. 2/4). `JNIEnv::from_raw`
    // wraps the pointer without taking ownership, exactly like any native-method
    // body would use it; the raw jobject is consumed by core's capture(), which
    // immediately pins it via NewGlobalRef before this frame ends.
    let mut env = match unsafe { JNIEnv::from_raw(env) } {
        Ok(env) => env,
        Err(_) => return,
    };
    if let Err(err) = secrets::android::capture(&mut env, context) {
        // Log-only: panicking here would abort the app at startup. The vault layer
        // surfaces a typed error later if capture never succeeded.
        eprintln!("KeystoreBridge.nativeInit capture failed: {err}");
    }
}
