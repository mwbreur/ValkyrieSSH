//! Platform-neutral secret storage — issue #96, phase 2.
//!
//! A small trait (`SecretStore`) plus two backends:
//!
//! - [`InMemorySecretStore`]: volatile, process-lifetime only. Used by tests and
//!   as the desktop fallback where no platform secure store is required. It never
//!   touches disk at all — that is a deliberate property of this phase, not a
//!   limitation to work around: **no private keys or sync secrets may ever be
//!   written to app preferences or plain files**, on mobile or anywhere else.
//! - `AndroidKeystoreStore` (only compiled under `cfg(target_os = "android")`):
//!   delegates to the reference Kotlin helper in
//!   `mobile/android/keystore/KeystoreBridge.kt`, which stores material inside an
//!   AndroidX `EncryptedSharedPreferences` sealed by a hardware-backed Keystore
//!   `MasterKey` (AES-256-GCM). The Rust side only moves bytes across JNI; the
//!   plaintext never reaches disk outside the encrypted container.
//!
//! ## Implementation contract (normative)
//!
//! 1. Implementations MUST NOT persist plaintext secret material to app
//!    preferences, config files, or any plain file on mobile — and in general not
//!    to any location readable without the platform secure store. Secrets belong
//!    exclusively inside the platform secure storage (Android Keystore / iOS
//!    Keychain) or in process memory with an explicit non-persistence guarantee.
//! 2. Implementations MUST NOT log secret material (no `Debug` output of key
//!    bytes, no tracing of values). Only names, lengths and success/failure may
//!    be logged.
//! 3. Errors must not include the secret itself. [`SecretStoreError`] carries only
//!    a backend description.
//! 4. `InMemorySecretStore` is intentionally volatile: losing secrets on restart
//!    is acceptable (and safe) by contract; persistence is the job of the
//!    platform store, never of this crate's fallback.
//!
//! ## What is proven here, and what is not (honest PARTIAL — issue #96)
//!
//! | Proof | Status in this phase |
//! |---|---|
//! | Trait + `InMemorySecretStore` compile and unit-tested on the host | **done** (tests below) |
//! | Android backend compiles for `aarch64-linux-android` (`cargo check`) | see PR body; local cross-check recorded there, plus CI once phase 1 (#142) is merged |
//! | Kotlin `KeystoreBridge.kt` compiles into the shipped debug APK | **done (JNI boundary hardening)** — android.yml installs the bridge into the scaffold and Gradle compiles it; a host-side test pins its whole static surface to [`SIG_STORE`]/[`SIG_LOAD`]/[`SIG_DELETE`]/[`SIG_WAS_INVALIDATED`]/[`SIG_NATIVE_INIT`] |
//! | Kotlin `KeystoreBridge.kt` behaviour against a real device Keystore | **NOT proven** — runtime proof on a physical device is the open acceptance step of issue #172 |
//! | Production consumer of `SecretStore` | **wired (host-tested)** via [`crate::vault_device`] (issue #172): the device vault layer composes this trait as an ADDITIONAL OS-backed protection around FileVault — desktop keeps FileVault byte-identical because the seam reports inactive there. Physical-device runtime proof is still pending (issue #172 acceptance step). |
//!
//! ## Device layer, invalidation and the biometric gate (issue #172)
//!
//! - The keystore store participates in the real secret path only through
//!   [`crate::vault_device::select_device_layer`], which returns `None` wherever no
//!   hardware-backed handle was injected — never a plaintext fallback.
//! - [`SecretStoreError::failure`] maps KeyPermanentlyInvalidatedException-class
//!   failures to [`SecretStoreFailure::KeystoreInvalidated`]: a typed recovery signal.
//!   Nothing in this path resets or deletes key material silently; explicit
//!   re-enrolment ([`crate::vault_device::DeviceVaultLayer::recover_after_invalidation`])
//!   is the only sanctioned replace route, and vault secrets are never touched —
//!   the master password remains the recovery/export path.
//! - Invalidation classification travels through an explicit flag channel (#172a):
//!   jni-0.21 cannot extract the pending Java throwable, so every op in
//!   `KeystoreBridge.kt` catches KeyPermanentlyInvalidatedException, raises a
//!   @Volatile flag and RETHROWS; the Rust backend clears the pending exception (JNI
//!   spec ch. 2) and reads `wasLastOperationInvalidated` back via [`SIG_WAS_INVALIDATED`]
//!   to raise [`SecretStoreFailure::KeystoreInvalidated`]. The readback itself is
//!   tri-state (#205): flagged / unflagged / unknown — a failed readback is never
//!   collapsed to "not invalidated". Nothing collapses to false/null silently.
//! - Startup injection (§3.1, docs/design/mobile-companion.md): MainActivity.onCreate
//!   calls `KeystoreBridge.nativeInit(applicationContext)` (wired into the scaffold by
//!   `.github/workflows/android.yml`); the JNI trampoline in
//!   crates/valkyriessh-gui/src/android_init.rs captures VM + application Context once
//!   ([`crate::secrets::android::capture`]) and production code builds the store via
//!   [`crate::secrets::android::from_captured`] — no `ndk_context` dependency.
//! - The biometric user-auth gate in `KeystoreBridge.kt` (`BIOMETRIC_GATE_ENABLED`)
//!   stays opt-in (false). Flipping it is a phase-5 decision point, pinned by the
//!   host test below; this change does not flip it.

use std::collections::BTreeMap;
use std::sync::RwLock;

/// Errors returned by [`SecretStore`] operations.
///
/// Carries a backend description only — never the secret material itself
/// (contract point 3 above).
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("secret store failure: {0}")]
pub struct SecretStoreError(pub String);

