# ADR-001: Optional self-hosted enterprise control plane

Status: **Proposed — awaiting maintainer review.** No implementation of identity, RBAC, policy distribution or audit starts until this decision is approved (gate stated in [#230](https://github.com/mwbreur/ValkyrieSSH/issues/230) and honored by [#231](https://github.com/mwbreur/ValkyrieSSH/issues/231)–[#236](https://github.com/mwbreur/ValkyrieSSH/issues/236)).

Date: 2026-12-19 · Deciders: project maintainer (pending) · Consulting: [enterprise roadmap #229](https://github.com/mwbreur/ValkyrieSSH/issues/229), [architecture and delivery plan](enterprise-architecture.md)

This ADR records the *decisions* the delivery plan leaves open. Where the plan describes candidate capabilities, this document picks one and states why, so downstream issues have something to implement against and reviewers have something to approve or reject.

## 1. Decision summary

| # | Decision | One-line rationale |
|---|---|---|
| D1 | Two modes stay distinct: community/personal (local-first, no account) and enterprise/team (optional self-hosted control plane). | The product's core value is the offline personal experience; enterprise is additive, never a toll gate. |
| D2 | Control plane = separately deployable service with a narrow, versioned HTTPS JSON API (`/api/v1`). SSH engine stays in the client; **no agent on managed hosts**. | Reuses the existing Rust SSH/vault/fleet machinery; a host agent would multiply the attack surface across every target. |
| D3 | **Data ownership: metadata-only in v1.** The control plane stores resource *metadata* and credential *references*; it never stores private keys or passwords. Server-side encrypted credential envelopes are deferred until an external secret-provider integration (#234) makes them necessary. | A metadata-only plane has nothing valuable to leak; the client vault remains the only secret store, consistent with existing sync crypto discipline. |
| D4 | Entity ownership is fixed per table (§4): organizations own data; every write goes through the API's authorization layer; audit events are append-only. | "Who may write this row" must be answerable for every entity before code exists. |
| D5 | Identity = OIDC Authorization Code + PKCE against an external IdP; device enrollment binds a device key pair stored in OS secure storage; short-lived access tokens + rotating refresh tokens with reuse detection. | Standard, auditable, and it keeps the control plane out of the password-business; matches #231's scope. |
| D6 | Authorization = default-deny RBAC enforced **in the backend on every request** and re-checked at the point of sensitive action. UI hiding is never access control. | A compromised or modified client must not be able to unlock actions. |
| D7 | Policy bundles are versioned and signed; clients cache them with a **maximum age (default 24 h, hard cap 7 days)**; privileged/destructive actions fail closed when the bundle is stale or unavailable; break-glass exists, is time-boxed, audited and alerting. | Offline usability without silent safety erosion: reads may continue only if the signed policy says so. |
| D8 | Audit ledger = append-only, hash-chained events with actor/org/device/action/target/result/correlation-ID/policy-version; audit access itself is audited. | Tamper-evidence must be structural, not a database permission. |
| D9 | Storage = PostgreSQL (first supported database), versioned forward-only migrations (expand → migrate → contract), WAL-archived backups targeting **RPO ≤ 5 min / RTO ≤ 1 h** on a single node; HA is deferred until multi-node demand exists, and outage *semantics* (§7) are specified now instead. | Row-level security gives real tenant isolation; defining fail-closed client behavior matters more for safety than uptime theater in v1. |
| D10 | API hardening baseline: TLS everywhere, per-token/per-device rate limits (defaults 60 read / 10 write requests per minute), URL major-version versioning with additive-only changes inside a version. | Bounded abuse and no silent client breakage. |

## 2. Context and drivers

ValkyrieSSH today is a local-first desktop/TUI SSH workstation: local config, local encrypted vault, optional client-side encrypted WebDAV sync (a dumb rendezvous point, not an authority — see [cloud-sync design](cloud-sync.md)), fleet health scans and approved snippet operations. Teams asking for shared identity, central policy and organization audit cannot be served by extending config sync or adding a login overlay: there is no trusted authority to delegate to. The drivers are: (a) preserve the offline personal mode absolutely, (b) reuse rather than rebuild the SSH/vault/fleet components, (c) make every enterprise safety property testable before any release claims it.

## 3. Architecture and API boundary

```mermaid
flowchart LR
    subgraph client["Client (desktop / TUI / mobile)"]
        UI["UI + local state"]
        VAULT["Local encrypted vault<br/>(only secret store)"]
        SSH["SSH engine (russh)"]
    end
    subgraph org["Organization infrastructure"]
        CP["Control plane<br/>HTTPS /api/v1"]
        DB[("PostgreSQL<br/>metadata only")]
        SP["External secret provider<br/>(optional, scoped grants)"]
    end
    IDP["Identity provider<br/>OIDC + PKCE"]
    subgraph targets["Managed SSH targets (no agent installed)"]
        H1["host a"]
        H2["host b"]
    end

    UI -->|"TLS, device key, short-lived tokens"| CP
    UI -->|"browser OIDC flow"| IDP
    CP <-->|"OIDC validation, JWKS"| IDP
    CP --> DB
    CP -.->|"signed policy bundles (pull)"| UI
    UI -->|"scoped retrieval grants"| SP
    VAULT -.->|"reference resolution stays local"| UI
    SSH -->|"normal SSH/TLS as today"| H1
    SSH --> H2
    UI -.->|"minimum metadata for audit/governance"| CP
```

Trust boundaries are the six listed in [the delivery plan §4](enterprise-architecture.md); this ADR adds their enforcement points: boundary 1 (client↔plane) terminates at the API's authorization middleware, boundary 6 (tenant↔tenant) is enforced by PostgreSQL row-level security plus scoped query builders — never by UI filtering.

**API surface v0** (groups, not final routes — implementation may refine within these boundaries):

| Group | Endpoints (indicative) | Notes |
|---|---|---|
| Auth | `POST /auth/oidc/start`, `/auth/oidc/callback`, `/auth/refresh`, `/auth/logout` | PKCE required; refresh rotation with reuse detection (§5). |
| Me & devices | `GET /me`, `GET/POST /devices`, `DELETE /devices/{id}` (admin) | Enrollment binds a device public key; revocation is immediate for new actions. |
| Org & teams | `GET/POST/PATCH /org`, `/teams`, `/members` | Admin-scoped writes; every mutation emits an audit event. |
| Resources | `GET /hosts`, `GET /groups`, metadata PATCH (scoped) | Host *metadata* only — no secrets, no key material. Effective-access fields are computed server-side. |
| Credential grants | `POST /credential-grants`, `GET /secret-providers` | Grants are short-lived, scoped, and reference external providers or the client vault; the plane never holds secret values (D3). |
| Policy | `GET /policy/active`, `GET /policy/bundle?scope=&since=` | Signed bundles; `since` enables cheap refresh checks (§7). |
| Audit | `POST /audit/events`, `GET /audit/search`, `POST /audit/export` | Client sends minimum metadata; export itself is audited (#233). |
| Operations | `POST /ops/previews`, `POST /ops/{id}/approvals`, `POST /ops/{id}/execute`, `GET /ops/{id}` | Execute re-validates the immutable approval digest (§9). |

Versioning: breaking changes require `/api/v2` with a documented deprecation window; clients pin a minimum supported version and degrade (not crash) when the plane is newer or older.

## 4. Data ownership

| Entity | Writer | Readers | Storage class | Never contains |
|---|---|---|---|---|
| Organization, teams, members | Org admins via API | Members per scope | PostgreSQL rows | IdP passwords/tokens |
| User profile | Identity provider (via OIDC claims) + admin corrections | Own org, per RBAC | PostgreSQL rows | Secrets of any kind |
| Device enrollment | Owning user (enroll flow); admins revoke | Owner, org admins (inventory) | Public key + metadata | Private key material (stays in OS secure storage) |
| Host resource metadata | Resource admins; import/sync flows | Per RBAC scope | PostgreSQL rows | Private keys, passwords, session data |
| Credential reference | Resource admins (create/link) | Grant holders only, per use-policy | Pointer: provider URI + client-vault host reference | Secret values, decrypted material |
| Policy bundle | Policy admins; signed at publish | All clients in scope (signed pull) | PostgreSQL rows + signature | Nothing sensitive; bundles are public within tenant |
| Audit event | Control plane only (append via internal path); clients submit *claims* that the plane normalizes | Auditor role, export workflows | Append-only, hash-chained | Credential contents, raw terminal output |
| Fleet operation record | Requester (preview), reviewer (approval), executor (results) | Scope + auditor | PostgreSQL rows with immutable digest | Secrets; command output beyond redacted caps already used locally |

**Encrypted-envelope deferral (D3 detail):** server-side envelopes (client-public-key sealed blobs stored by the plane) become acceptable only when (a) an external provider integration ships behind a reviewed threat model, and (b) the envelope format reuses the audited `VSC1` crypto helpers from the vault/sync path rather than new code. Until then: references only. Plaintext private-key/password storage in the control plane is prohibited outright (plan §14).

## 5. Identity, devices and key lifecycle

- OIDC Authorization Code + PKCE; strict issuer/audience/nonce/state/signature/expiry validation; redirect URIs allowlisted per client platform. SAML only after OIDC is stable and a validated customer requirement exists (#231).
- MFA/passkeys (WebAuthn/FIDO2) with a documented, audited recovery path; TOTP as optional recovery, never as the only second factor for admins.
- Device enrollment: device generates a key pair; private half stays in OS secure storage (Keystore/Keychain/DPAPI where supported); the plane stores the public half + attestation metadata where available.
- **Rotation/revocation:** refresh tokens rotate on every use; reuse of a rotated token revokes the whole token family and emits an audit event + alert. Device grants are revoked immediately for new sensitive actions. API tokens carry expiry, last-used metadata and explicit revocation. SSH key rotation stays a client-side/vault concern — the plane tracks credential-reference *versions*, never key material.
- **Break-glass:** a local administrator account exists for IdP-outage recovery; its use is time-boxed, alerted, fully audited and requires post-hoc review. SCIM deprovisioning (#231) must revoke refresh tokens, API tokens and device grants within a bounded interval.

## 6. Authorization model

Default-deny RBAC with organization → team → project → environment scopes (built-in roles Owner/Administrator/Operator/Read-only/Auditor + custom roles, per plan §6). Two enforcement points for every sensitive action: (1) the API authorization layer on the request, (2) re-validation at execution time (e.g., operation execute re-checks role, policy version and approval digest). Folders and tags remain navigation aids, never security boundaries. Credential *use* is a separate grant from credential *administration*; using a credential never implies permission to reveal or export it.

## 7. Policy distribution and offline semantics

Clients pull signed policy bundles (`since`-based refresh) and cache them locally. Recommended defaults (tunable per organization *by the policy itself*, never by client config alone):

| Action class | Bundle fresh (≤ max age) | Bundle stale (> max age, ≤ hard cap) | Unavailable / unverifiable |
|---|---|---|---|
| Read-only inventory & health views | Allowed | Allowed **only if the signed policy explicitly permits stale reads** | Deny (show last-known data as stale) |
| Connect + interactive session (non-production) | Allowed | Denied — re-authenticate or refresh | Denied |
| Read-only snippets / diagnostics | Allowed | Denied | Denied |
| Privileged or destructive operations, approvals | Allowed (with current policy version bound into the approval) | **Fail closed** | **Fail closed** |
| Credential-grant retrieval from external provider | Per grant TTL + policy | Denied | Denied |
| Administrative changes | Allowed for admins with fresh bundle | Denied | Denied |

- Max age default **24 h**; hard cap **7 days** — beyond the cap everything fails closed except break-glass.
- A stale or missing bundle can never be silently bypassed: the client shows *why* an action is blocked and offers the audited break-glass path (time-boxed, alerted, logged).
- Policy version is bound into operation approvals (§9) so a policy change invalidates pending approvals by construction.

```mermaid
flowchart TD
    A["Sensitive action requested"] --> B{"Cached signed bundle<br/>valid and ≤ max age?"}
    B -- yes --> C["Proceed; bind policy version<br/>into approval/audit record"]
    B -- "stale (> max age)" --> D{"Signed policy permits<br/>stale reads for this class?"}
    D -- yes --> E["Proceed read-only;<br/>mark stale in audit event"]
    D -- no --> F["Fail closed:<br/>explain, offer refresh or break-glass"]
    B -- "unavailable/unverifiable" --> F
    F --> G{"Break-glass used?"}
    G -- yes --> H["Time-boxed admin session;<br/>alert + audit event;<br/>post-hoc review required"]
```

## 8. Audit ledger

Append-only events: actor, organization, device, action, target, result, timestamp, correlation ID, policy version (plan §8 coverage list unchanged). Tamper-evidence: per-organization hash chain (each event includes the previous event's digest) with periodic signed batch anchors; verification is independently runnable and documented with its limitations. Sensitive administrative actions are not acknowledged complete until the audit event is durably recorded. Audit *search and export* are themselves audited events. Session recording remains out of scope for the first enterprise release (plan §8).

## 9. Fleet operations binding

The shipped local foundations (F0–F4: health scans, GUI matrix, preview→confirm approvals, schedules — [#189](https://github.com/mwbreur/ValkyrieSSH/issues/189), #221–#223) stay as they are; the enterprise layer (#235) adds separation of duties on top without duplicating them. Approval binds an immutable digest of {exact command, parameters, exact target list, policy version, expiry}. `POST /ops/{id}/execute` re-validates role, approval, digest and current policy **immediately before** any byte is sent; any change invalidates the approval. Retry classification refuses blind repeats of non-idempotent operations (plan §9).

## 10. Storage evaluation and operations

- **Why PostgreSQL:** row-level security for tenant isolation (D6 enforcement at the data layer), transactional integrity for the audit chain, mature backup/PITR tooling, and it is the reference target for #236's deployment story. SQLite is acceptable only for single-user development of the plane; MySQL lacks the row-security ergonomics we want for boundary 6.
- **Migrations:** versioned SQL files, expand → migrate → contract; forward-only fixes in production (a bad migration is recovered by restore + re-deploy, never by down-migrations on live data). Every release states its migration status.
- **Backup/restore:** nightly base backup + continuous WAL archiving → **RPO ≤ 5 min**; single-node target **RTO ≤ 1 h**; restore drills are a release gate (plan §13), not a hope.
- **HA deferred:** v1 ships one well-documented node; horizontal scaling boundaries and HA guidance land with #236 when there is demand. What matters for safety *now* is the outage semantics in §7 — clients fail closed, so an outage degrades availability, never safety.
- **Data residency & egress:** deployment choice (self-hosted = customer's data center); no telemetry egress by default; structured logs redact hostnames/secret-shaped fields by default (#236).

## 11. Abuse-case matrix

Required cases from #230 plus the plan's extras; each row names where it will be *verified* (release gates in plan §13, child-issue tests).

| Abuse case | Primary mitigation | Verification hook |
|---|---|---|
| Compromised client (modified binary/UI) | Backend enforces D6 on every request; sensitive actions re-validated at execution; client sends minimum metadata only | Tenant-isolation + authorization matrix tests (#232); ops execute re-validation test (#235) |
| Stolen device (laptop/phone with enrolled grant) | Device-bound key in OS secure storage; remote revocation blocks new sensitive actions immediately; refresh-token family revocation on reuse detection | Device/session revocation tests (#231) |
| Malicious tenant admin | Separation: audit access is audited; break-glass time-boxed + alerted; no plaintext secrets exist for an admin to exfiltrate (D3); exports are scoped and logged | Audit-of-audit test (#233); gate "audit access itself is audited" |
| Stale cached policy | §7 table: privileged actions fail closed past max age; hard cap 7 days; no silent bypass | Stale-policy behavior verified (plan §13 gate) |
| Revoked user (deprovisioned employee) | SCIM deprovisioning revokes tokens/device grants in bounded interval; active-session handling per §5 open question Q3 | Deprovisioning tests (#231) |
| **Sync conflict** (config sync vs central state) | Sync is never an authority: enterprise resources/policy do not flow through WebDAV sync; local edits to managed-host metadata are rejected by the API (server-owned fields), and a stale locally-cached bundle that conflicts with the signed server version resolves server-wins — unverifiable bundles fail closed (§7) | Sync allowlist tests already exist (#205); enterprise-mode sync interaction test lands with #234 |
| Control-plane outage | Clients fail closed per §7; break-glass covers IdP/plane outage for admins; last-known data shown as stale, never as current | Outage-behavior verification (plan §13 gate) |
| Cross-tenant IDOR / identifier guessing | Row-level security + scoped query builders; opaque IDs; authorization middleware never trusts client-supplied scope params | Isolation tests (#232) |
| Compromised external secret provider | Scoped short-lived grants; no secret values in logs/telemetry/audit/AI prompts; provider failure fails closed for grants | Provider threat review before first integration (#234) |
| Audit tampering / log injection | Hash chain + signed anchors; append-only writes; redaction and structured encoding of all ingested fields | Independent verification tooling (#233) |
| Fleet operation changed after approval | Immutable digest binding (§9); execute re-validates digest, targets and policy version | Ops digest tests (#235); already-disciplined local approvals (#222, #237/#238 hardening) |

## 12. Community/enterprise boundary and migration story

- **Boundary:** enterprise navigation and controls appear only when a control plane is configured *and* the user has permission (see the [GUI information-architecture spec](gui-information-architecture.md) for the rendering rule). Community mode has no login, no telemetry, no server dependency, and every community feature keeps working offline indefinitely.
- **Enabling:** add an `[enterprise]` config block (plane URL + organization id) → browser OIDC flow → device enrollment → enterprise surfaces appear. Nothing is removed; local vault and sync keep working side by side.
- **Disabling/migrating away:** export audit records and policy data first (documented procedure), remove the config block — the client returns to personal mode with local state untouched. No community capability is ever hostage to the plane, and no enterprise capability degrades the offline experience.

## 13. Consequences

**Positive:** one auditable decision record unblocks #231–#236 with fixed boundaries; metadata-only v1 means the highest-value breach scenario (secret store compromise) does not exist server-side; fail-closed defaults make outages a availability event, not a safety event; GUI work (#240) has a gating rule to implement against.
**Costs:** a second deployable artifact to build, secure, test and document (loaded on #236); the review burden of this ADR itself; deferring envelopes/HA means two future decisions will revisit D3/D9 with real demand data.
**Risks if approved as written:** scope creep is contained by the plan §13 release gates and the §14 non-goals; the main residual risk is implementing UI-before-API (forbidden: D6 enforcement points land first).

## 14. Open questions for the reviewer

- **Q1 — reference IdP** for #231 integration testing: recommendation Keycloak or Authelia (self-hosted, OIDC-complete); decision needed before identity work starts.
- **Q2 — first secret provider** for #234: to be chosen after the provider threat review; the interface is provider-agnostic by design (§4 deferral criteria).
- **Q3 — active SSH sessions at deprovisioning:** options are (a) immediate termination, (b) bounded grace ≤ policy idle timeout with alert and forced re-auth on next action. Recommendation: (b), because abrupt kills during production work are themselves an incident; the grace bound is policy-settable and audited either way.

## 15. What approval unblocks

On maintainer approval of this ADR, the delivery sequence in [plan §12](enterprise-architecture.md) starts: #231 (identity) → #232 (RBAC) → #233/#234 (audit, policy/secrets) → #235 (Operations Center), with #236 and #240 progressing alongside. Until then those issues stay parked by their own dependency statements — this document is the P0 deliverable they wait on.