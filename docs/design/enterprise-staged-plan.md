# Enterprise control plane — staged implementation plan (#333)

Design-first artifact: turns [ADR-001](enterprise-control-plane-adr.md) and
[wiki/Enterprise-Roadmap.md](../docs/wiki/Enterprise-Roadmap.md) into independently deliverable
milestones. **No implementation is claimed; everything below is planned.** Local-first mode
stays fully functional with no server present at every stage.

## Boundary definition

| Surface | Community/Personal (always) | Optional Enterprise (additive) |
|---|---|---|
| SSH/SFTP/fleet | Full local feature set, no login required | Same features; org policy can *restrict*, never remove local capability |
| Identity | Local profiles | OIDC/SSO + device lifecycle (#231) layered on top |
| Secrets | Local vault (source of truth) | External providers optional; vault remains recovery path |
| Audit | Local redacted fleet history | Central tamper-evident ledger (#233); local history is explicitly not the org audit trail |
| Policy | None | Signed bundles, expiry, offline **fail-closed** (#234) |

Rule: enterprise components degrade to "feature off", never to "app broken". UI hiding is never
the enforcement point — every denial decision is a server-side (core-side) check with its own tests.

## Threat model & data ownership (summary of ADR-001 abuse cases)

- Server holds metadata + policy, never plaintext secrets; credential providers keep ownership.
- Tamper-evidence: hash-chained audit entries; verification failures surface, not silent-accept.
- Failure modes enumerated in ADR-001; offline behavior is deny-by-default for governed ops.

## Milestones (each independently deliverable, measurable)

| Milestone | Scope | Acceptance measure |
|---|---|---|
| **E0 — ADR resolution** | Review/resolve open questions in ADR-001 before any code | Decision record updated; this plan re-approved |
| **E1 — Identity & device lifecycle** | OIDC login, device inventory, revocation (#231) | Server-side authz test suite green; local mode untouched (regression e2e unchanged) |
| **E2 — RBAC & boundaries** | Team/project/host scoping, default-deny enforcement points (#232) | Denial-path tests per boundary; UI-only hiding rejected in review |
| **E3 — Audit ledger** | Hash-chained central audit + retention/privacy controls (#233) | Tamper test: mutated entry fails verification |
| **E4 — Policy & approvals** | Signed bundles, expiry, offline fail-closed; approval workflow for high-impact fleet ops (#234) | Expired/replayed bundle refused by core-side check with tests |
| **E5 — Ops readiness** | Deployment, backup/restore, upgrade/rollback runbook | Restore drill recorded (matrix-style evidence, like Android qualification) |

Migration/backup/restore and offline behavior are specified per milestone, not deferred to "later".

## Relationship to shipped code

The matrix rows for OIDC/RBAC/audit/SIEM stay **planned** ([capability-matrix.md](../capability-matrix.md));
local analogs that exist today (preview-then-confirm fleet ops, redacted local history) are cited
as *local-only*, not as enterprise precursors.