impl SecretStoreError {
    fn backend(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

/// Typed outcome of a [`SecretStoreError`] — which recovery path applies.
///
/// Classification is deliberately string-based and platform-neutral so host tests
/// can exercise it without a device: any backend that surfaces the
/// KeyPermanentlyInvalidatedException class name (or its plain-English phrasing)
/// lands on [`SecretStoreFailure::KeystoreInvalidated`]. The Android JNI path feeds
/// the classifier through the invalidation flag channel (#172a): jni-0.21 cannot
/// extract the pending throwable, so the backend clears it and reads
/// `wasLastOperationInvalidated` rather than parsing exception text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretStoreFailure {
    /// Generic backend failure; surface or retry as-is.
    Backend,
    /// The Keystore key was permanently invalidated (KeyPermanentlyInvalidatedException
    /// class). Recovery must be EXPLICIT re-enrolment — never an automatic reset or
    /// silent delete, and never treated as "absent".
    KeystoreInvalidated,
}

impl SecretStoreError {
    /// Typed recovery signal for this failure (see [`SecretStoreFailure`]).
    pub fn failure(&self) -> SecretStoreFailure {
        let msg = self.0.to_ascii_lowercase();
        if msg.contains("keypermanentlyinvalidated") || msg.contains("permanently invalidated") {
            SecretStoreFailure::KeystoreInvalidated
        } else {
            SecretStoreFailure::Backend
        }
    }
}

/// Tri-state outcome of the invalidation-flag readback (#172a / #205).
///
/// After a Java exception the Android backend reads Kotlin's
/// `wasLastOperationInvalidated` to decide between typed re-enrolment (flagged),
/// generic backend failure (unflagged), or an explicitly unclassified outcome (the
/// readback itself failed). Collapsing the third state into "not invalidated" hid a
/// possible KeyPermanentlyInvalidatedException behind a generic `Backend` error and
/// steered recovery to retry instead of re-enrolment (#205) — so the three outcomes
/// stay distinct. Platform-neutral like [`SecretStoreFailure`], so host tests
/// exercise it without a device; the Android backend feeds its JNI result chain
/// through [`InvalidationReadback::from_answer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidationReadback {
    /// The flag channel definitively answered `true`: the failed op hit
    /// KeyPermanentlyInvalidatedException — typed re-enrolment signal.
    Flagged,
    /// The flag channel definitively answered `false`: the Java exception was not an
    /// invalidation — generic backend failure.
    Unflagged,
    /// The readback itself failed outright (class lookup, JNI call or jvalue
    /// conversion error). Distinct from a definitive "not invalidated": neither
    /// recovery path is proven — never guess (#205).
    Unknown,
}

impl InvalidationReadback {
    /// Classify the raw flag-channel outcome. `Ok(true)`/`Ok(false)` are definitive
    /// JVM answers; any error of the readback maps to [`InvalidationReadback::Unknown`],
    /// never to "not invalidated".
    pub fn from_answer(answer: &Result<bool, String>) -> Self {
        match answer {
            Ok(true) => Self::Flagged,
            Ok(false) => Self::Unflagged,
            Err(_) => Self::Unknown,
        }
    }
}

/// Platform-neutral secret storage.
///
/// Operations are blocking by design: every real backend (Android Keystore over
/// JNI, Keychain on iOS) is itself synchronous, and callers that need async
/// behaviour can wrap with `tokio::task::spawn_blocking`. Keeping the trait
/// blocking avoids forcing an executor choice into the core crate.
///
/// See the module-level contract for what implementations MUST NOT do (notably:
/// never persist plaintext secrets to app preferences or plain files).
pub trait SecretStore: Send + Sync {
    /// Store `secret` under `name`, replacing any previous value.
    fn store_secret(&self, name: &str, secret: &[u8]) -> Result<(), SecretStoreError>;

    /// Load the secret stored under `name`. `Ok(None)` means "no such secret";
    /// an error means the backend itself failed (never "corrupted but usable" —
    /// same discipline as the vault/sync layer).
    fn load_secret(&self, name: &str) -> Result<Option<Vec<u8>>, SecretStoreError>;

    /// Delete the secret stored under `name`. Idempotent: deleting a missing
    /// name is `Ok(())`, not an error.
    fn delete_secret(&self, name: &str) -> Result<(), SecretStoreError>;
}

/// Volatile in-process secret store — the test double and desktop fallback.
///
/// Holds secrets only in process memory; never touches disk, never logs values.
/// Secrets are lost on restart by design (module contract point 4). This type is
/// deliberately minimal: it exists so contract tests, unit tests of consumers,
/// and desktop builds have a safe store without any persistence dependency.
#[derive(Default)]
pub struct InMemorySecretStore {
    inner: RwLock<BTreeMap<String, Vec<u8>>>,
}

impl InMemorySecretStore {
    /// Create an empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

// Deliberately no `Debug` impl: it would print stored secret bytes (contract 2).

impl SecretStore for InMemorySecretStore {
    fn store_secret(&self, name: &str, secret: &[u8]) -> Result<(), SecretStoreError> {
        let mut inner = self
            .inner
            .write()
            .map_err(|_| SecretStoreError::backend("in-memory secret store lock poisoned"))?;
        inner.insert(name.to_string(), secret.to_vec());
        Ok(())
    }

    fn load_secret(&self, name: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
        let inner = self
            .inner
            .read()
            .map_err(|_| SecretStoreError::backend("in-memory secret store lock poisoned"))?;
        Ok(inner.get(name).cloned())
    }

