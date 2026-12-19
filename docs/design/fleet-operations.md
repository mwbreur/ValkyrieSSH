# Fleet operations — design (issue #189)

Umbrella request: select a saved host group or explicit host set, run a **reviewed**
operation across that fleet, and see per-host results in one view. Split into a
**Phase 1 read-only health snapshot** (this document's core plan), **Phase 2 approved
operations**, and tracked later phases (schedules, TUI/GUI matrix polish). Hard rule
from #189: build incrementally on the existing SSH/diagnostics/snippet infrastructure —
no second monitoring stack, no always-on daemon, no separate agent.

## 1. What already exists (do not rebuild)

- **Probe script + parser** — `crates/valkyriessh-core/src/ssh/probe.rs`: one bash
  invocation collects OS/services/docker/listeners/processes, delimited by
  `===OMNYSSH:SECTION===` markers; `ProbeOutput::parse` never fails on malformed
  input. The fleet check executor generalizes exactly this pattern (marker-delimited
  sections, graceful degradation), it does not invent a new protocol.
- **Metric parsers + thresholds** — `ssh/metrics.rs`: `parse_cpu_top`, `parse_ram_free`,
  `parse_cpu_proc_stat`, … plus `threshold_level(_with)` giving Healthy/Warning/Critical
  from a percent. Fleet health states reuse these verbatim; disk/load parsers land in
  the same module with the same shape.
- **Connection machinery** — `ssh/client.rs` (`Host`, `connect_candidates`, per-host
  connect with jump support), `ssh/pool.rs` (`PollManager` already drives bounded
  periodic polling of a host vector and emits `CoreEvent`s). A fleet scan is a
  *bounded, one-shot* poll: same shape, explicit start/stop, no daemon.
- **Diagnostics** — `diagnostics/probes.rs`: staged probes with `DiagnosticReport`,
  including `redacted_text()` for credential-safe display. Fleet drill-down reuses
  the report rendering rather than defining a second output format.
- **Policy precedent** — `check_multi_host_policy` in `ssh/client.rs` (dev/prod/read-only
  separation) is the existing template for "operations need review"; Phase 2 approval
  extends it instead of replacing it.
- **Snippet system** — TUI `app/snippets.rs`, core `config/snippets.rs` (`load_snippets`/
  `save_snippets`): Phase 2 multi-host execution runs *snippets*, so preview/confirm
  UI and history already have a data model to hang on.
- **Secret-free persistence** — the sync allowlist pattern (#205 wave-1) is the rule for
  anything fleet results write to disk: no credentials, no secrets, digests optional.

## 2. Scope ladder (cheapest first)

| Step | Capability | New risk |
|---|---|---|
| F0 — core engine | read-only checks over N hosts, bounded concurrency, per-host timeout, failure isolation, structured results + tests | none new; read-only commands only |
| F1 — TUI matrix | host-group selector, healthy/warning/unreachable matrix, drill-down | UI work on existing ratatui screens |
| F2 — GUI matrix | same in Svelte (desktop + phone layouts per #189) | layout work, no new backend |
| F3 — approved ops | snippet execution with preview→confirm, redaction, run history | the only state-changing surface; gated by #189's approval rules |
| F4 — schedules | optional recurring scans, stored config, manual-run fallback | persistence + lifecycle; tracked, not committed |

F0 is the acceptance-critical core (partial failure, cancellation, timeouts). F1/F2 are
presentational. F3 ships only after F0–F2 prove the result plumbing.

## 3. Phase F0 — core fleet-scan engine (`valkyriessh-core`)

New module `ssh/fleet.rs` (next to `pool.rs`/`probe.rs`):

```
pub struct FleetOptions { max_concurrent: usize, per_host_timeout: Duration }
pub enum HostState { Healthy, Warning, Critical, Unreachable, Cancelled }
pub struct HealthSnapshot { os, uptime, cpu/mem/disk percent, loadavg, runtimes, failed_services }
pub struct HostResult { name, state, snapshot: Option<HealthSnapshot>, error: Option<String> }
pub struct FleetReport { elapsed, results: Vec<HostResult> }   // request order kept
pub async fn run_fleet_scan(hosts: &[Host], opts: &FleetOptions) -> FleetReport
pub async fn run_fleet_scan_with(hosts: &[Host], opts: &FleetOptions, cancel: watch::Receiver<bool>) -> FleetReport
```

- **Checks** (all read-only, one SSH exec each or one combined probe like
  `generate_quick_scan_script`): reachability (connect itself is the check), OS/kernel +
  uptime, CPU/mem via existing parsers, disk pressure (`df` → new parser in metrics.rs),
  load (`/proc/loadavg`), Docker/Podman availability, systemd failed-units count.
  Shipped shape: **one combined probe exec per host**, sections delimited by
  `===VSK:FLEET:<NAME>===` markers (Quick Scan's convention, fleet-namespaced so the
  two probes never collide), parsed into one `HealthSnapshot`. The metric commands are
  the pool's locale-pinned constants, reused verbatim — no second command set.
- **Bounded concurrency**: `FleetOptions { max_concurrent: usize (default 8), per_host_timeout: Duration (default 30s) }`; tokio `Semaphore` + per-host
  `tokio::time::timeout`. A hung host times out; it never blocks the fleet (#189 AC).
- **Failure isolation**: every host task is wrapped so a panic/err yields
  `HostResult { state: Unreachable, error }` — the report always returns for all hosts.
- **Cancellation**: a `tokio::sync::watch<bool>` receiver (no new dependency); flip it and
  queued *or* in-flight hosts report `Cancelled`, never fake results.
- **Health state mapping**: per-check percent → `threshold_level()`; host state =
  worst-of(checks) with Unreachable overriding. Same Healthy/Warning/Critical vocabulary
  as existing metrics UI.
- **Tests** (the #189 acceptance list, core-level): partial failure (1 dead host among
  5 still reports), timeout fires and isolates, cancellation mid-scan, concurrency cap
  respected, target selection honored. Mock SSH layer consistent with existing client
  tests; no live hosts needed.

Non-goals for F0: persistence of results (in-memory only), schedules, anything that
writes to the remote host, AI-assistant integration (explicitly out unless user asks).

## 4. Phase F1/F2 — matrices (tracked sub-issues)

- **TUI**: new screen fed by `FleetReport`; group selector reuses existing config host
  lists; drill-down renders the per-host sections like diagnostics today.
- **GUI**: `tauri-specta` DTO over `FleetReport`; Svelte matrix with desktop table and
  phone card layout (#189: "works on desktop and phone layouts"). Manual run button +
  progress events via the existing `CoreEvent` channel pattern from `PollManager`.

## 5. Phase F3 — approved operations (tracked sub-issue, gated)

- Execute **snippets** across the selected fleet; preview shows exact target list +
  command before anything runs (reuse sync import's preview→confirm UX as precedent).
- Destructive/privileged classification: snippet metadata gains a `risk` tag; risky ones
  get a separate confirmation and can never be auto-run or scheduled.
- Output handling: per-host streamed results, isolated failures, cancellation; history
  persisted through the **allowlist pattern** (no credentials, redacted like
  `DiagnosticReport::redacted_text`).

## 6. Phase F4 — schedules (shipped, #223)

**Lifecycle decision: scan while the app is open only.** No OS-level scheduler
(no cron/launchd round-trip), so nothing runs unattended, no lifecycle plumbing or
stored credentials are involved, and closing the app ends all scheduling. Optional
recurring scans live in app config (`[schedules]`, secret-free by construction — a
schedule entry is label + optional host tag + interval only; the approval-gated
operation path from F3 is unreachable from a schedule by type). Rules: master switch
off by default so old configs stay behaviour-neutral; entries with empty labels or
intervals below the 60 s minimum are dropped with the reason shown in the fleet
screen's schedules popup (`l`); a never-fired entry first runs one interval after
launch, so defining several schedules never produces a startup burst; an in-flight
scan defers due entries instead of overlapping. Manual runs (`r`) always remain
available.

## 7. Acceptance-criteria map (#189)

| Criterion | Where it lands |
|---|---|
| failed/offline host doesn't block fleet | F0 failure isolation + per-host timeout, tested |
| configurable concurrency/timeouts, safe defaults | `FleetOptions` defaults 8 / 30s |
| read-only vs state-changing distinguished | F0 checks are read-only by construction; F3 ops gated by preview→confirm + risk tag |
| desktop and phone layouts | F2 GUI matrix |
| tests: partial failures, cancellation, selection, approval | F0 unit tests now; approval-enforcement tests in F3 sub-issue |