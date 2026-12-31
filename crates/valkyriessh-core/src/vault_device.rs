//! OS-backed device protection layer over the password vault — issue #172.
//!
//! [`crate::config::vault::FileVault`] (Argon2id + AES-256-GCM, master password)
//! remains the source of truth and the recovery/export path. This module adds an
//! ADDITIONAL OS-backed protection layer on top of it, composed from the
//! platform-neutral [`crate::secrets::SecretStore`] trait:
//!
//! - On Android the app shell injects an [`crate::secrets::android::AndroidKeystoreStore`]
//!   handle (JVM + application Context captured once at startup, per
//!   `docs/design/mobile-companion.md` §3.1). The layer enrols a random 32-byte
//!   **device key** inside the hardware-backed Keystore container and can then wrap /
//!   unwrap the vault's derived master-key material with it — device-bound key
//!   material that never leaves the secure store in plaintext.
//! - On every other platform (and on Android without an injected handle) the seam
//!   [`select_device_layer`] returns `None`: the layer is INACTIVE and FileVault
//!   behaves byte-identically to before this wiring. Nothing silently weakens the
//!   master-password protection; the password vault stays the recovery path.
//!
//! ## Recovery policy (no silent resets, no data loss)
//!
//! - [`SecretStoreError::failure`] classifies KeyPermanentlyInvalidatedException-class
//!   failures into [`crate::secrets::SecretStoreFailure::KeystoreInvalidated`]; every
//!   layer operation that hits one surfaces the typed [`VaultDeviceError::KeystoreInvalidated`]
//!   instead of treating it as "absent" or resetting anything automatically.
//! - `enroll()` refuses to replace an existing device key ([`VaultDeviceError::AlreadyEnrolled`]);
//!   replacing invalidated material is a DELIBERATE, caller-driven action via
//!   [`DeviceVaultLayer::recover_after_invalidation`]. Vault secrets themselves are never
//!   touched by this layer — worst case the convenience of device-bound unlocking is
//!   lost, and the master password still recovers everything.
//!
//! ## Known gap until device proof (issue #172 acceptance step)
//!
//! The repo's Kotlin bridge now propagates KeyPermanentlyInvalidatedException through
//! the flag handshake (#172a): each op raises a @Volatile flag and rethrows, and the
//! Rust backend reads the flag back to raise this typed error. What remains unproven is
//! runtime behaviour against a PHYSICAL-device Keystore — including this surfacing —
//! which is the open acceptance step of issue #172 (device smoke test on the sideloaded
//! APK).

use std::sync::Arc;

use crate::config::vault::{random_bytes, ring_aead_key, ring_nonce, KEY_LEN, NONCE_LEN};
use crate::secrets::{SecretStore, SecretStoreError, SecretStoreFailure};

/// Name under which the device-bound key material lives in the [`SecretStore`].
/// A NAME only — never secret material (contract 2 of `secrets`).
pub const DEVICE_KEY_NAME: &str = "valkyruessh/device-vault-key";

/// Blob magic for a wrapped vault key: "VSKW" (device wrap, format version 1).
const WRAP_MAGIC: [u8; 4] = *b"VSKW";
/// Minimum wrapped blob: magic ‖ nonce ‖ at least the GCM tag.
const MIN_WRAP_LEN: usize = WRAP_MAGIC.len() + NONCE_LEN + 16;

/// Everything that can go wrong in the device layer. Errors carry descriptions
/// only — never key material (secrets contract point 3).
#[derive(Debug, thiserror::Error)]
pub enum VaultDeviceError {
    /// The Keystore key was permanently invalidated (KeyPermanentlyInvalidatedException
    /// class). Recovery is EXPLICIT re-enrolment via
    /// [`DeviceVaultLayer::recover_after_invalidation`]; nothing resets or deletes
    /// automatically, and no vault data is lost — the master password still unlocks.
    #[error(
        "device keystore key was permanently invalidated — explicit re-enrolment required; no automatic reset was performed"
    )]
    KeystoreInvalidated,

    /// Generic backend failure of the underlying [`SecretStore`].
    #[error("device secret store failure: {0}")]
    Backend(SecretStoreError),

    /// A device key is already enrolled. Re-enrolment must be explicit; a silent
    /// replace would orphan previously wrapped material.
    #[error(
        "a device key is already enrolled — re-enrolment must be explicit (see recover_after_invalidation)"
    )]
    AlreadyEnrolled,

    /// The layer has no device key yet (not enrolled on this device).
    #[error("device vault layer is not enrolled yet")]
    NotEnrolled,

    /// Stored device key material is malformed (wrong length) — e.g. something other
    /// than the 32 bytes this layer enrols was written under [`DEVICE_KEY_NAME`].
    #[error("stored device key material is malformed (wrong length)")]
    DeviceKeyMalformed,

    /// The wrapped-vault-key blob is structurally broken (bad magic/length).
    #[error("wrapped vault key blob is structurally broken")]
    CorruptedWrap,

    /// The wrapped blob cannot be opened with the enrolled device key — wrong key or
    /// tampering, indistinguishable by design (same discipline as the vault blob).
    #[error(
        "wrapped vault key cannot be opened with the enrolled device key (wrong key or tampering)"
    )]
    WrapUnlockFailed,
}