    fn delete_secret(&self, name: &str) -> Result<(), SecretStoreError> {
        let mut inner = self
            .inner
            .write()
            .map_err(|_| SecretStoreError::backend("in-memory secret store lock poisoned"))?;
        inner.remove(name);
        Ok(())
    }
}

/// Android Keystore backend — compiled only on Android targets.
///
/// Talks to the reference Kotlin helper `dev.valkyruessh.mobile.KeystoreBridge`
/// (source: `mobile/android/keystore/KeystoreBridge.kt`) over JNI. The JVM and
/// Context must be supplied by the caller at construction time — captured once
/// at app start (e.g. from `MainActivity.onCreate`), because relying on
/// `ndk_context::android_context()` panics on current tao builds (documented in
/// `docs/design/mobile-companion.md` §3.1). The `jni` dependency is scoped to
/// `cfg(target_os = "android")` in Cargo.toml, so desktop builds are untouched.
///
/// NOT runtime-proven: this backend compiles for the Android target but has not
/// been exercised against a real device Keystore — that is the open acceptance step
/// of issue #172 (device smoke test on the sideloaded APK).
/// JNI contract constants for the Android Keystore bridge — compiled on every
/// platform so host-side tests can keep them in sync with
/// `mobile/android/keystore/KeystoreBridge.kt` (see the sync test below). The
/// Android backend that uses them exists only under `cfg(target_os = "android")`.
///
/// `KEYSTORE_BRIDGE_JNI_CLASS` is the JVM internal name (slashes, not dots) of
/// Kotlin `package dev.valkyruessh.mobile` + `object KeystoreBridge`. The five
/// descriptors match the @JvmStatic-declared functions' JVM signatures exactly; a
/// change on either side without the other fails
/// `keystore_bridge_kotlin_matches_jni_contract`.
pub const KEYSTORE_BRIDGE_JNI_CLASS: &str = "dev/valkyruessh/mobile/KeystoreBridge";
pub const SIG_STORE: &str = "(Landroid/content/Context;Ljava/lang/String;[B)Z";
pub const SIG_LOAD: &str = "(Landroid/content/Context;Ljava/lang/String;)[B";
pub const SIG_DELETE: &str = "(Landroid/content/Context;Ljava/lang/String;)Z";

/// Startup-injection entry point (§3.1) — Kotlin `external fun nativeInit(context)`.
/// Rust never calls it; the constant exists so the sync test pins the WHOLE static
/// surface. Implemented by the trampoline in crates/valkyriessh-gui/src/android_init.rs.
pub const SIG_NATIVE_INIT: &str = "(Landroid/content/Context;)V";

/// Invalidation flag readback (#172a) — Kotlin `fun wasLastOperationInvalidated(): Boolean`.
pub const SIG_WAS_INVALIDATED: &str = "()Z";

/// Background-sync JNI surface (#169 remainder / #182; pinned per #205) — Kotlin
/// `object BackgroundSync` (mobile/android/sync/BackgroundSync.kt), implemented by
/// the trampoline in crates/valkyriessh-gui/src/android_init.rs. Its single
/// @JvmStatic export returns the 0=skipped / 1=ran / 2=failed codes SyncWorker.kt
/// maps onto WorkManager success/retry. The constants exist so the sync test pins
/// the whole surface against the Kotlin source and the Rust export.
pub const BACKGROUND_SYNC_JNI_CLASS: &str = "dev/valkyruessh/mobile/BackgroundSync";

/// Descriptor of `@JvmStatic external fun nativeRunOnce(): Int` — no parameters, JVM
/// `int` return.
pub const SIG_NATIVE_RUN_ONCE: &str = "()I";

#[cfg(target_os = "android")]
pub mod android {
    use jni::errors::Error as JniError;
    use jni::objects::{GlobalRef, JByteArray, JObject, JValue};
    use jni::{JNIEnv, JavaVM};
    use std::sync::{Arc, OnceLock};

    /// JNI name of the reference Kotlin helper (see mobile/android/keystore/KeystoreBridge.kt).
    pub const KEYSTORE_BRIDGE_CLASS: &str = super::KEYSTORE_BRIDGE_JNI_CLASS;

    /// Process-wide slot for the §3.1 startup capture — filled exactly once by the
    /// `KeystoreBridge.nativeInit` JNI export on the app main thread (see
    /// crates/valkyriessh-gui/src/android_init.rs).
    static CAPTURED_STORE: OnceLock<Arc<AndroidKeystoreStore>> = OnceLock::new();

    /// §3.1 capture point (docs/design/mobile-companion.md): called from the Rust-side
    /// trampoline for Kotlin `nativeInit(applicationContext)`. Stores VM + GC-pinned
    /// application Context once; repeat calls are ignored (first capture wins) and
    /// nothing ever panics across the JNI boundary.
    pub fn capture(
        env: &mut JNIEnv<'_>,
        context: jni::sys::jobject,
    ) -> Result<(), super::SecretStoreError> {
        let vm = env.get_java_vm().map_err(|e| from_jni("get_java_vm", e))?;
        // SAFETY: JNI guarantees `context` is a valid local reference for the duration
        // of this native call (JNI spec ch. 2); `from_raw` wraps it without taking
        // ownership, and `new_global_ref` pins it via NewGlobalRef before this frame
        // ends — the global ref outlives the local one by design.
        let ctx: JObject<'_> = unsafe { JObject::from_raw(context) };
        let store = AndroidKeystoreStore::new(vm, &ctx)?;
        // First capture wins; a repeat nativeInit (e.g. activity recreation) is harmless.
        let _ = CAPTURED_STORE.set(Arc::new(store));
        Ok(())
    }

