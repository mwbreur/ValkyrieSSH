# Troubleshooting

## Host connection fails

1. Confirm the hostname, port and username.
2. Test network reachability and SSH service availability outside ValkyrieSSH.
3. Check whether the host requires a VPN, bastion/ProxyJump or a specific identity file.
4. If host-key verification fails, verify the fingerprint out-of-band. A changed key must not be bypassed without confirmation.
5. Use the application's Test connection diagnostics for user-triggered DNS, TCP, SSH handshake, host-key and authentication checks.

## Authentication problems

- Confirm the correct private key is selected and readable.
- If the key is encrypted, enter its passphrase when prompted.
- Confirm the matching public key is present in the server account's `authorized_keys`.
- Check server-side SSH authentication policy and account permissions.
- Keyboard-interactive prompts may require an additional response.

## SFTP and file transfer

Check remote filesystem permissions, available disk space and whether the remote account can traverse parent directories. For recursive sync, inspect the preview before applying; target-only files are not deleted by default and overwrites require explicit confirmation.

## Android background sync

Android may suspend or terminate in-process work. If periodic sync stops after leaving the app, this is a known limitation; use manual preview/push until durable WorkManager scheduling is implemented and device-verified (assessment recorded in issue #169, closed; verification tracked in #182).

## macOS local network permission

If LAN hosts fail with a route/network permission error, check System Settings → Privacy & Security → Local Network and allow ValkyrieSSH. The terminal application running the TUI may need its own permission.

## Synology SSH shell access

Synology DSM may restrict shell access to members of the administrators group and requires SSH service to be enabled. SFTP access may still work for accounts that do not have an interactive shell.

## Linux Wayland

If window decorations or controls behave incorrectly, check the Linux Wayland troubleshooting note: [linux-wayland.md](../../doc/linux-wayland.md). Compare with the current release before applying environment-variable workarounds.

## More help

Check the [main README](../../README.md), [open issues](https://github.com/mwbreur/ValkyrieSSH/issues) and [releases](https://github.com/mwbreur/ValkyrieSSH/releases).