/// Map a backend error onto the typed recovery signal: invalidation-class failures
/// become [`VaultDeviceError::KeystoreInvalidated`], everything else stays a backend
/// error. Never collapses an error to "absent".
fn classify(err: SecretStoreError) -> VaultDeviceError {
    if err.failure() == SecretStoreFailure::KeystoreInvalidated {
        VaultDeviceError::KeystoreInvalidated
    } else {
        VaultDeviceError::Backend(err)
    }
}

/// The device protection layer: composes an OS-backed [`SecretStore`] with the
/// vault's master-key material (issue #172). FileVault itself is untouched — this
/// wraps the derived key material OUTSIDE the vault blob, and only when a store is
/// actually supplied.
pub struct DeviceVaultLayer {
    store: Arc<dyn SecretStore>,
}

impl DeviceVaultLayer {
    /// Build a layer over an already-selected store. On Android the app shell must
    /// pass an [`crate::secrets::android::AndroidKeystoreStore`] handle; passing a
    /// non-hardware-backed store here would be a caller mistake this seam cannot
    /// detect (hence [`select_device_layer`] exists as the production entry point).
    pub fn new(store: Arc<dyn SecretStore>) -> Self {
        Self { store }
    }

    /// Whether device key material is enrolled. A store failure surfaces typed —
    /// never as `false`/"absent" for an invalidation-class error.
    pub fn is_enrolled(&self) -> Result<bool, VaultDeviceError> {
        Ok(self.load_device_key()?.is_some())
    }

    /// Enrol fresh device-bound key material (32 random bytes) in the store.
    /// Refuses when a key already exists ([`VaultDeviceError::AlreadyEnrolled`]) so
    /// existing wrapped material is never silently orphaned; a load failure (e.g.
    /// invalidation) propagates typed instead of triggering a silent re-enrol.
    pub fn enroll(&self) -> Result<(), VaultDeviceError> {
        if self.load_device_key()?.is_some() {
            return Err(VaultDeviceError::AlreadyEnrolled);
        }
        let key = random_bytes::<KEY_LEN>();
        self.store
            .store_secret(DEVICE_KEY_NAME, &key)
            .map_err(classify)?;
        Ok(())
    }

    /// EXPLICIT recovery after [`VaultDeviceError::KeystoreInvalidated`]: drop the
    /// stale device material and enrol fresh. Caller-driven only — this is the one
    /// sanctioned replace path, and it touches keystore-held convenience material,
    /// never vault secrets (the master password remains the recovery route).
    pub fn recover_after_invalidation(&self) -> Result<(), VaultDeviceError> {
        self.store
            .delete_secret(DEVICE_KEY_NAME)
            .map_err(classify)?;
        self.enroll()
    }

