# SSH Server Interoperability & Algorithm Compatibility Matrix (#368)

This document tracks the exact SSH server profiles, authentication flows, and algorithm negotiations verified by ValkyrieSSH's automated test suite and documented manual release checks. No blanket compatibility claims are made beyond what is listed below.

## 1. Automated CI Interoperability Matrix

Executed on every push/PR in CI across **Ubuntu** and **Windows** (`cargo test -p valkyriessh-core --test ssh_interop_matrix --test algorithms --test login`):

| Profile | Simulated Server Class | KEX / Cipher / MAC | Host Key | Auth Flow | Expected Outcome | Test |
|---|---|---|---|---|---|---|
| Modern OpenSSH | `SSH-2.0-OpenSSH_9.9` | `curve25519-sha256`, `chacha20-poly1305@openssh.com`, `hmac-sha2-256` | `ssh-ed25519` | Password + exec | **PASS** (connects & executes) | `interop_modern_openssh_ed25519_password_and_exec` |
| Enterprise OpenSSH | `SSH-2.0-OpenSSH_8.9` | `curve25519-sha256`, `aes256-gcm@openssh.com`, `hmac-sha2-512` | `rsa-sha2-512` | Ed25519 client identity file + exec | **PASS** (connects & executes) | `interop_enterprise_rsa_sha2_pubkey_auth` |
| Appliance / Dropbear | `SSH-2.0-dropbear_2024.85` | `diffie-hellman-group14-sha256`, `aes256-ctr`, `hmac-sha2-256` | `ssh-ed25519` | Password + exec | **PASS** (connects & executes) | `interop_appliance_dh_group14_aes256_ctr` |
| Disabled legacy KEX (negative) | `SSH-2.0-legacy-appliance` | `diffie-hellman-group1-sha1` only | `ssh-ed25519` | Password | **FAIL CLOSED** (actionable algorithm-mismatch error) | `interop_negative_unsupported_legacy_kex_fails_clearly` |
| Changed host key (negative) | `SSH-2.0-OpenSSH_9.9` (rotated key) | `curve25519-sha256`, `chacha20-poly1305@openssh.com` | `ssh-ed25519` (mismatch) | Password | **FAIL CLOSED** (host-key mismatch refused) | `interop_negative_changed_host_key_is_refused` |

Additional algorithm, keyboard-interactive, jump-host, and SFTP protocol edge cases (permissions, rename, symlink refusal, resume prefix verification, handle-cap recycling) are covered in `tests/algorithms.rs`, `tests/login.rs`, `tests/remote_command.rs`, and `src/ssh/sftp.rs`.

## 2. Manual / External Server Verification Procedure

When qualifying against real external SSH daemons (not run in default PR CI to avoid external network/container flakiness):

1. **OpenSSH current (Linux 9.x)** and **OpenSSH older (Ubuntu 22.04 / 8.9):** test password, Ed25519 key, RSA-SHA2 key, SFTP upload/download/resume, and local/SOCKS5 port forwarding.
2. **Dropbear (Alpine / embedded Linux):** verify `diffie-hellman-group14-sha256` + `aes256-ctr` terminal and SFTP (where `sftp-server` is installed).
3. **Windows OpenSSH Server (`sshd`):** verify terminal PTY sizing, PowerShell/cmd prompt rendering, and SFTP path handling.

## 3. Security Boundaries

- Weak legacy algorithms (`diffie-hellman-group1-sha1`, `ssh-dss`, RC4, CBC-without-EtM) are **not** silently enabled to make a connection succeed.
- Unknown host keys always require explicit user confirmation (`Trust & Save` / `Trust Once`), and changed host keys remain a strict hard failure.
