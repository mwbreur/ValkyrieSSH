# Security Policy

## Supported versions

Only the **latest published release** receives security fixes. ValkyrieSSH
ships frequent small releases; if you are reporting a problem, please first
check whether it still reproduces on the newest release from the
[Releases page](https://github.com/mwbreur/ValkyrieSSH/releases/latest).

## Reporting a vulnerability

Please do not report security vulnerabilities in public GitHub issues or
discussions.

Use GitHub's **Report a vulnerability** option in this repository's Security
tab to send a private report, if it is available. Include:

- the affected version (or commit) and platform (desktop GUI, TUI, Android);
- the impact — what an attacker could do, and what access they would need;
- clear reproduction steps, or a minimal proof of concept, where possible;
- any suggested fix or mitigation you already have in mind.

Please redact real hostnames, IP addresses, usernames, keys and passwords
from reports and attachments. Never attach your vault file, `hosts.toml`, or
private keys.

If private vulnerability reporting is unavailable, contact the repository
maintainer privately through their GitHub profile before sharing technical
details publicly.

This is a small, independently maintained project: reports are handled on a
best-effort basis, with no guaranteed response time or bounty. You will get
an acknowledgement once the report has been read, and credit in the release
notes if you would like it. Please give the maintainer a reasonable chance
to ship a fix before disclosing publicly.

## Scope

Reports are welcome for vulnerabilities affecting ValkyrieSSH, including its
SSH connection handling, host-key verification, credential storage and
vault, SFTP operations, port forwarding, cloud config sync, the update
mechanism, release artifacts and checksums, and the desktop, TUI and
Android applications.

Out of scope: vulnerabilities in servers you connect to, in third-party
dependencies that are already publicly known and tracked upstream (a pointer
to the advisory is still appreciated), and issues that require an attacker
to already control your unlocked local account or device.
