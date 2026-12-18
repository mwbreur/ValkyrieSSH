# Getting started

## Install

Download the installer for your operating system from [GitHub Releases](https://github.com/mwbreur/ValkyrieSSH/releases). macOS and Linux users can also use the install script documented in the [main README](../../README.md). The TUI can be installed with the script's `--tui` option or from Cargo.

Android is a separate experimental sideload build. Read [the Android guide](Android.md) before installing it.

## First launch

1. Start ValkyrieSSH. The dashboard initially opens without requiring an account or login.
2. Existing OpenSSH host entries are read from your normal SSH config location (for example, `~/.ssh/config` on macOS/Linux and `%USERPROFILE%\.ssh\config` on Windows).
3. Review imported hosts and confirm host details before connecting.
4. Select a host and connect. Unknown SSH host keys trigger an explicit fingerprint verification prompt.
5. Configure a credential in the encrypted vault if password authentication is needed.

ValkyrieSSH reads your OpenSSH config; it does not use it as its own writable settings database.

## Add a host manually

Use the dashboard's Add Host action. Enter the hostname or IP address, SSH port, username and authentication details. You can also configure tags, environment/safety labels, multiple addresses for failover, a default tmux session, and forwarding settings where supported.

## Connect safely

On first connection to an unknown host, compare the displayed SHA-256 host-key fingerprint with a trusted source. Choose Trust & Save to persist it, Trust Once for a session-only exception, or Cancel. A changed host key is a hard failure; do not bypass it without independently verifying the change.

## Next steps

- Learn about [SSH keys, bastions and tunnels](SSH-Hosts-and-Connections.md).
- Read the [security and vault guide](Security-and-Vault.md).
- Explore the README for SFTP, terminal workspaces, snippets, container management, systemd, metrics and other features.
