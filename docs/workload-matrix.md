# Workload matrix — cross-platform stress & recovery qualification (#332 / #369)

Documented scenario matrix separating **automated CI qualification** from **optional long-soak
hardware runs**, with reproducible fixture definitions.

- **Latest automated qualification run:** 2026-12-30 on Windows 11 (`x86_64`), Rust debug profile,
  via `cargo test -p valkyriessh-core --test workload_qualification -- --nocapture` (branch
  `test/workload-qualification` on top of `main` at `22f0268`).
- **Policy:** No marketing scale numbers — only measured results from executable tests are
  recorded below.

## Scenario matrix

| # | Scenario | Fixture (reproducible) | Automated coverage | Latest measured result | Status |
|---|---|---|---|---|---|
| W1 | Hundreds of saved hosts; large fleet config round-trip | 300 generated `Host` entries across 6 groups with tags, favourites, and stripped passwords (`workload_qualification::w1_three_hundred_hosts_fleet_config_roundtrip`) | CI automated (`valkyriessh-core --test workload_qualification`) | 300/300 hosts preserved; `save=17ms`, `load=44ms`; 0 plaintext passwords persisted | **PASS (CI)** |
| W2 | Multiple simultaneous SSH sessions + parallel ledger writes | 8 concurrent in-process `russh::server` sessions executing commands alongside 8 parallel `mutate_resume_ledger` tasks (`w2_concurrent_ssh_sessions_and_parallel_ledger_writes`) | CI automated (`workload_qualification` + ledger unit tests) | 8/8 sessions + 8/8 ledger namespaces intact in `141ms` | **PASS (CI)** |
| W3 | Deep paths, Unicode/CJK/emoji names, zero-byte files, tamper recheck | Depth-8 directory tree (`d2_日本語`, `d3_café`, `d8_🚀_leaf`), zero-byte file, directory negative case, SHA-256 tamper mismatch (`w3_deep_nesting_unicode_and_checksum_classification`) | CI automated (`workload_qualification`) | All depth-8 Unicode + zero-byte + tamper assertions passed in `10ms` | **PASS (CI)** |
| W4 | Interrupted transfer & guarded resume verification | Simulated partial 4096/8192-byte file with prefix SHA-256 recorded in resume ledger; matching prefix resumes, changed/missing prefix fails closed (`w4_w5_interrupted_transfer_recovery_and_corrupt_journal_tolerance`) | CI automated (`workload_qualification` + PR #338 unit tests) | Matching prefix allowed; mutated/missing prefix refused | **PASS (CI)** |
| W5 | App crash / truncated journal line + restart recovery | Truncated corrupt JSONL line injected into `sftp-transfer-history.jsonl` followed by 5 valid appends and full reload (`w4_w5_interrupted_transfer_recovery_and_corrupt_journal_tolerance`) | CI automated (`workload_qualification`) | 5/5 valid records recovered across corrupt crash line | **PASS (CI)** |
| W6 | Concurrent access to shared resume ledger & encrypted vault | 16 concurrent threads mutating distinct keys in one resume ledger + 25-secret `FileVault` create/lock/reload (`w6_concurrent_ledger_and_vault_contention`) + multi-process `multi_process_ledger_writers_preserve_both_keys` | CI automated (`workload_qualification` + multi-process ledger test) | 16/16 unique ledger keys + 25/25 vault secrets intact in `1397ms` | **PASS (CI)** |
| W7 | Upgrade from previous config/vault formats + rollback | Old-format fixtures (2.9.x vault blobs) loaded by current code | Covered at unit level in vault/sync suites | Existing unit tests passing | **PASS (unit)** |
| W8 | Slow/unresponsive servers; cancellation, timeouts | Stall fixture server; `Cancel` token paths | Covered at unit level in transfer loops | Existing unit tests passing | **PASS (unit)** |

## Bounded stress rules (for extended soak runs)

- Runtime cap per scenario: ≤ 5 min; memory sample every 30 s; record peak RSS, FD count,
  spawned task count at start/mid/end — growth beyond baseline fails the run.
- Assertions per run: no duplicate ledger keys, no lost history entries, no corrupt JSON
  (sidecar parses), no leaked handles (FD count returns to baseline).
- Long-duration multi-hour soak profiling (RSS/FD telemetry over real WAN networks) remains
  an optional manual release-qualification exercise; CI enforces the bounded W1–W8 suite on
  every PR.

## Acceptance mapping (#332 / #369)

- Documented matrix + fixture definitions: this file.
- Automated cross-platform qualification tests for W1–W6: `crates/valkyriessh-core/tests/workload_qualification.rs` (runs in CI on Linux and Windows).
- Deterministic failure/recovery & contention assertions: zero lost hosts, zero duplicate ledger keys, fail-closed resume guards, corrupt journal resilience.
- Scale targets recorded strictly as measured results from actual runs, never estimates.