    /// `AndroidKeystoreStore` — SecretStore backed by AndroidX
    /// EncryptedSharedPreferences with a hardware-backed MasterKey.
    pub struct AndroidKeystoreStore {
        vm: JavaVM,
        context: GlobalRef,
    }

    impl AndroidKeystoreStore {
        /// Build the store from a JVM and app Context captured at startup.
        ///
        /// # Errors
        /// Returns [`SecretStoreError`] if the thread cannot be attached to the VM
        /// or the Context global reference cannot be created. The error never
        /// carries secret material.
        pub fn new(vm: JavaVM, context: &JObject<'_>) -> Result<Self, super::SecretStoreError> {
            // Scoped so the attach guard's borrow of `vm` ends before `Self` moves it.
            let context = {
                let guard = vm
                    .attach_current_thread()
                    .map_err(|e| from_jni("attach_current_thread", e))?;
                guard
                    .new_global_ref(context)
                    .map_err(|e| from_jni("new_global_ref(context)", e))?
            };
            Ok(Self { vm, context })
        }

        /// Build the shared production store from the §3.1 startup capture (see
        /// [`capture`]). `Err` when injection never ran, so callers get a typed
        /// "vault layer inactive" signal instead of a panic; the `Arc` feeds
        /// `vault_device::select_device_layer` directly as `Arc<dyn SecretStore>`.
        pub fn from_captured() -> Result<Arc<Self>, super::SecretStoreError> {
            CAPTURED_STORE.get().cloned().ok_or_else(|| {
                super::SecretStoreError::backend(
                    "keystore capture missing — startup injection (§3.1) never ran",
                )
            })
        }

        fn with_env<R>(
            &self,
            op: &str,
            f: impl FnOnce(&mut JNIEnv<'_>) -> Result<R, JniError>,
        ) -> Result<R, super::SecretStoreError> {
            let mut guard = self
                .vm
                .attach_current_thread()
                .map_err(|e| from_jni(op, e))?;
            let env = &mut *guard;
            // `&mut *env` reborrows so `env` stays usable on the error path below.
            let result = f(&mut *env);
            match result {
                Ok(value) => Ok(value),
                Err(e) => Err(Self::classify_java_failure(op, e, env)),
            }
        }

        /// #172a error classification: jni-0.21 records a thrown Java exception as
        /// `JavaException` but LEAVES the throwable pending (documented behaviour).
        /// Clear it first — JNI spec ch. 2 allows only exception-handling calls while
        /// one is pending — then read the Kotlin flag channel
        /// (`wasLastOperationInvalidated`). A flagged op means
        /// KeyPermanentlyInvalidatedException → typed recovery signal; unflagged Java
        /// exceptions fall back to the generic backend error. The readback itself is
        /// tri-state (#205): when the flag channel cannot be read at all, the outcome
        /// is explicitly UNCLASSIFIED — never collapsed to "not invalidated". Never
        /// silent, never "absent", never a guess.
        fn classify_java_failure(
            op: &str,
            e: JniError,
            env: &mut JNIEnv<'_>,
        ) -> super::SecretStoreError {
            if !matches!(e, JniError::JavaException) {
                return from_jni(op, e);
            }
            // Clear so further JNI calls are legal; if even this fails there is
            // nothing typed left to salvage.
            if env.exception_clear().is_err() {
                return from_jni(op, e);
            }
            // Tri-state readback (#205): keep the flag-channel call's error so an
            // outright failed readback stays distinct from a definitive "not
            // invalidated" answer. jni errors describe JNI-level failures only —
            // never secret material (contract 3).
            let answer = Self::bridge_class(env)
                .and_then(|class| {
                    env.call_static_method(
                        &class,
                        "wasLastOperationInvalidated",
                        super::SIG_WAS_INVALIDATED,
                        &[],
                    )
                    .and_then(|value| value.z())
                })
                .map_err(|e| e.to_string());
            match super::InvalidationReadback::from_answer(&answer) {
                super::InvalidationReadback::Flagged => super::SecretStoreError::backend(format!(
                    "{op}: KeyPermanentlyInvalidatedException — keystore key permanently \
                     invalidated (flag handshake, #172a); explicit re-enrolment required"
                )),
                super::InvalidationReadback::Unflagged => from_jni(op, e),
                // The readback itself failed: neither recovery path is proven. This
                // must not read as "not invalidated", or a genuine
                // KeyPermanentlyInvalidatedException would steer recovery to retry
                // instead of re-enrolment (#205).
                super::InvalidationReadback::Unknown => {
                    let reason = answer
                        .as_ref()
                        .err()
                        .map(String::as_str)
                        .unwrap_or("unavailable");
                    super::SecretStoreError::backend(format!(
                        "{op}: Java exception but the invalidation-flag readback failed \
                         ({reason}) — outcome unclassified; neither re-enrolment nor plain \
                         retry is proven"
                    ))
                }
            }
        }

        /// Store `secret` under `name` in the Keystore-encrypted container.
        pub fn store(&self, name: &str, secret: &[u8]) -> Result<(), super::SecretStoreError> {
            self.with_env("storeSecret", |env| {
                let class = Self::bridge_class(env)?;
                let jname: JObject<'_> = env.new_string(name)?.into();
                let jsecret: JObject<'_> = env.byte_array_from_slice(secret)?.into();
                let ctx = self.context.as_obj();
                let args: Vec<JValue<'_, '_>> =
                    vec![(&ctx).into(), (&jname).into(), (&jsecret).into()];
                let ok: bool = env
                    .call_static_method(&class, "storeSecret", super::SIG_STORE, &args)?
                    .z()?;
                if ok {
                    Ok(())
                } else {
                    Err(JniError::JavaException)
                }
            })
        }

        /// Load the secret stored under `name`; `Ok(None)` if absent.
        pub fn load(&self, name: &str) -> Result<Option<Vec<u8>>, super::SecretStoreError> {
            self.with_env("loadSecret", |env| {
                let class = Self::bridge_class(env)?;
                let jname: JObject<'_> = env.new_string(name)?.into();
                let ctx = self.context.as_obj();
                let args: Vec<JValue<'_, '_>> = vec![(&ctx).into(), (&jname).into()];
                let ret = env.call_static_method(&class, "loadSecret", super::SIG_LOAD, &args)?;
                // Kotlin `ByteArray?` -> byte[] or null. Distinguish absent from empty.
                let obj: JObject<'_> = ret.l()?;
                if obj.as_raw().is_null() {
                    return Ok(None);
                }
                // SAFETY: `obj` is the byte[] this closure just received from the
                // JVM in this local frame; no other JByteArray represents it, and
                // it does not outlive `env`. Consuming the raw pointer here keeps
                // exactly one wrapper alive (JObject was moved into this call).
                let bytes = unsafe { JByteArray::from_raw(obj.as_raw()) };
                let len = env.get_array_length(&bytes)? as usize;
                let mut raw: Vec<jni::sys::jbyte> = vec![0; len];
                if len > 0 {
                    env.get_byte_array_region(&bytes, 0, &mut raw)?;
                }
                Ok(Some(raw.into_iter().map(|b| b as u8).collect()))
            })
        }

        /// Delete the secret stored under `name`; idempotent (an absent name still
        /// commits and reports `true`). A failed container write surfaces as `Err`
        /// instead of a silent success — same mapping as [`Self::store`] (#188).
        pub fn delete(&self, name: &str) -> Result<(), super::SecretStoreError> {
            self.with_env("deleteSecret", |env| {
                let class = Self::bridge_class(env)?;
                let jname: JObject<'_> = env.new_string(name)?.into();
                let ctx = self.context.as_obj();
                let args: Vec<JValue<'_, '_>> = vec![(&ctx).into(), (&jname).into()];
                let ok: bool = env
                    .call_static_method(&class, "deleteSecret", super::SIG_DELETE, &args)?
                    .z()?;
                if ok {
                    Ok(())
                } else {
                    // Kotlin reports `false` when the container commit failed —
                    // an error path (#188), not a silent success.
                    Err(JniError::JavaException)
                }
            })
        }

        fn bridge_class<'local>(
            env: &mut JNIEnv<'local>,
        ) -> Result<jni::objects::JClass<'local>, JniError> {
            env.find_class(KEYSTORE_BRIDGE_CLASS)
        }
    }