    /// Seal `vault_key` (typically the vault's derived master-key material) with the
    /// enrolled device key: fresh AES-GCM nonce per call, blob = magic ‖ nonce ‖ ct‖tag.
    pub fn wrap_vault_key(&self, vault_key: &[u8; KEY_LEN]) -> Result<Vec<u8>, VaultDeviceError> {
        let device_key = self.device_key_material()?;
        let aead = ring_aead_key(&device_key).map_err(|_| VaultDeviceError::CorruptedWrap)?;
        let nonce_bytes = random_bytes::<NONCE_LEN>();
        let nonce = ring_nonce(&nonce_bytes).map_err(|_| VaultDeviceError::CorruptedWrap)?;

        let mut buf = vault_key.to_vec(); // plaintext, encrypted in place…
        aead.seal_in_place_append_tag(nonce, ring::aead::Aad::empty(), &mut buf)
            .map_err(|_| VaultDeviceError::CorruptedWrap)?;
        // …the GCM tag was appended to `buf` (ct ‖ tag).

        let mut out = Vec::with_capacity(MIN_WRAP_LEN);
        out.extend_from_slice(&WRAP_MAGIC);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&buf);
        Ok(out)
    }

    /// Open a wrapped blob with the enrolled device key. Wrong key or tampering is
    /// indistinguishable ([`VaultDeviceError::WrapUnlockFailed`]); a structurally
    /// broken blob is [`VaultDeviceError::CorruptedWrap`]; invalidation surfaces typed.
    pub fn unwrap_vault_key(&self, blob: &[u8]) -> Result<[u8; KEY_LEN], VaultDeviceError> {
        if blob.len() < MIN_WRAP_LEN || !blob.starts_with(&WRAP_MAGIC) {
            return Err(VaultDeviceError::CorruptedWrap);
        }
        let device_key = self.device_key_material()?;
        let aead = ring_aead_key(&device_key).map_err(|_| VaultDeviceError::CorruptedWrap)?;

        let nonce_bytes = &blob[WRAP_MAGIC.len()..WRAP_MAGIC.len() + NONCE_LEN];
        let nonce = ring_nonce(nonce_bytes).map_err(|_| VaultDeviceError::CorruptedWrap)?;

        let mut buf = blob[WRAP_MAGIC.len() + NONCE_LEN..].to_vec();
        // `open_in_place` hands back the plaintext slice (the Vec itself keeps its
        // length); same discipline as the vault blob's `open_blob`.
        let plaintext = aead
            .open_in_place(nonce, ring::aead::Aad::empty(), &mut buf)
            .map_err(|_| VaultDeviceError::WrapUnlockFailed)?;
        if plaintext.len() != KEY_LEN {
            return Err(VaultDeviceError::WrapUnlockFailed);
        }
        let mut key = [0u8; KEY_LEN];
        key.copy_from_slice(plaintext);
        Ok(key)
    }

    /// Load the raw device material, classifying backend failures. `Ok(None)` means
    /// genuinely absent; an empty value is NOT absent (it fails as malformed later).
    fn load_device_key(&self) -> Result<Option<Vec<u8>>, VaultDeviceError> {
        self.store.load_secret(DEVICE_KEY_NAME).map_err(classify)
    }

    /// The enrolled device key in usable form. Never exposed as raw bytes to callers:
    /// only wrap/unwrap consume it, so key material never crosses this module's API.
    fn device_key_material(&self) -> Result<[u8; KEY_LEN], VaultDeviceError> {
        match self.load_device_key()? {
            None => Err(VaultDeviceError::NotEnrolled),
            Some(bytes) if bytes.len() == KEY_LEN => {
                let mut key = [0u8; KEY_LEN];
                key.copy_from_slice(&bytes);
                Ok(key)
            }
            Some(_) => Err(VaultDeviceError::DeviceKeyMalformed),
        }
    }
}

