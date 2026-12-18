# SSH hosts and connections

## OpenSSH configuration

ValkyrieSSH reads existing OpenSSH config entries at startup, including common options such as HostName, User, Port, IdentityFile, ProxyJump, LocalForward and DynamicForward. On Windows it reads `%USERPROFILE%\.ssh\config`; on macOS/Linux it reads `~/.ssh/config`.

The application reads this file; it does not rewrite it. Manage ValkyrieSSH-specific host records in the application or its own configuration.

## SSH keys

Ed25519 keys are supported, as are encrypted private keys and supported SSH-agent integrations. A key passphrase is requested when needed and is kept in memory for the running session, not written to disk.

The Set up SSH key workflow can generate a key, install the public key on the selected server, test a fresh key-authenticated connection, and then disable password login as part of the guided operation. Review the target and understand the server-side changes before starting this operation; it is intended to change authentication on that host.

OpenSSH user certificates can be configured through CertificateFile. Keyboard-interactive authentication prompts are supported in the GUI and TUI.

## Bastions and forwarding

- **ProxyJump:** configure a jump host in OpenSSH config or the host editor.
- **Local forwarding:** map a local port to a destination reachable from the SSH server.
- **Dynamic forwarding:** expose a local SOCKS5 proxy through an SSH dynamic forward.

Forwarding listeners are local services. Bind only to interfaces you intend to expose; use loopback for local-only access.

## Host identity

Unknown host keys require an explicit trust decision. Always verify the SHA-256 fingerprint against a trusted server console or administrator before saving trust. A changed host key can indicate a legitimate server rebuild, DNS/IP reassignment or a man-in-the-middle attack; verify out-of-band before proceeding.

## Production safeguards

Mark sensitive hosts as Production or Read-only. Snippet execution targeting production hosts requires explicit confirmation; read-only hosts block automated snippet execution. Review multi-host actions carefully before confirming them.
