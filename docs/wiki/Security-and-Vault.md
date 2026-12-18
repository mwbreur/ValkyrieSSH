# Security and credential vault

## Host-key verification

ValkyrieSSH does not silently accept unknown SSH host keys. The first connection pauses and presents the host, key algorithm and SHA-256 fingerprint. Trust & Save persists the key; Trust Once is session-only; Cancel aborts the connection. Changed keys fail closed.

Always verify a fingerprint through a trusted channel. Never accept a changed key solely because the application offers a reconnect.

## Local credential vault

Host passwords are not stored in plaintext in `hosts.toml`. The local credential vault encrypts secrets in an AES-256-GCM blob, using an Argon2id-derived key and a fresh nonce per save. The vault is protected by the user's master password and remains local.

A wrong master password and corrupted ciphertext are intentionally not distinguishable by a plaintext fallback. Keep a safe recovery strategy for credentials; losing the master password can make the encrypted vault unrecoverable.

## What is not synced

Cloud configuration sync does not upload vault secrets, the vault master password, private keys, agent tokens or session data. It can sync vault reference names only. See [Cloud sync](Cloud-Sync.md).

## Android vault status

Do not assume the Android app currently provides fully integrated hardware-backed or biometric vault protection. The core DeviceVaultLayer exists and the in-repo wiring is complete — app-shell JNI initialization runs at startup and the Kotlin bridge propagates the permanent-invalidation exception ([issue #172](https://github.com/mwbreur/ValkyrieSSH/issues/172), closed via #181); physical-device validation remains outstanding (tracked in [issue #182](https://github.com/mwbreur/ValkyrieSSH/issues/182)). The password-based encrypted file vault remains the recovery/source-of-truth path.

## AI troubleshooting assistant

The optional assistant is disabled by default. It only contacts the endpoint configured by the user after an explicit request. It can explain issues and propose allowlisted settings changes for review; it does not independently execute commands, connect to hosts or apply changes without approval. Recognized secrets are redacted before prompt submission, but do not paste credentials or private keys into prompts.

## Operational checklist

- Verify host fingerprints out-of-band.
- Use encrypted private keys and a strong vault master password.
- Keep the application and operating system updated.
- Review production and read-only labels before multi-host actions.
- Treat remote AI endpoints as external services; use a trusted endpoint and avoid sharing sensitive operational details.
- Keep backups of irreplaceable credentials and signing material in a secure offline location.