    impl super::SecretStore for AndroidKeystoreStore {
        fn store_secret(&self, name: &str, secret: &[u8]) -> Result<(), super::SecretStoreError> {
            self.store(name, secret)
        }

        fn load_secret(&self, name: &str) -> Result<Option<Vec<u8>>, super::SecretStoreError> {
            self.load(name)
        }

        fn delete_secret(&self, name: &str) -> Result<(), super::SecretStoreError> {
            self.delete(name)
        }
    }

    /// Map a jni error to our neutral error type. Never includes secret bytes —
    /// jni errors describe JNI-level failures only (contract 3).
    fn from_jni(op: &str, e: JniError) -> super::SecretStoreError {
        super::SecretStoreError::backend(format!("{op}: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contract suite, parameterised over any `SecretStore` implementation.
    /// Both the in-memory backend and (on Android) the Keystore backend must pass.
    fn secret_store_contract(store: &dyn SecretStore) {
        // Round trip: store then load returns identical bytes.
        store
            .store_secret("host/id_ed25519", b"secret-material")
            .expect("store");
        assert_eq!(
            store.load_secret("host/id_ed25519").expect("load"),
            Some(b"secret-material".to_vec())
        );

        // Missing name is Ok(None), not an error.
        assert_eq!(
            store.load_secret("does-not-exist").expect("load missing"),
            None
        );

        // Overwrite replaces the value; old material is gone.
        store
            .store_secret("host/id_ed25519", b"rotated")
            .expect("overwrite");
        assert_eq!(
            store
                .load_secret("host/id_ed25519")
                .expect("load overwritten"),
            Some(b"rotated".to_vec())
        );

        // Delete removes; load afterwards is Ok(None).
        store.delete_secret("host/id_ed25519").expect("delete");
        assert_eq!(
            store
                .load_secret("host/id_ed25519")
                .expect("load after delete"),
            None
        );

        // Delete is idempotent — deleting a missing name succeeds.
        store
            .delete_secret("never-stored")
            .expect("idempotent delete");

        // Empty secrets are stored and returned as empty, not collapsed to None.
        store.store_secret("empty", b"").expect("store empty");
        assert_eq!(
            store.load_secret("empty").expect("load empty"),
            Some(vec![])
        );
    }

    #[test]
    fn in_memory_store_passes_contract() {
        secret_store_contract(&InMemorySecretStore::new());
    }

    /// A third-party-style backend: proves the trait is usable outside this crate
    /// and that a mock can record calls for consumer tests. Mirrors what a real
    /// platform adapter would look like structurally.
    #[derive(Default)]
    struct RecordingMockStore {
        calls: std::sync::atomic::AtomicUsize,
        inner: InMemorySecretStore,
    }

    impl SecretStore for RecordingMockStore {
        fn store_secret(&self, name: &str, secret: &[u8]) -> Result<(), SecretStoreError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner.store_secret(name, secret)
        }
        fn load_secret(&self, name: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
            self.inner.load_secret(name)
        }
        fn delete_secret(&self, name: &str) -> Result<(), SecretStoreError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner.delete_secret(name)
        }
    }

    #[test]
    fn mock_backend_passes_contract() {
        let store = RecordingMockStore::default();
        secret_store_contract(&store);
        assert!(store.calls.load(std::sync::atomic::Ordering::SeqCst) >= 2);
    }

    #[test]
    fn stores_are_isolated_between_instances() {
        let a = InMemorySecretStore::new();
        let b = InMemorySecretStore::new();
        a.store_secret("k", b"v").expect("store");
        assert_eq!(b.load_secret("k").expect("load"), None);
    }

    #[test]
    fn error_type_never_carries_secrets() {
        // SecretStoreError is a backend description only; its Debug output must
        // not be able to include key material beyond what the backend itself put
        // in the message (our backends only ever format names/op codes).
        let err = SecretStoreError::backend("synthetic");
        assert!(format!("{err:?}").contains("synthetic"));
        assert!(!format!("{err:?}").contains("secret-material"));
    }

    /// Issue #172: KeyPermanentlyInvalidatedException-class failures must map to a
    /// typed recovery signal — host-testable without a device, and the same
    /// classifier the Android JNI path feeds through its invalidation flag channel.
    #[test]
    fn invalidation_errors_classify_as_typed_recovery_signal() {
        let invalidated = SecretStoreError::backend(
            "android.security.keystore.KeyPermanentlyInvalidatedException: key \
             permanently invalidated after credential re-enrolment",
        );
        assert_eq!(
            invalidated.failure(),
            SecretStoreFailure::KeystoreInvalidated
        );

        // Plain-English phrasing classifies too (a backend that localises the message).
        let plain = SecretStoreError::backend("the keystore key was permanently invalidated");
        assert_eq!(plain.failure(), SecretStoreFailure::KeystoreInvalidated);

        // Everything else stays a generic backend failure — never misclassified as
        // invalidation (which would invite an unnecessary re-enrolment).
        let generic = SecretStoreError::backend("keystore transport failure");
        assert_eq!(generic.failure(), SecretStoreFailure::Backend);
    }

    /// Issue #205: the invalidation-flag readback keeps three DISTINCT outcomes — a
    /// definitive "not invalidated" answer and an outright failed readback are not the
    /// same thing. Collapsing them (the old `.ok().and_then(..).unwrap_or(false)`) hid
    /// a possible KeyPermanentlyInvalidatedException behind a generic Backend error.
    #[test]
    fn invalidation_readback_is_tri_state_not_collapsed() {
        // (a) definitive "yes" — typed re-enrolment signal path.
        let flagged: Result<bool, String> = Ok(true);
        assert_eq!(
            InvalidationReadback::from_answer(&flagged),
            InvalidationReadback::Flagged
        );
        // (b) definitive "no" — generic backend failure path.
        let unflagged: Result<bool, String> = Ok(false);
        assert_eq!(
            InvalidationReadback::from_answer(&unflagged),
            InvalidationReadback::Unflagged
        );
        // (c) readback failed outright (class lookup / JNI call / jvalue conversion):
        //     explicitly unclassified — never collapsed to Unflagged.
        let failed: Result<bool, String> = Err("JNI error: ExceptionCheck".to_string());
        assert_eq!(
            InvalidationReadback::from_answer(&failed),
            InvalidationReadback::Unknown
        );
        // Pairwise distinct: no two outcomes share a variant.
        assert_ne!(
            InvalidationReadback::Flagged,
            InvalidationReadback::Unflagged
        );
        assert_ne!(
            InvalidationReadback::Unflagged,
            InvalidationReadback::Unknown
        );
        assert_ne!(InvalidationReadback::Flagged, InvalidationReadback::Unknown);
    }

    /// Issue #172 deliverable: the biometric user-auth gate stays OPT-IN. Flipping
    /// `BIOMETRIC_GATE_ENABLED` in KeystoreBridge.kt is a phase-5 decision point and
    /// must fail this test until that decision is made deliberately.
    #[test]
    fn biometric_gate_stays_opt_in_pending_phase5_decision() {
        assert!(
            KEYSTORE_BRIDGE_KT.contains("BIOMETRIC_GATE_ENABLED = false"),
            "biometric gate must remain disabled (opt-in) until the phase-5 decision; \
             flipping it is a deliberate change that updates this test"
        );
    }

    /// Phase-2 honesty gate: the Android backend is cfg-gated and must NOT be
    /// required (or referenced) by host builds. On non-Android hosts this test
    /// only documents/locks that gating; the positive compile proof for the
    /// Android path is `cargo check --target aarch64-linux-android` (PR body +
    /// CI via the phase-1 workflow once #142 is in effect).
    // `cfg!` does not remove code from compilation, so the two sides of this
    // gate are separate cfg-gated test functions rather than one runtime branch.
    #[cfg(not(target_os = "android"))]
    #[test]
    // The assertion is deliberately constant: its whole job is to prove the
    // cfg-gate compiles out on host targets.
    #[allow(clippy::assertions_on_constants)]
    fn android_backend_is_cfg_gated_off_host() {
        // On host: the android module must not exist, so nothing here can even
        // name AndroidKeystoreStore — cfg!(...) documents the expectation and
        // the trait tests above run regardless of platform.
        // Host builds must never pull in jni: the dependency is scoped under
        // [target.'cfg(target_os = "android")'.dependencies] in Cargo.toml.
        assert!(!cfg!(target_os = "android"));
    }

    #[cfg(target_os = "android")]
    #[test]
    fn android_backend_exists_on_android_target() {
        // On an Android build the Keystore backend must be nameable. Runtime proof
        // against a real device is the open acceptance step of issue #172 — this test
        // intentionally does not attempt any JNI call here.
        assert_eq!(
            android::KEYSTORE_BRIDGE_CLASS,
            "dev/valkyruessh/mobile/KeystoreBridge"
        );
    }

    /// The Kotlin helper the Android backend calls over JNI (phase 2 reference).
    /// Embedded so host CI can verify it stays in sync with the Rust side.
    const KEYSTORE_BRIDGE_KT: &str =
        include_str!("../../../mobile/android/keystore/KeystoreBridge.kt");

    /// Kotlin trigger for OS-scheduled background sync (#169 remainder / #182; pinned
    /// per #205 — nothing used to pin `BackgroundSync.nativeRunOnce` against it).
    const BACKGROUND_SYNC_KT: &str = include_str!("../../../mobile/android/sync/BackgroundSync.kt");

    /// The Rust trampoline implementing the BackgroundSync export (#205 pin target):
    /// its `#[no_mangle]` symbol must match the Kotlin-derived JNI name.
    const ANDROID_INIT_RS: &str =
        include_str!("../../../crates/valkyriessh-gui/src/android_init.rs");

    /// Map a Kotlin type from the bridge's signatures to its JNI descriptor.
    /// Only the small closed set the bridge uses is legal; anything else fails
    /// loudly so a new parameter type cannot silently desync the contract.
    fn kotlin_type_to_jni(ty: &str) -> &'static str {
        match ty.trim().trim_end_matches('?') {
            "Context" => "Landroid/content/Context;",
            "String" => "Ljava/lang/String;",
            "ByteArray" => "[B",
            "Boolean" => "Z",
            "Unit" => "V",
            other => panic!("unmapped Kotlin type in KeystoreBridge signature: {other}"),
        }
    }