/// Production seam (issue #172): platform-neutral selection of the secret store that
/// backs the device layer. Returns `Some(layer)` ONLY when an OS-backed keystore
/// handle was injected (Android app shell, per `docs/design/mobile-companion.md`
/// §3.1); otherwise `None` — desktop and Android-without-handle keep FileVault's
/// exact pre-#172 behaviour (the layer is inactive, never a plaintext fallback).
pub fn select_device_layer(
    keystore_handle: Option<Arc<dyn SecretStore>>,
) -> Option<DeviceVaultLayer> {
    match keystore_handle {
        #[cfg(target_os = "android")]
        Some(handle) => Some(DeviceVaultLayer::new(handle)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::vault::{derive_key, FileVault};
    // The vault's own store trait supplies FileVault::store/lookup in tests.
    use crate::config::vault::SecretStore as _;
    use crate::secrets::InMemorySecretStore;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// Mock backend that can be flipped into a permanently-invalidated state, the
    /// way a real Keystore behaves after e.g. biometric re-enrolment. Stores still
    /// work through the in-memory double; only `load_secret` surfaces the failure —
    /// exactly what a classified backend would report to Rust.
    #[derive(Default)]
    struct InvalidationStore {
        inner: InMemorySecretStore,
        invalidated: AtomicBool,
        loads: AtomicUsize,
    }

    impl SecretStore for InvalidationStore {
        fn store_secret(&self, name: &str, secret: &[u8]) -> Result<(), SecretStoreError> {
            self.inner.store_secret(name, secret)
        }
        fn load_secret(&self, name: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
            self.loads.fetch_add(1, Ordering::SeqCst);
            if self.invalidated.load(Ordering::SeqCst) {
                return Err(SecretStoreError(
                    "android.security.keystore.KeyPermanentlyInvalidatedException: \
                     key permanently invalidated after credential re-enrolment"
                        .to_string(),
                ));
            }
            self.inner.load_secret(name)
        }
        fn delete_secret(&self, name: &str) -> Result<(), SecretStoreError> {
            self.inner.delete_secret(name)
        }
    }

    fn layer_over(store: InMemorySecretStore) -> DeviceVaultLayer {
        DeviceVaultLayer::new(Arc::new(store))
    }

    #[test]
    fn enroll_wrap_unwrap_roundtrip() {
        let layer = layer_over(InMemorySecretStore::new());
        assert!(!layer.is_enrolled().expect("enrolled check"));

        layer.enroll().expect("enrol");
        assert!(layer.is_enrolled().expect("enrolled check"));

        let vault_key = random_bytes::<KEY_LEN>();
        let blob = layer.wrap_vault_key(&vault_key).expect("wrap");
        assert!(blob.starts_with(&WRAP_MAGIC));
        // The wrapped blob must not contain the key material in any 32-byte window.
        assert!(!blob.windows(KEY_LEN).any(|w| w == vault_key));

        // Round trip, and stable across repeated opens (fresh nonce per wrap only).
        assert_eq!(layer.unwrap_vault_key(&blob).expect("unwrap"), vault_key);
        assert_eq!(
            layer.unwrap_vault_key(&blob).expect("unwrap again"),
            vault_key
        );
    }

    #[test]
    fn second_enrolment_is_refused_and_existing_material_stays_usable() {
        let layer = layer_over(InMemorySecretStore::new());
        layer.enroll().expect("first enrol");
        let key1 = random_bytes::<KEY_LEN>();
        let blob = layer.wrap_vault_key(&key1).expect("wrap with first key");

        // A second enrol must refuse rather than silently replace the device key.
        assert!(matches!(
            layer.enroll(),
            Err(VaultDeviceError::AlreadyEnrolled)
        ));
        // …and the original key still opens what it wrapped.
        assert_eq!(layer.unwrap_vault_key(&blob).expect("unwrap"), key1);
    }

    #[test]
    fn absent_vs_empty_device_key_are_distinct() {
        // Genuinely absent: not enrolled, operations refuse with NotEnrolled.
        let layer = layer_over(InMemorySecretStore::new());
        assert!(!layer.is_enrolled().expect("enrolled check"));
        assert!(matches!(
            layer.wrap_vault_key(&random_bytes::<KEY_LEN>()),
            Err(VaultDeviceError::NotEnrolled)
        ));

        // Present-but-empty is NOT absent: it enrols as "existing" and fails as
        // malformed material — the distinction the store contract guarantees.
        let store = InMemorySecretStore::new();
        store
            .store_secret(DEVICE_KEY_NAME, b"")
            .expect("plant empty key");
        let layer = DeviceVaultLayer::new(Arc::new(store));
        assert!(layer.is_enrolled().expect("enrolled check"));
        assert!(matches!(
            layer.enroll(),
            Err(VaultDeviceError::AlreadyEnrolled)
        ));
        assert!(matches!(
            layer.wrap_vault_key(&random_bytes::<KEY_LEN>()),
            Err(VaultDeviceError::DeviceKeyMalformed)
        ));
    }

    #[test]
    fn invalidation_surfaces_as_typed_recovery_signal_not_silent_reset() {
        let store = Arc::new(InvalidationStore::default());
        let dyn_store: Arc<dyn SecretStore> = store.clone(); // unsizing coercion
        let layer = DeviceVaultLayer::new(dyn_store);

        // Enrol first so the invalidation happens over existing material.
        layer.enroll().expect("enrol");
        let key = random_bytes::<KEY_LEN>();
        let blob = layer.wrap_vault_key(&key).expect("wrap");

        store.invalidated.store(true, Ordering::SeqCst);

        // Every read path surfaces the typed signal; nothing resets or deletes.
        assert!(matches!(
            layer.is_enrolled(),
            Err(VaultDeviceError::KeystoreInvalidated)
        ));
        assert!(matches!(
            layer.enroll(),
            Err(VaultDeviceError::KeystoreInvalidated)
        ));
        assert!(matches!(
            layer.unwrap_vault_key(&blob),
            Err(VaultDeviceError::KeystoreInvalidated)
        ));

        // The typed error text carries a description only — no key material.
        let err = layer.is_enrolled().expect_err("invalidated");
        let text = format!("{err}");
        assert!(text.contains("invalidated"));
        // Contract 3: the error must not carry secret material — neither raw nor
        // hex-formatted device key bytes may appear in its text.
        let key_hex: String = key[..8].iter().map(|b| format!("{b:02x}")).collect();
        assert!(!text.contains(&key_hex));
        assert!(!format!("{err:?}").contains(&key_hex));

        // Explicit recovery is the ONLY sanctioned replace path: once the backend
        // no longer reports invalidation, it re-enrols fresh material. Vault data
        // was never touched — the master password path is unaffected either way.
        store.invalidated.store(false, Ordering::SeqCst);
        layer
            .recover_after_invalidation()
            .expect("explicit recovery");
        assert!(layer.is_enrolled().expect("enrolled after recovery"));
        // The pre-invalidation wrap is now orphaned (different device key) — it must
        // NOT open, and that failure is opaque rather than a data-loss path.
        assert!(matches!(
            layer.unwrap_vault_key(&blob),
            Err(VaultDeviceError::WrapUnlockFailed) | Err(VaultDeviceError::CorruptedWrap)
        ));
    }

    #[test]
    fn wrong_device_key_and_tampering_are_opaque_failures() {
        let store = Arc::new(InMemorySecretStore::new());
        let dyn_store: Arc<dyn SecretStore> = store.clone(); // unsizing coercion
        let layer = DeviceVaultLayer::new(dyn_store);
        layer.enroll().expect("enrol");
        let blob = layer
            .wrap_vault_key(&random_bytes::<KEY_LEN>())
            .expect("wrap");

        // Rotate the device key underneath the layer: the old wrap must fail opaquely.
        (*store)
            .store_secret(DEVICE_KEY_NAME, &random_bytes::<KEY_LEN>())
            .expect("rotate device key");
        assert!(matches!(
            layer.unwrap_vault_key(&blob),
            Err(VaultDeviceError::WrapUnlockFailed)
        ));

        // Structural damage fails as corruption, not as a wrong-key signal.
        let mut broken = blob.clone();
        let last = broken.len() - 1;
        broken[last] ^= 0x01;
        assert!(matches!(
            layer.unwrap_vault_key(&broken),
            Err(VaultDeviceError::WrapUnlockFailed) | Err(VaultDeviceError::CorruptedWrap)
        ));
        assert!(matches!(
            layer.unwrap_vault_key(b"not a wrap blob"),
            Err(VaultDeviceError::CorruptedWrap)
        ));
    }

    #[test]
    fn device_layer_never_writes_plaintext_to_disk() {
        // A real FileVault on disk, plus the device layer over an in-memory store:
        // neither the master password nor the derived key may appear anywhere on
        // disk or inside wrapped blobs — the storage path writes nothing plaintext.
        let dir = std::env::temp_dir().join(format!(
            "vsk172-device-layer-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let vault_path = dir.join("vault.bin");
        let master = "correct-horse-battery-staple-#172";

        let mut vault = FileVault::load(&vault_path).expect("fresh vault loads");
        vault.initialize(master).expect("initialize");
        vault
            .store("host.example", "s3cr3t-host-secret")
            .expect("store secret");
        let on_disk_before = std::fs::read(&vault_path).expect("read vault blob");

        // Derive the master key exactly as the vault does, to prove it never lands
        // on disk or in wrapped material.
        let salt = &on_disk_before[4..4 + crate::config::vault::SALT_LEN];
        let derived = derive_key(master, salt).expect("derive");

        let layer = layer_over(InMemorySecretStore::new());
        layer.enroll().expect("enrol device key");
        let wrapped = layer.wrap_vault_key(&derived).expect("wrap derived key");

        // Disk: unchanged by the layer, and free of master password / derived key.
        let on_disk_after = std::fs::read(&vault_path).expect("reread vault blob");
        assert_eq!(on_disk_before, on_disk_after);
        assert!(!on_disk_after
            .windows(master.len())
            .any(|w| w == master.as_bytes()));
        assert!(!on_disk_after
            .windows(KEY_LEN)
            .any(|w| w == derived.as_slice()));

        // Wrapped material: no plaintext master password or derived key inside.
        assert!(!wrapped
            .windows(master.len())
            .any(|w| w == master.as_bytes()));
        assert!(!wrapped.windows(KEY_LEN).any(|w| w == derived.as_slice()));

        // FileVault behaviour is untouched by the layer (recovery path intact).
        let mut reopened = FileVault::load(&vault_path).expect("reload");
        reopened.unlock(master).expect("master still unlocks");
        assert_eq!(
            reopened.lookup("host.example").expect("lookup"),
            Some("s3cr3t-host-secret".to_string())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn select_device_layer_is_inactive_without_an_injected_handle() {
        // Desktop / no-handle: the seam reports inactive — FileVault behaviour is
        // byte-identical to before #172 because nothing consumes a layer here.
        assert!(select_device_layer(None).is_none());
    }

    static COUNTER: AtomicUsize = AtomicUsize::new(0);
}
