# Workload matrix — cross-platform stress & recovery qualification (#332)

Documented scenario matrix separating **already CI-covered** from **pending bounded stress**,
with reproducible fixture definitions. Basis: `main` at `d34cad4` (2026-12-30; scenarios W1–W8
below are **carried forward** from the `e66fee0` baseline — no new bounded stress runs have
been executed since `e66fee0`, only unit-level regression tests for `#350`, `#352`, `#354`,
`#360`, `#362`, and `#365` were added). No marketing scale numbers: every target below is a
*test budget*, not a measured claim, until a run is recorded.

## Scenario matrix

| # | Scenario | Fixture (reproducible) | Current coverage | Status |
|---|---|---|---|---|
| W1 | Hundreds of saved hosts; large fleet scan | Generated config TOML with 300 hosts (`tests/fixtures/gen_hosts.rs` pattern) | Fleet matrix e2e uses small sets | **pending**: bounded generator test |
| W2 | Multiple simultaneous SSH sessions + SFTP transfers | N parallel `download_file` tasks against local sshd fixture | Concurrency of ledger writes tested in unit (#326, PR #338) | partial: transfer-level concurrency pending |
| W3 | Large dirs, deep paths, Unicode names, odd permissions | Fixture tree: depth-8 nesting, emoji/CJK names, 0o600/0o400 modes | SFTP listing tests cover basics | **pending** |
| W4 | Network interruption / server restart / DNS change mid-transfer | Kill sshd mid-stream; assert ledger partial + guarded resume | Guarded resume unit-tested incl. identity refusal (PR #338) | partial: live-drop integration pending |
| W5 | Sleep/resume, app crash, forced termination + restart | Simulated crash between journal writes; ledger sidecar reload | Resume ledger persistence tested across "restart" (#293 wave) | partial |
| W6 | Concurrent GUI/TUI access to shared settings/vault/history | Two processes on one config dir; OS file lock (`File::try_lock`) + unique temp renames (#342) | Real multi-process resume-ledger contention test (`multi_process_ledger_writers_preserve_both_keys`) passing in CI | partial: resume ledger covered cross-process; settings/vault e2e pending |
| W7 | Upgrade from previous config/vault formats + rollback | Old-format fixtures (2.9.x vault blobs) loaded by current code | Migration tests exist in vault/sync suites | covered at unit level |
| W8 | Slow/unresponsive servers; cancellation, timeouts | Stall fixture server; `Cancel` token paths | Cancel/timeout checks in transfer loops | covered at unit level |

## Bounded stress rules (when runs are added)

- Runtime cap per scenario: ≤ 5 min; memory sample every 30 s; record peak RSS, FD count,
  spawned task count at start/mid/end — growth beyond baseline fails the run.
- Assertions per run: no duplicate ledger keys, no lost history entries, no corrupt JSON
  (sidecar parses), no leaked handles (FD count returns to baseline).
- Results are recorded in this file's matrix with date + commit, never estimated.

## Acceptance mapping (#332)

- Documented matrix + fixture definitions: this file.
- Deterministic failure/recovery automated tests: ledger identity/concurrency unit tests shipped (PR #338); W4/W5 live-drop integration is the next increment.
- Bounded stress with limits: rules above; runs pending.
- Growth capture (mem/CPU/FD/tasks): rule defined; recording pending.
- Scale targets as measured results: none claimed yet — matrix deliberately says "pending".