    /// Phase-3 JNI boundary sync gate: the Rust constants are meaningless unless
    /// they match the Kotlin helper that ships beside them. This derives the JVM
    /// class name and method descriptors from `KeystoreBridge.kt` *independently*
    /// of the constants, then compares — so changing either side without the
    /// other fails host CI (and PR checks), before any device is involved.
    #[test]
    fn keystore_bridge_kotlin_matches_jni_contract() {
        // 1) Class identity: `package X` + top-level `object Y` must produce
        //    exactly KEYSTORE_BRIDGE_JNI_CLASS (slashes, not dots).
        let mut package = None;
        let mut object_name = None;
        for line in KEYSTORE_BRIDGE_KT.lines() {
            if let Some(p) = line.strip_prefix("package ") {
                package = Some(p.trim().to_string());
            } else if let Some(o) = line.strip_prefix("object ") {
                object_name = Some(o.trim().trim_end_matches('{').trim().to_string());
            }
        }
        let pkg = package.expect("KeystoreBridge.kt declares a package");
        let obj = object_name.expect("KeystoreBridge.kt declares an object");
        let derived_class = format!("{}/{}", pkg.replace('.', "/"), obj);
        assert_eq!(derived_class, KEYSTORE_BRIDGE_JNI_CLASS);

        // 2) Method descriptors: parse each `fun NAME(a: T, ...): R` that is
        //    @JvmStatic-annotated and rebuild its JVM descriptor.
        let lines: Vec<&str> = KEYSTORE_BRIDGE_KT.lines().collect();
        let mut funs = std::collections::BTreeMap::new();
        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            // Plain AND `external` declarations are both part of the static surface —
            // `nativeInit` is external (Rust-implemented) but Kotlin-declared, and its
            // descriptor must stay pinned too.
            let Some(rest) = trimmed
                .strip_prefix("fun ")
                .or_else(|| trimmed.strip_prefix("external fun "))
            else {
                continue;
            };
            // The bridge's public API must be static: Rust calls call_static_method.
            assert!(
                i > 0 && lines[i - 1].trim_start().starts_with("@JvmStatic"),
                "{} must carry @JvmStatic — the Rust side calls it statically",
                rest.split('(').next().unwrap_or("?")
            );
            let open = rest.find('(').expect("parameter list");
            let name = &rest[..open];
            let after = &rest[open..];
            let close = after.find(')').expect("closing paren");
            let params = &after[1..close];
            let ret = after[close + 1..]
                .trim_start()
                .strip_prefix(':')
                .expect("return type")
                .split_whitespace()
                .next()
                .expect("return type token");
            let mut desc = String::from("(");
            for p in params.split(',').filter(|p| !p.trim().is_empty()) {
                let ty = p.split(':').nth(1).expect("param has a type").trim();
                desc.push_str(kotlin_type_to_jni(ty));
            }
            desc.push(')');
            desc.push_str(kotlin_type_to_jni(ret));
            funs.insert(name.to_string(), desc);
        }

