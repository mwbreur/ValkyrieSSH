<div align="center">

<img src="assets/valkyriessh-banner.jpg" alt="ValkyrieSSH" width="860">

# ⚔️ ValkyrieSSH

### Every server you manage, in one window. Dashboard, terminal, SFTP, snippets.

> **ValkyrieSSH** is a free, open-source (Apache-2.0) SSH client and server manager for Windows, Linux, macOS and Android — a native Rust + Tauri desktop app plus a terminal (TUI) version, with no account and no telemetry.
>
> Add a server once and it becomes a live dashboard card (CPU, RAM, disk, NVIDIA GPU/VRAM, Docker/Podman, systemd). One click opens a split-pane terminal or a two-panel SFTP browser; snippets, port forwarding, an encrypted credential vault and production safeguards are built in. Optional end-to-end encrypted config sync (local folder, WebDAV or Valkyrie Cloud) and an opt-in, approval-gated AI troubleshooting assistant are there if you want them — everything else works fully offline.

<img src="assets/valkyriessh-gui-preview.jpg" alt="ValkyrieSSH Desktop Dashboard" width="900">

[![Downloads](https://img.shields.io/github/downloads/mwbreur/ValkyrieSSH/total?label=total%20installs&color=2ea44f)](https://github.com/mwbreur/ValkyrieSSH/releases)
[![Latest release](https://img.shields.io/github/v/release/mwbreur/ValkyrieSSH?label=latest)](https://github.com/mwbreur/ValkyrieSSH/releases/latest)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Build](https://img.shields.io/github/actions/workflow/status/mwbreur/ValkyrieSSH/release.yml)](https://github.com/mwbreur/ValkyrieSSH/actions)

**[Install](#install)** •
**[Features](#what-it-does)** •
**[Security](#security)** •
**[SSH keys](#ssh-key-setup)** •
**[Comparison](#comparison)** •
**[TUI version](#the-tui-version)** •
**[Documentation](docs/README.md)** •
**[User wiki](docs/wiki/Home.md)** •
**[Enterprise roadmap](docs/wiki/Enterprise-Roadmap.md)**

</div>

---

## Install

One command on macOS and Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/mwbreur/ValkyrieSSH/main/install.sh | sh
```

The script detects your OS and architecture and installs the latest desktop build — into `/Applications` on macOS, your app menu on Linux. Want the terminal app instead, or both? `curl … | sh -s -- --tui` (or `--both`). Prefer clicking? Grab the file for your platform from [**Releases**](https://github.com/mwbreur/ValkyrieSSH/releases/latest). Android users should see the [Android guide](docs/wiki/Android.md) before sideloading.

**macOS signing note:** Current DMGs are ad-hoc signed and are not notarized with Apple. Gatekeeper may warn or block the first launch. Only proceed with the official release after verifying its published checksum; if macOS blocks it, use the system's **Open Anyway** flow under **System Settings → Privacy & Security**.

| Platform | File |
|----------|------|
| macOS Apple Silicon | `ValkyrieSSH-aarch64-apple-darwin.dmg` |
| macOS Intel | `ValkyrieSSH-x86_64-apple-darwin.dmg` |
| Linux x86_64 | `ValkyrieSSH-x86_64.AppImage` / `.deb` / `.rpm` |
| Windows x86_64 | `ValkyrieSSH-x86_64-setup.exe` |
| Android arm64-v8a | `Valkyriessh.<version>.apk` (V2-signed experimental sideload build, Android 17+ Local Network prompt included) |

No account, no login screen, no telemetry. The one network call the app makes on its own is an update check against GitHub Releases on startup (it sends no usage data; turn it off under **Settings → Updates** or with `check_on_startup = false` in the `[update]` config section). The app opens with an empty dashboard and automatically reads your existing `~/.ssh/config` on macOS/Linux and `%USERPROFILE%\\.ssh\\config` on Windows — hosts behind a bastion (`ProxyJump`) and `LocalForward` / `DynamicForward` tunnels included.

### First launch

1. **Open the app.** Hosts from your existing SSH config appear on the dashboard automatically; nothing in that file is ever written back.
2. **No SSH config yet?** Use **Add Host** on the dashboard (hostname/IP, port, username, key or vault-stored password), or press `a` in the TUI.
3. **Connect.** On first contact with a host you are shown its SSH host-key fingerprint — compare it with a trusted source, then choose **Trust & Save**, **Trust Once**, or **Cancel**. A changed host key is always a hard failure.

Step-by-step version: [Getting started](docs/wiki/Getting-Started.md).

### Verify your download

Every release publishes SHA-256 checksums, a CycloneDX SBOM and GitHub build-provenance attestations — see [Release SBOMs & verifiable build provenance](docs/supply-chain.md) for the exact commands. In short:

- **Linux / Windows:** download `SHA256SUMS` from the same release and check your file against it (`sha256sum -c SHA256SUMS --ignore-missing` on Linux; `Get-FileHash .\ValkyrieSSH-x86_64-setup.exe -Algorithm SHA256` in PowerShell on Windows).
- **macOS:** the DMGs are covered by the separate `SHA256SUMS-macos` manifest; the install script verifies it for you and refuses to install an unverified download.
- **Provenance (optional):** `gh attestation verify <file> --repo mwbreur/ValkyrieSSH` proves the file was built by this repo's release workflow from the tagged commit.

**Windows SmartScreen note:** the Windows installer is not Authenticode code-signed — paid signing certificates and store fees are outside this free project's zero budget (donations via the Support section below may change that one day; free signing routes are tracked in issue #403), so SmartScreen may show "Windows protected your PC" on first run. That warning alone does not mean the file is malicious — but only continue (**More info → Run anyway**) if you downloaded it from the official [Releases](https://github.com/mwbreur/ValkyrieSSH/releases/latest) page *and* its SHA-256 matches `SHA256SUMS`. If either check fails, delete the file and re-download.

**Android note:** the APK is an experimental, V2-signed sideload build (not a Play Store release), so Android will ask you to allow installs from your browser/file manager. Read the [Android guide](docs/wiki/Android.md) first, including the current physical-device qualification limits.

### Package managers

- **Windows (winget):** `winget install mwbreur.ValkyrieSSH` (updates via `winget upgrade`). The package was accepted into [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs/pull/507304) at v2.9.10; the in-repo source manifest `packaging/winget/mwbreur.ValkyrieSSH.yaml` is already refreshed for v2.9.12 (see `packaging/winget/README.md` for the per-release refresh + submission steps), so winget offers 2.9.10 until that version-folder PR merges upstream. New releases reach winget after a version-folder PR merges upstream and propagates, so winget can briefly lag the latest GitHub Release.
- **Fedora (RPM / COPR scaffold, #65):** No public COPR repository is published yet — install the prebuilt `ValkyrieSSH-x86_64.rpm` directly from [Releases](https://github.com/mwbreur/ValkyrieSSH/releases/latest). A COPR-ready source spec (`packaging/fedora/valkyriessh.spec`) and setup instructions (`packaging/fedora/README.md`) are included for maintainers who want to host a COPR build.
- **Nix (#65):** `packaging/flake.nix` packages the Tauri GUI hermetically (the root `flake.nix` covers the TUI): `nix build github:mwbreur/ValkyrieSSH/packaging`.

### Updating
- **Desktop GUI (signed in-app update):** Open **Settings → Check for updates** (or click **Install & restart** on the update banner when it appears). ValkyrieSSH downloads the signed release bundle (`latest.json` + Ed25519 `.sig`), verifies its cryptographic signature against the embedded public key, enforces strict monotonic upgrades (no downgrades), and restarts into the new version. You can also click **Release page** to download and verify the installer manually from [Releases](https://github.com/mwbreur/ValkyrieSSH/releases/latest) — your hosts, settings, thresholds, and saved tabs are preserved.
- **macOS / Linux script:** Re-run `curl -fsSL https://raw.githubusercontent.com/mwbreur/ValkyrieSSH/main/install.sh | sh` (add `-s -- --tui` for TUI).
- **Android:** tag-triggered releases attach a V2-signed `Valkyriessh.<version>.apk` for arm64-v8a (including automatic Android 17 `ACCESS_LOCAL_NETWORK` permission prompting for direct LAN SSH). This is experimental sideload distribution, not a Play Store release; see the [Android guide](docs/wiki/Android.md) and [Capability matrix](docs/capability-matrix.md).

---

## Enterprise direction (design recorded, implementation parked)

ValkyrieSSH retains its **local-first Community / Personal experience**. An optional self-hosted Enterprise mode has been **designed and documented, but its implementation is parked** — the design records propose SSO, team and host-level permissions, centrally enforced security policies, auditable approvals, shared credential-provider integrations and staged fleet operations as future work only.

**No enterprise capabilities are shipped or promised.** The current local encrypted vault, optional encrypted config sync and local fleet operations do not provide centralized identity, tenant isolation or organization-wide governance.

- [Enterprise user roadmap](docs/wiki/Enterprise-Roadmap.md)
- [Engineering architecture and release gates](docs/design/enterprise-architecture.md)
- [ADR-001: enterprise control-plane decisions](docs/design/enterprise-control-plane-adr.md)
- [GUI information-architecture specification](docs/design/gui-information-architecture.md)
- [Epic #229 — closed 2026-12-19 with disposition: design phase shipped, implementation parked; reopen to resume planning](https://github.com/mwbreur/ValkyrieSSH/issues/229)

## What it does

You add a server once. After that it sits on the dashboard as a card with live CPU, RAM and disk, uptime, distro, the top processes eating your CPU, and a badge for what runs on it. One click on `sh` drops you into a real PTY terminal. One click on `files` opens a two panel SFTP browser. Ten servers fit on one screen and refresh on their own.

### Live dashboard, charts, containers & systemd
Cards for every host with CPU, RAM, disk, and **live NVIDIA GPU & VRAM** (`nvidia-smi`) bars, uptime, OS version, top processes, environment/safety badges (`PROD`, `STAGING`, `DEV`, `RO`), and a Docker badge showing how many containers are up. Bars turn yellow, then red, so a sick server is obvious from across the room — and each host card has:
- **Docker & Podman container manager:** Auto-detects Docker or Podman over SSH (no server agent), lists and filters containers (`All`, `Running`, `Stopped`, `Unhealthy`), supports confirmed Start/Stop/Restart, and shows searchable bounded logs.
- **systemd service controls & journal viewer:** Lists `systemctl` services with search and a **Failed only** filter, supports confirmed Start/Stop/Restart, and opens a severity-filtered bounded `journalctl` log viewer.
- **Per-host alert thresholds & Ignore toggles** (so an AI server intentionally holding 94% VRAM doesn't stay red).
- **Historical metric charts (`1h` / `24h` / `7d`) & desktop alerts** with min/avg/max summaries, threshold bands, hysteresis, cooldown, recovery notifications, per-host mute, and a local alert history — zero telemetry or cloud upload.
- **Flexible fleet organization:** clickable tag filter chips, **Online only** filter, hide/unhide individual hosts, host rename, multi-address IP failover (`addresses` fallback on connect errors), sorting, and drag-and-drop card ordering. Group hosts by label into a fleet-of-fleets view and pin favorites (#307); maintenance mode silences alerting for planned work windows (#304); an opt-in session restore brings recent hosts back after a restart (#305).

### Fleet health snapshots & diagnostics
- **Multi-host health scan:** press `5`/`F5`, then `r`, and every host in scope — the dashboard's tag filter decides scope — is probed and rendered as a status matrix; `Enter` drills into one host, `x` cancels an in-flight scan, `Esc` returns to the dashboard. Read-only by design: manual-run only, bounded fan-out with short probe timeouts, reusing the dashboard's warn/critical thresholds, and no command execution anywhere on this path. The desktop app carries the same matrix with its own layouts (#221), exports rows as CSV, and lets the status bar export healthy/warning/critical hosts for reports (#296). Optionally an opt-in config schedule (`[schedules]`, secret-free) may also start that read-only scan while the app is open — nothing runs unattended after it closes; `l` on the fleet screen shows every schedule's cadence, scope and last run plus entries dropped as config typos (#223). Approved multi-host operations run on this same scope — see below.
- **Diagnostics Centre & redacted support bundle (#294):** inspect connection/sync health in one place and export a secret-redacted diagnostic bundle for troubleshooting without leaking credentials or host keys.

### Approved fleet operations (terminal app)
- **Preview → confirm before anything is sent:** press `o` on the fleet screen and a popup shows the exact saved-snippet command plus the exact hosts it would run on — the same tag-filtered scope as the health scan. `j`/`k` cycle entries, `y`/`Enter` confirms, `Esc` backs out cleanly.
- **Risk tags gate destructive commands:** snippets tagged Destructive or Privileged — plus any legacy entry not yet explicitly classified, shown as **Unclassified** — need a second confirmation press; the acknowledgement resets whenever you switch entries, so every risky snippet gets its own explicit consent — and approval is re-checked in the Rust backend before the run starts; read-only hosts still refuse automated execution (#222, #237).
- **Cancel without losing evidence:** `x` cancels an in-flight operation; hosts that had not finished report Cancelled with whatever partial output they collected rather than being silently dropped.
- **Redacted local history:** completed operations summarise on the fleet screen's header line and — opt-out via config — append to a local history file holding only the snippet label, host names and outcome counts. Command lines and addresses are never written; per-host output is capped at 2,000 characters (#189, #222).

### Split-pane terminals, reconnect & `tmux`
Full GPU-accelerated (WebGL with automatic DOM fallback) PTY sessions with:
- **Split-pane workspaces:** switch seamlessly between **1×1**, **1×2 (side-by-side)**, **2×1 (stacked)**, and **2×2 (grid)** layouts without dropping or reconnecting active sessions, with drag-to-resize dividers, per-pane host/tab pickers, and an opt-in **Broadcast input** toggle (off by default, with a prominent status banner when active).
- **Reconnect & optional `tmux` reattachment:** disconnected, failed, or restored tabs stay readable and offer one-click **Reconnect** or **Reconnect + tmux** (safely attaching or creating a named `tmux` session). You can also set a **Default tmux session** per host in the Host Editor so terminals attach automatically and survive app restarts. Terminal tabs restore across restarts in a disconnected state and never silently auto-connect.
- **OSC 52 clipboard support:** remote TUI apps over SSH (`tmux`, `vim`/`neovim`, Ariadne, Claude Code, Codex) can copy directly to your local clipboard.
- **Custom typography, profiles, tab protection & flow control:** pick any installed monospace font family & size with live reflow across all open tabs, save named terminal profiles applied from the context menu (#296), enable optional **Confirm before closing tabs**, configure per-host **Remote command** / **Force TTY**, and stay responsive under heavy output bursts via bounded frame coalescing.

### Two panel SFTP, transfer queue & directory sync
Local on the left, remote on the right. Tick the files and folders you want and move them across, or drag them from one side to the other, or straight from your file manager onto the server. Watch transfer progress in the **global transfer queue** with automatic bounded retry, cancel transfers or recursive deletions, select many items at once, and see when each file was last changed. Use **Sync** for a **previewable recursive one-way directory comparison** (`Local → Remote` or `Remote → Local`) with optional SHA-256 hash comparison, grouped into `New`, `Changed`, `Unchanged`, and `Target only` — target-only files are never deleted by default, and overwriting changed files requires explicit confirmation. Downloads are hardened against symlink and parent-directory TOCTOU races (`openat`/`mkdirat` + `O_NOFOLLOW` on Unix, symlink component & post-open metadata verification on Windows). Open remote files in the built-in editor and save changes back to the server. Nobody remembers `scp -r` syntax anyway. Interrupted transfers resume where they left off — the resume ledger survives restarts — every transfer lands in a searchable history panel with speed readouts and integrity tri-state (#293).

### Snippets & production safeguards
Save the commands you paste every week. Pick a snippet, tick the hosts to send it to, and run it across all of them at once with parameter substitution (`sudo systemctl restart {{service}}`). Output streams back **live** with a stop control, so a long fan-out never leaves you guessing. Mark sensitive servers as **Production** or **Read-only** — read-only hosts block automated snippet execution, and any run targeting production hosts requires explicit confirmation listing the exact production targets (enforced in the Rust backend as well as the UI).

### Local & dynamic port forwarding (`ssh -L` and `ssh -D`)
Declare `LocalForward` and `DynamicForward` in `~/.ssh/config`, `hosts.toml`, or the host editor and the tunnels come up with the connection. Each `DynamicForward` port serves a local **SOCKS5 proxy** on `127.0.0.1` — point any app at it, `ssh -D` style — with every CONNECT riding its own `direct-tcpip` channel through the SSH connection and the server resolving the target. Multiple lines accumulate like in OpenSSH, ports persist in `hosts.toml`, proxies bind before the first dial and stop when the connection closes.

### Security
- **Explicit SSH host-key verification:** Unknown host keys are never accepted silently. Before authentication proceeds, both GUI and TUI pause and display the host, key algorithm, and SHA-256 fingerprint so you can **Trust & Save**, **Trust Once** (session-only), or **Cancel**. Changed host keys remain a strict hard failure.
- **Encrypted credential vault:** Host passwords never live in `hosts.toml` — saving hosts scrubs any legacy plaintext from disk. Secrets sit in an AES-256-GCM encrypted blob keyed by your master password (argon2id KDF at OWASP-recommended parameters, fresh nonce per save), stored locally only. A wrong master is indistinguishable from corruption; no keyring, no cloud, no telemetry.
- **Private config files:** Local host/snippet/app config files are written atomically with owner-only permissions (`0700` dir / `0600` file, `O_NOFOLLOW`) from creation time.
- **Hardened desktop webview:** Ships with a restrictive Content Security Policy (CSP) and zero remote telemetry.

### Optional AI troubleshooting assistant & internal Ops Agent
Disabled by default — nothing is downloaded, started, or sent anywhere until you turn it on. Point it at any **OpenAI-compatible endpoint** you choose (loopback HTTP for local models like Ollama/LM Studio, or HTTPS for remote endpoints with an optional API key stored in the encrypted Vault).
- **Chat Mode:** Helps explain SSH configuration problems, key setup, and connection errors, and can suggest allowlisted settings changes as reviewable diffs.
- **Agent Mode (Tools):** Clean-room native Rust tool loop strictly scoped to ValkyrieSSH. Read-only inspection tools (`list_hosts`, `get_settings_summary`, `list_snippets`, `read_diagnostics`, `diagnose_host_network`, `get_app_help`) run automatically with secret redaction and output caps — including cross-platform DNS/TCP/SSH-banner/ICMP probes that separate OS/network/VPN issues from ValkyrieSSH auth/config issues. Mutating and remote tools (`update_setting`, `set_host_maintenance`, `run_ssh_command`) **always pause for an explicit Approve / Deny card** before anything is written or executed (`read_only` hosts are hard-blocked from SSH execution).
- **System Tray shortcut:** Right-click the desktop tray icon → **Open AI Assistant** to jump straight into Agent Mode.
- A privacy guard scrubs recognized secrets from text **before** anything enters a prompt, all host/config/tool outputs are treated as untrusted data, and every network call is bounded and user-triggered — no bundled model, no background pollers.

### Search everything
Hit ⌘K and start typing. Every host you have, plus every session already open. Enter drops you into a terminal on the host you picked, or back into the session you left.

### Streamer mode
Swaps every real IP on screen for a fake one. Record a demo or share your screen without leaking client infrastructure.

### Light/dark themes & i18n
Both light and dark themes ship in the app (switch from the sidebar), along with built-in **English / Simplified Chinese (`zh-CN`)** language switching in Settings.

### Optional encrypted cloud config sync
Disabled by default. Sync selected manually added host records (passwords excluded), UI/confirmation preferences, and vault reference names across machines using a **Local folder**, **WebDAV**, or **Valkyrie Cloud (Zero-Knowledge)** backend (HTTPS required for remote endpoints). **Snippets, vault secrets, and master passwords are not synced.** Payloads are sealed client-side as opaque AES-256-GCM envelopes before leaving your machine. For **Valkyrie Cloud**, paste your `vsk_live_...` token directly in **Settings → Cloud Sync** (held in session memory only, never written to `config.toml`; CLI/TUI users can also export `VALKYRIESSH_CLOUD_TOKEN`). Interested in Managed Pro Cloud Sync or Self-Hosted Team Docker? Join the [Early Access Waitlist (#347)](https://github.com/mwbreur/ValkyrieSSH/discussions/347). Choose which entry categories to sync in Settings; optional background sync only pushes selected entries, while pulls always remain preview-and-confirm. On Android, periodic pushes are scheduled through WorkManager (network-gated, with a 15-minute OS floor) and can run headlessly when **Keep the session key** is enabled; physical-device end-to-end qualification is still outstanding. Manual preview, push and apply remain available. Actions are named by direction — **Save this device to cloud** uploads this machine, **Preview import from cloud** reviews what another device pushed before you apply it — and every operation shows busy/disabled feedback while it runs. The **Session sync key** must be the same phrase on every device: it seals the payloads client-side and is independent of your vault master password. By default it is entered per operation; Android's opt-in **Keep the session key** setting stores it using Android Keystore so WorkManager can run headless pushes. Physical-device Keystore qualification remains outstanding.

The desktop app's Settings also exposes locally encrypted restore points created after successful pushes. Review a generation's contents before restoring; overwrites and removals require explicit confirmation.

### Connection diagnostics
Use **Test connection** on a host to run user-triggered DNS, TCP, SSH handshake, host-key, and authentication checks with actionable failure hints. The TUI also supports `valkyriessh --diagnose HOST` for a redacted one-shot report. Diagnostics do not run continuously or send telemetry.

### Small
Around 130 MB of RAM with several sessions open, on a 20 MB download. Termius on the same machine, doing nothing, sat at 649 MB across nine processes. Full numbers in the [comparison](#comparison).

### Small-window support
The desktop GUI now works in much smaller windows — down to a 100×100 minimum (previously 880×560). Below the width/height breakpoints the chrome compacts, controls wrap or collapse to icons, dialogs fit and scroll internally, and the sidebar stays fully reachable. At normal desktop sizes nothing changes.

### Portable mode (USB installs)
Drop an empty marker file — `VSK-PORTABLE.txt` (canonical), the legacy `VSK-PORTRABLE.txt` alias, or `Portable.dat` — next to the executable and ValkyrieSSH runs portable: all settings and state (`config.toml`, `hosts.toml`, `snippets.toml`, `vault.bin` and the rolling log) are stored beside the binary instead of in the platform config directories, so a USB stick carries your whole setup. Without the marker, nothing changes — files stay where they always were.

### Android app (experimental sideload build)
The tag-driven Android workflow is configured to build an **arm64-v8a RELEASE APK** and attach the V2-signed `Valkyriessh.<version>.apk` to its matching GitHub Release. Download the APK from a successfully published release and sideload it; releases use the same signing key so updates can install over the previous build. This is an experimental sideload distribution, not a Play Store release. The phone shell runs edge-to-edge with safe-area-aware chrome — dialogs, the command palette and banners clear the status and gesture bars — and the host editor, SFTP dialogs and settings adapt to narrow screens. Launcher and packaged icons are rendered from the 512 px ValkyrieSSH brand master.

**Current Android limits:** CI cross-compilation and APK packaging/signing are automated, but full physical-device acceptance is still outstanding ([mobile roadmap](docs/design/mobile-companion.md)). Cloud sync is scheduled through WorkManager (network-gated, 15-minute OS floor); the opt-in **Keep the session key** toggle (Settings › Cloud sync) allows headless rounds while the GUI is closed. End-to-end physical-device qualification remains outstanding; imports stay a manual preview → confirm. Since v2.9.10, active terminals, SFTP sessions and tunnels also request an Android foreground keep-alive service with an ongoing notification and partial wake lock while sessions are open. This service stops when the last session closes or the app is swiped away; OEM/device behaviour still needs physical-device qualification. Those paths plus the hardware-backed vault (`DeviceVaultLayer`, startup JNI init and Keystore invalidation propagation shipped in PR 181) still need physical-device proof — the tracking issues are closed, but their hardware checklists are user-side. Runtime permission retries now cover Android 17/HyperOS prompt quirks and route denials to a re-prompt toast or the Settings deep-link (#286–#288). Do not treat the current Android vault as fully hardware-backed or biometric-protected; the password-based encrypted file vault remains the recovery/source-of-truth path.

---

## SSH key setup

Password auth on a fresh VPS is the thing you always mean to fix and never do. ValkyrieSSH does it in one click.

Pick a host you added yourself that has no key configured, hit **Set up SSH key**, and the app generates an Ed25519 key, appends the public half to `authorized_keys`, and switches the host over to key auth. It then opens a fresh connection with the new key to prove the key works, and only after that does it turn password login off. There is no confirmation step in between: starting the flow means going through with it.

Before touching `sshd_config` it saves a backup on the server. If any step fails, it restores the backup and leaves your access exactly as it was. Your private key never leaves your machine, and nothing gets sent anywhere except the server you chose.

The code lives in [`crates/valkyriessh-core/src/ssh/key_setup.rs`](crates/valkyriessh-core/src/ssh/key_setup.rs). Read it before you point this at production. That is the whole point of shipping it open source.

Keys with a passphrase work too. When a key is encrypted, ValkyrieSSH asks for its passphrase once and keeps it in memory until you quit; it is never written to disk. On macOS and Linux a key already loaded in `ssh-agent` is used without asking; on Windows the OpenSSH Authentication Agent and Pageant are supported too. The host **Password** field is the server login password, not a key passphrase — store it in the encrypted vault (above), which never writes plaintext to disk.

Certificate-based identities work as well: set `CertificateFile` per host (in `~/.ssh/config`, `hosts.toml`, or the Add/Edit form's **Certificate File** field) and an OpenSSH user certificate — including `<identity>-cert.pub` discovered automatically beside the identity — rides the publickey handshake instead of the bare key. Servers that demand keyboard-interactive challenges are answered in-app as well, with prompts in both GUI and TUI.

### Windows `.ssh/config` & passwordless setup

ValkyrieSSH automatically reads **`%USERPROFILE%\\.ssh\\config`** on Windows (for example, `C:\\Users\\<you>\\.ssh\\config`) at startup — never writing to it — and imports every `Host` entry along with `HostName`, `User`, `Port`, `IdentityFile`, `LocalForward`, and `ProxyJump`.

Coming from PuTTY? Export your saved sessions (Session → Saved Sessions → Export) as a `.reg` file and use the Dashboard's **Import PuTTY** action to preview and adopt them as hosts. PuTTY `.ppk` identity files are supported too — an encrypted one prompts for its passphrase once, in memory.

To set up a passwordless entry on Windows:

1. **Generate an Ed25519 key pair** in PowerShell (press Enter to leave the passphrase empty for fully passwordless login, or set one if preferred):
   ```powershell
   ssh-keygen -t ed25519 -f "$env:USERPROFILE\.ssh\id_ed25519"
   ```
2. **Copy the public key to your Linux host** (replace `user@192.168.10.25` with your server):
   ```powershell
   Get-Content "$env:USERPROFILE\.ssh\id_ed25519.pub" | ssh user@192.168.10.25 "mkdir -p ~/.ssh && chmod 700 ~/.ssh && cat >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys"
   ```
3. **Add the host to `%USERPROFILE%\.ssh\config`**:
   ```sshconfig
   Host gpu-node-01
       HostName 192.168.10.25
       User alex
       IdentityFile ~/.ssh/id_ed25519
       LocalForward 127.0.0.1:8080 127.0.0.1:8080
       ServerAliveInterval 30
   ```
4. **Refresh or reopen ValkyrieSSH** — `gpu-node-01` appears automatically on your Dashboard and connects passwordlessly using your key (with any `LocalForward` tunnels ready to toggle).

---

## Comparison

Memory and CPU measured on an M4 Mac with both apps open and idle.

| | ValkyrieSSH | Termius | tmux + ssh |
|---|---|---|---|
| RAM at idle | ~130 MB | ~649 MB | tiny |
| Processes | 4 | 9 | 1 |
| Live metrics dashboard | ✅ | ✅ | ❌ |
| Two panel SFTP & directory sync | ✅ | ✅ | ❌ |
| Snippets & broadcast | ✅ | ✅ | ❌ |
| Docker / Podman & systemd Ops | ✅ | ❌ | ❌ |
| One click key setup | ✅ | ❌ | ❌ |
| Zero-knowledge E2E sync | ✅ (Valkyrie Cloud, WebDAV, Local) | ✅ (paid cloud only) | ❌ |
| Internal AI Ops Agent (BYO LLM) | ✅ (opt-in, approval-gated) | 💰 (cloud AI) | ❌ |
| Android companion (APK) | ✅ | ✅ | ❌ |
| Account required | ❌ | ✅ | ❌ |
| Telemetry | ❌ | ✅ | ❌ |
| Open source | ✅ (Apache-2.0) | ❌ | ✅ |
| Price | Free app · optional Pro/Team Cloud Sync | 💰 Subscription | Free |

tmux stays in the table because it is what most of us actually use. It wins on weight and loses on everything visual.

---

## The TUI version

ValkyrieSSH started in the terminal, and the TUI is still here, still maintained, still gets releases.

<img src="assets/valkyriessh-tui-preview.jpg" alt="ValkyrieSSH TUI Terminal Dashboard" width="900">

Same engine underneath: the repo is a cargo workspace where `crates/valkyriessh-core` holds the logic and the frontends sit on top. Dashboard, SFTP, snippets, multi session tabs, fuzzy search, plus four themes (`default`, `dracula`, `nord`, `gruvbox`) and remappable keys in `config.toml`.

```bash
# Quick install (macOS & Linux prebuilt TUI binary)
curl -fsSL https://raw.githubusercontent.com/mwbreur/ValkyrieSSH/main/install.sh | sh -s -- --tui

# Or build & install directly from source via Cargo
cargo install --git https://github.com/mwbreur/ValkyrieSSH.git valkyriessh
```

Then run `valkyriessh`. Press `a` to add a host, `/` to search, `g` to group by tag, `?` for help, `Shift+K` to set up keys on the selected host.

Prebuilt TUI binaries for Linux, macOS, Windows and Termux live on the [Releases](https://github.com/mwbreur/ValkyrieSSH/releases) page under the `valkyriessh-*` files. Config sits in `~/.config/valkyriessh/` on Linux, `~/Library/Application Support/valkyriessh/` on macOS, `%APPDATA%\valkyriessh\` on Windows. Your `~/.ssh/config` is read at startup and never written to.

Full options, keybindings and config examples: `man valkyriessh`.

---

## Troubleshooting

**macOS: hosts on your network fail with "No route to host."** macOS lets an app reach devices on the local network only once you allow it. Turn ValkyrieSSH on in System Settings → Privacy & Security → Local Network (off and on again if it already is), then reopen the app. For `valkyriessh`, the terminal app it runs in needs the same permission; Apple's Terminal has it already.

**Android app: no server connects until Tailscale is on.** The app ships with full internet permissions and dials hosts through the system DNS resolver, so when *every* host fails outside a VPN the cause sits outside the app. Two common patterns: (1) Android restricts network access for individual apps — data saver, "unrestricted data" off, OEM battery managers or device policy can do this to sideloaded apps, and a VPN like Tailscale routes around per-app rules because its traffic is attributed to the unrestricted VPN app; (2) your hosts are only reachable inside your tailnet or LAN — LAN-only addresses (`192.168.x.x`) or tailnet MagicDNS names (`.ts.net`) do not resolve or route outside it, and Tailscale supplies both name resolution and the route at once. Check Settings → Apps → ValkyrieSSH → mobile data is unrestricted, try an IP literal instead of a hostname, and test the same host on home Wi-Fi with Tailscale off.

**Synology: the terminal ends with "Permission denied, please try again." right after the password.** DSM gives a shell only to members of the administrators group, and only while Control Panel → Terminal & SNMP → Enable SSH service is on. Other accounts can still use SFTP.

**Linux Wayland: titlebar looks foreign (GNOME) or its window buttons do nothing until maximized (KDE Plasma).** Fixed by the tao 0.36+ server-side-decoration update this app builds against — if you still see it, your build predates the fix. The app prints which display backend a launch got (`ValkyrieSSH: running on Wayland (…)`) to stderr; forcing XWayland (`GDK_BACKEND=x11 valkyriessh`) and the WebKit software-rendering switch are covered in [doc/linux-wayland.md](doc/linux-wayland.md).

**GUI terminal: selecting across wrapped lines misjoins text or the highlight drifts after a window resize.** Upstream xterm.js defects (stale wrap flags on resized scrollback, ligature highlight under the WebGL renderer) — reprint the content after resizing, or use a ligature-free terminal font. Findings and workarounds: [doc/wrapped-line-selection.md](doc/wrapped-line-selection.md).

---

## Contributing

Pull requests welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the setup, the conventions and the checklist. Open an issue first if you plan something big, so we do not both build it.

Workspace layout:

```
crates/valkyriessh-core   engine, frontend agnostic
crates/valkyriessh        TUI application (binary: valkyriessh)
crates/valkyriessh-gui    Tauri desktop application
```

## Support

Questions and ideas fit [GitHub Discussions](https://github.com/mwbreur/ValkyrieSSH/discussions);
bugs belong in [issues](https://github.com/mwbreur/ValkyrieSSH/issues) (please redact hostnames,
IPs and anything secret). This is a hobby project maintained in spare time, so replies can
take a while — a clear report with your version, OS and steps to reproduce helps a lot.

ValkyrieSSH is free and open source. If it saves you time and you'd like to chip in, you can [donate via PayPal](https://paypal.me/MichielBreur) — entirely optional, and separate from the optional Valkyrie Cloud sync service.

## Security

Please see [SECURITY.md](SECURITY.md) for private vulnerability reporting and safe-testing guidance.

## License

Apache 2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

<div align="center">

### ⭐ Star the repo if ValkyrieSSH saved you a terminal tab

[Report a bug](https://github.com/mwbreur/ValkyrieSSH/issues) •
[Request a feature](https://github.com/mwbreur/ValkyrieSSH/issues) •
[Discussions](https://github.com/mwbreur/ValkyrieSSH/discussions)

</div>
