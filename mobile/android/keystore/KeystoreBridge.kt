// ValkyrieSSH mobile companion — issue #142 (REFERENCE implementation), hardened per #172.
//
// JNI helper for the Rust `secrets::android::AndroidKeystoreStore` backend in
// crates/valkyriessh-core/src/secrets.rs. Secret material is stored ONLY inside
// an AndroidX EncryptedSharedPreferences container sealed by a hardware-backed
// Keystore MasterKey (AES-256-GCM). Nothing here writes plaintext keys or sync
// secrets to app preferences files, plain files, or logs — that invariant is
// enforced by the Keystore itself: the prefs file on disk is ciphertext whose
// decryption key never leaves the Android Keystore hardware/TEE.
//
// STATUS (JNI boundary hardening): this file COMPILES as part of the build — CI
// installs it into the Tauri android scaffold source set (gen/android, plus the
// security-crypto dependency) and Gradle compiles it during `tauri android build`.
// The host-side tests in crates/valkyriessh-core/src/secrets.rs pin every @JvmStatic
// signature to the Rust JNI constants AND pin the invalidation-propagation contract
// below. Runtime proof on a physical device remains an open acceptance step (device
// smoke test against the sideloaded APK) — not demonstrable from the repo alone.
//
// Integration notes:
//   - Gradle dependency: `implementation("androidx.security:security-crypto:1.1.0")`
//     (injected into the generated build by .github/workflows/android.yml).
//   - The Rust side looks up class `dev/valkyruessh/mobile/KeystoreBridge` and
//     calls the @JvmStatic methods below; keep names/signatures in sync with
//     KEYSTORE_BRIDGE_CLASS / SIG_* constants in secrets.rs.
//   - Startup injection (§3.1, docs/design/mobile-companion.md): MainActivity.onCreate
//     calls [nativeInit]; a Rust trampoline (crates/valkyriessh-gui/src/android_init.rs)
//     captures JavaVM + application Context once at startup and production code builds
//     the store via valkyriessh_core::secrets::android::from_captured(). Do NOT rely on
//     ndk_context — it panics on current tao builds.

package dev.valkyruessh.mobile

import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.util.Base64
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey
import java.util.HashMap

/**
 * Minimal JNI bridge: store / load / delete named secrets in
 * EncryptedSharedPreferences, sealed by a hardware-backed MasterKey.
 *
 * Optional user-auth gate: set [BIOMETRIC_GATE_ENABLED] to true to require
 * user authentication (30 s validity window) before the key can be used.
 * Default false keeps v0/v1 flows unblocked;
 * tighten when the app handles production-grade credentials (phase 5 scope
 * decision).
 *
 * Invalidation propagation (#172a): every op resets [lastInvalidated] at entry and
 * RETHROWS KeyPermanentlyInvalidatedException — never collapses it to `null`/`false`,
 * which would erase the typed recovery signal. jni-0.21 has no API that can extract a
 * pending Java throwable, so the Rust backend clears the pending exception (JNI spec
 * ch. 2) and reads [wasLastOperationInvalidated] to classify permanently-invalidated
 * keys into SecretStoreFailure::KeystoreInvalidated.
 */
object KeystoreBridge {

    // JNI boot-time guard — same rationale as BackgroundSync: headless process
    // starts (boot-received work, background threads) never pass through the
    // Activity that makes Tauri load libvalkyriessh_gui.so. Idempotent per
    // classloader (no-op when Tauri already loaded it); loud on failure — do NOT
    // wrap in runCatching (#251 forbids silent failures).
    init {
        System.loadLibrary("valkyriessh_gui")
    }

    private const val PREFS_FILE = "valkyruessh_secrets"
    private const val BIOMETRIC_GATE_ENABLED = false

    /** Set when an op hit a permanently-invalidated keystore key; read back via JNI (#172a). */
    @Volatile
    private var lastInvalidated = false

    // Prefs instances keyed by application context; EncryptedSharedPreferences
    // creation is not free (keystore key generation), so cache per app.
    private val prefsCache = HashMap<Context, SharedPreferences>()
    private val lock = Any()