        assert_eq!(funs.get("storeSecret").map(String::as_str), Some(SIG_STORE));
        assert_eq!(funs.get("loadSecret").map(String::as_str), Some(SIG_LOAD));
        assert_eq!(
            funs.get("deleteSecret").map(String::as_str),
            Some(SIG_DELETE)
        );
        // #172a flag channel + §3.1 injection entry point are pinned too — the
        // invalidation handshake is only sound when both sides agree on descriptors.
        assert_eq!(
            funs.get("wasLastOperationInvalidated").map(String::as_str),
            Some(SIG_WAS_INVALIDATED)
        );
        assert_eq!(
            funs.get("nativeInit").map(String::as_str),
            Some(SIG_NATIVE_INIT)
        );
        // Exactly these five static functions — no undeclared surface crossing
        // the JNI boundary.
        assert_eq!(
            funs.len(),
            5,
            "KeystoreBridge exposes only store/load/delete/invalidation-flag/nativeInit"
        );
    }

    /// Issue #172(a) Kotlin-side contract: every op must raise the @Volatile flag AND
    /// RETHROW KeyPermanentlyInvalidatedException — collapsing it to false/null would
    /// erase the typed recovery signal Rust reads back through the flag channel.
    /// Pinned host-side so a regression fails CI without any device.
    #[test]
    fn keystore_bridge_kotlin_rethrows_invalidation_with_flag() {
        let kt = KEYSTORE_BRIDGE_KT;
        assert_eq!(
            kt.matches("catch (e: KeyPermanentlyInvalidatedException)")
                .count(),
            3,
            "store/load/delete must each catch the invalidation exception specifically"
        );
        assert_eq!(
            kt.matches("lastInvalidated = true").count(),
            3,
            "every invalidation catch must raise the flag Rust reads back (#172a)"
        );
        assert_eq!(
            kt.matches("throw e").count(),
            3,
            "invalidation must be RETHROWN — never collapsed to false/null"
        );
        // The flag is @Volatile + private, readable only through the pinned static.
        assert!(kt.contains("@Volatile"));
        assert!(kt.contains("private var lastInvalidated = false"));
        // §3.1 startup-injection entry point: external (Rust-implemented), Unit-returning.
        assert!(kt.contains("external fun nativeInit(context: Context): Unit"));
    }

    /// Issue #205 JNI-boundary pin (BackgroundSync leg): nothing used to pin
    /// `nativeRunOnce` against `mobile/android/sync/BackgroundSync.kt`, so a future
    /// Kotlin edit would surface only as an on-device UnsatisfiedLinkError — the exact
    /// class both historical JNI bugs were. This derives class name and descriptor
    /// from the Kotlin side INDEPENDENTLY of the Rust constants, then pins both
    /// against the trampoline source, mirroring `keystore_bridge_kotlin_matches_jni_contract`.
    #[test]
    fn background_sync_kotlin_matches_jni_contract() {
        // 1) Class identity: `package X` + top-level `object Y` must produce exactly
        //    BACKGROUND_SYNC_JNI_CLASS (slashes, not dots).
        let mut package = None;
        let mut object_name = None;
        for line in BACKGROUND_SYNC_KT.lines() {
            if let Some(p) = line.strip_prefix("package ") {
                package = Some(p.trim().to_string());
            } else if let Some(o) = line.strip_prefix("object ") {
                object_name = Some(o.trim().trim_end_matches('{').trim().to_string());
            }
        }
        let pkg = package.expect("BackgroundSync.kt declares a package");
        let obj = object_name.expect("BackgroundSync.kt declares an object");
        assert_eq!(
            format!("{}/{}", pkg.replace('.', "/"), obj),
            BACKGROUND_SYNC_JNI_CLASS
        );

        // 2) Descriptor: `@JvmStatic external fun nativeRunOnce(): Int` must rebuild to
        //    exactly SIG_NATIVE_RUN_ONCE.
        let lines: Vec<&str> = BACKGROUND_SYNC_KT.lines().collect();
        let mut descriptor: Option<&str> = None;
        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let Some(rest) = trimmed.strip_prefix("external fun nativeRunOnce") else {
                continue;
            };
            assert!(
                i > 0 && lines[i - 1].trim_start().starts_with("@JvmStatic"),
                "nativeRunOnce must carry @JvmStatic — the Rust side exports it as a static JNI symbol"
            );
            let after = rest.trim_start();
            // The '(' must exist for the descriptor to rebuild; only its presence is asserted.
            let _open = after.find('(').expect("parameter list");
            let close = after.find(')').expect("closing paren");
            assert!(
                after[1..close].trim().is_empty(),
                "nativeRunOnce must keep zero JVM parameters — its descriptor is pinned"
            );
            let ret = after[close + 1..]
                .trim_start()
                .strip_prefix(':')
                .expect("return type")
                .split_whitespace()
                .next()
                .expect("return type token");
            // JVM `int` — the 0/1/2 outcome codes SyncWorker.kt maps to success/retry.
            assert_eq!(
                ret, "Int",
                "nativeRunOnce must keep returning Int (0=skipped / 1=ran / 2=failed)"
            );
            descriptor = Some("()I");
        }
        assert_eq!(
            descriptor,
            Some(SIG_NATIVE_RUN_ONCE),
            "BackgroundSync.kt must declare `external fun nativeRunOnce(): Int`"
        );

        // 3) Symbol pin: the mangled JNI name derived from the Kotlin side must exist as
        //    a #[no_mangle] export in the Rust trampoline — a missing or renamed export
        //    surfaces only as an on-device UnsatisfiedLinkError.
        let symbol = format!(
            "Java_{}_{}",
            BACKGROUND_SYNC_JNI_CLASS.replace('/', "_"),
            "nativeRunOnce"
        );
        let rs_lines: Vec<&str> = ANDROID_INIT_RS.lines().collect();
        let mut exported = false;
        for (i, line) in rs_lines.iter().enumerate() {
            if line.contains(&symbol) {
                assert!(
                    i > 0 && rs_lines[i - 1].trim_start().starts_with("#[no_mangle]"),
                    "{symbol} must be a #[no_mangle] export — without the attribute the JVM never binds it"
                );
                exported = true;
            }
        }
        assert!(
            exported,
            "the Rust trampoline must export {symbol} (derived from the Kotlin class + method)"
        );
    }
}
