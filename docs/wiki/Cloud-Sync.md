# Cloud configuration sync

Cloud sync is optional and disabled by default. It supports a local folder backend and WebDAV. Remote WebDAV endpoints require HTTPS.

## What syncs

Depending on the selected categories, sync can include all host records — including entries loaded from `~/.ssh/config`, which arrive on the other machine as ordinary app-managed entries (without passwords), plus selected UI/confirmation preferences and vault reference names. SSH key paths that point into another machine's profile (for example a Windows `C:\Users\...\.ssh\...` path imported on Linux) are rewritten to `~/.ssh/<file>` when they don't resolve locally. Vault secrets, the vault master password, private keys, agent tokens and session data are never synced.

## Encryption and keys

Payloads are encrypted client-side as opaque AES-256-GCM envelopes using the session sync key. The storage provider receives encrypted payloads, not the plaintext host configuration. The sync key is separate from the vault master password and must be the same on each participating device.

The sync key is entered per operation and is not stored by the application. Do not share it through an untrusted channel.

## Push and pull workflow

- **Save this device to cloud** pushes selected data from this device.
- **Preview import from cloud** fetches and previews remote changes before the user confirms applying them.
- Outgoing push preview shows the planned upload. Apply is tied to the preview fingerprint and rejects a changed plan.
- Selective categories are enforced across push, pull, preview and apply.
- Successful pushes can create bounded local encrypted restore generations that can be inspected before an explicit restore.

Cloud sync is a configuration exchange mechanism, not remote execution. It does not connect to hosts or run commands on the user's behalf.

## Android limitation

Manual preview, push and apply are available on Android. Since v2.9.8, periodic pushes are scheduled through WorkManager with a network-connected constraint and Android's 15-minute minimum interval; the worker self-throttles to the configured cadence. The opt-in **Keep the session key** setting allows a headless round while the GUI is closed. This is implemented, but end-to-end physical-device qualification with sync enabled is still outstanding (see [the device qualification matrix](../android-device-qualification.md) and [#341](https://github.com/mwbreur/ValkyrieSSH/issues/341)). Imports are never silently applied: pulls remain preview-and-confirm.

See the [cloud-sync engineering design](../design/cloud-sync.md) for implementation details.