    // ------------------------------------------------------------------
    // Startup injection (§3.1) — android.yml wires this into the scaffold's
    // MainActivity.onCreate; the Rust side captures VM + Context once here.
    // ------------------------------------------------------------------

    /** Captures JavaVM + application Context on the Rust side, exactly once at startup. */
    @JvmStatic
    external fun nativeInit(context: Context): Unit

    // ------------------------------------------------------------------
    // Invalidation flag channel (#172a) — jni-0.21 cannot return the pending
    // throwable to Rust, so classification travels through this flag instead.
    // ------------------------------------------------------------------

    /** Whether the most recent op hit a KeyPermanentlyInvalidatedException. */
    @JvmStatic
    fun wasLastOperationInvalidated(): Boolean = lastInvalidated

    /** Store [secret] under [name]; returns true on success. Never logs the value. */
    @JvmStatic
    fun storeSecret(context: Context, name: String, secret: ByteArray): Boolean {
        lastInvalidated = false
        return try {
            // EncryptedSharedPreferences stores strings only; the secret rides as
            // base64 INSIDE the encrypted container — plaintext never touches disk.
            prefs(context)
                .edit()
                .putString(name, Base64.encodeToString(secret, Base64.NO_WRAP))
                .commit()
        } catch (e: KeyPermanentlyInvalidatedException) {
            // Permanent key invalidation must reach the typed recovery path (#172a):
            // flag it and rethrow so Rust can classify instead of seeing a silent `false`.
            lastInvalidated = true
            throw e
        } catch (e: Exception) {
            false // backend failure only — never propagate secret material
        }
    }

    /** Load the secret stored under [name]; null when absent. */
    @JvmStatic
    fun loadSecret(context: Context, name: String): ByteArray? {
        lastInvalidated = false
        return try {
            // Absent -> null; a stored empty secret round-trips to an empty array,
            // keeping the absent-vs-empty distinction the Rust backend relies on.
            // (API 37 dropped the one-arg getString; the two-arg form with a null
            // default behaves identically and compiles against current stubs.)
            prefs(context).getString(name, null)?.let { Base64.decode(it, Base64.NO_WRAP) }
        } catch (e: KeyPermanentlyInvalidatedException) {
            // Keystore key was invalidated (e.g. biometric re-enrolment once the
            // user-auth gate is on). Returning null here would masquerade as "absent"
            // and erase the recovery signal (#172a): flag + rethrow instead, so Rust
            // classifies it as KeystoreInvalidated and demands explicit re-enrolment.
            lastInvalidated = true
            throw e
        } catch (e: Exception) {
            null
        }
    }

    /** Delete the secret stored under [name]; idempotent for an absent name. */
    @JvmStatic
    fun deleteSecret(context: Context, name: String): Boolean {
        lastInvalidated = false
        return try {
            prefs(context).edit().remove(name).commit()
        } catch (e: KeyPermanentlyInvalidatedException) {
            // Same propagation contract as store/load (#172a) — no silent `false`.
            lastInvalidated = true
            throw e
        } catch (e: Exception) {
            false
        }
    }

    // EncryptedSharedPreferences.create() hands back the SharedPreferences
    // interface — that is what this cache stores and what callers see.
    private fun prefs(context: Context): SharedPreferences = synchronized(lock) {
        prefsCache.getOrPut(context.applicationContext) {
            val masterKeyBuilder = MasterKey.Builder(context.applicationContext)
                .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            if (BIOMETRIC_GATE_ENABLED) {
                // setUserAuthenticationParameters' auth-type constants are not in the
                // SDK stubs; security-crypto's public equivalent requires user auth
                // with a 30 s validity window (re-auth beyond that).
                masterKeyBuilder.setUserAuthenticationRequired(true, 30)
            }
            EncryptedSharedPreferences.create(
                context.applicationContext,
                PREFS_FILE,
                masterKeyBuilder.build(),
                EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
                EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
            )
        }
    }
}