# Enterprise architecture and delivery plan

Status: **proposed architecture — not implemented or approved for production**.
Tracking: [enterprise roadmap #229](https://github.com/mwbreur/ValkyrieSSH/issues/229).

This document turns the enterprise roadmap into an engineering plan. It is intentionally explicit about the boundary between current functionality and proposed capabilities. Do not describe ValkyrieSSH as enterprise-ready until the release gates in this document have been met.

## 1. Product direction

ValkyrieSSH should remain a local-first SSH client and grow an optional enterprise management plane.

| Mode | Intended user | Required services | Account requirement |
|---|---|---|---|
| Community / Personal | Individuals, homelabs and small teams using local configuration | None beyond the SSH targets and optional sync provider | None |
| Enterprise / Team | Organizations that need centrally governed infrastructure access | Customer-operated control plane and its configured dependencies | Organization identity |

The enterprise mode must be opt-in. Existing installations must continue to launch and connect without an account, control-plane reachability or cloud subscription. Do not turn WebDAV config sync into an authorization service: sync distributes user-owned configuration and is not a trusted policy authority.

## 2. Current baseline

The repository already has reusable building blocks:

- Rust core with SSH connection, host-key, identity, tunnel, SFTP and diagnostics functionality.
- Tauri/Svelte desktop UI and a terminal UI.
- Local encrypted credential vault and optional client-side encrypted configuration sync.
- Fleet health scans and approved snippet-based multi-host operations.
- Production/read-only host safeguards and an optional AI assistant with redaction and user approval.

The repository does not yet provide an organization control plane, tenant isolation, SSO, centrally enforced RBAC, centralized policy distribution or an organization-wide audit ledger. These are roadmap items, not current product claims.

## 3. Proposed high-level architecture

Start with a separately deployable, self-hosted control-plane service and a narrow, versioned HTTPS API. Keep the existing SSH engine in the client. A normal managed SSH target should not need a ValkyrieSSH agent installed.
The explicit decisions behind this plan — API boundary and versioning, metadata-only data ownership, identity/device lifecycle, offline fail-closed defaults, storage choice — are recorded in [ADR-001: enterprise control plane](enterprise-control-plane-adr.md). That document is the approval gate for implementation work; review it before starting #231–#236.

**Client responsibilities**
- Local terminal, SSH protocol, host-key verification, SFTP, tunnels and local UI.
- Device key material in the operating-system secure storage where supported.
- Local encrypted vault and offline personal mode.
- Validate signed policy bundles and enforce locally applicable restrictions.
- Send only the minimum metadata required for audit and governance.

**Control-plane responsibilities**
- Organization and team membership, identity-provider integration and device enrollment.
- Authorization decisions, shared resource metadata and policy distribution.
- Audit event ingestion, search, retention, integrity verification and export.
- Credential-provider brokering using short-lived scoped grants; avoid storing raw secrets.
- Administration, health, backup/restore and operational observability.

**Storage**
- PostgreSQL is the recommended first database candidate for transactional organization, policy and audit metadata, subject to the architecture decision and deployment requirements.
- Keep secrets out of ordinary relational records. Prefer references to an external secret provider or narrowly scoped encrypted envelopes when there is a justified need.
- Version every schema migration and define backup, restore, retention and deletion behavior before production.

## 4. Trust boundaries and threat model

Document and test at least these boundaries:

1. Desktop/mobile client ↔ control plane: TLS, device identity, short-lived tokens, request authorization, replay protection and API versioning.
2. Control plane ↔ identity provider: OIDC Authorization Code + PKCE, strict issuer/audience/nonce/state validation and redirect allowlisting.
3. Control plane ↔ database: least-privilege database identity, encrypted transport, migrations and backup protection.
4. Client ↔ external secret provider: scoped short-lived grants, no secret values in logs or telemetry.
5. Client ↔ SSH target: preserve existing host-key verification, key isolation and SSH security behavior.
6. Tenant ↔ tenant: enforce isolation in backend queries and authorization, never only in UI filtering.

Abuse cases to include in the threat model:
- Stolen laptop, stolen refresh token, compromised client and malicious organization administrator.
- Removed employee with an existing session, revoked device or stale cached policy.
- Cross-tenant identifier guessing, IDOR, confused-deputy API calls and privilege escalation.
- Control-plane outage, identity-provider outage, database restore and clock skew.
- Malicious or compromised secret provider, audit export tampering and log injection.
- Fleet operation changed after approval, duplicate retry, partial execution and lost client connectivity.

## 5. Identity and device lifecycle

Implement OIDC first. SAML should follow only when a validated customer requirement exists.

- Authorization Code + PKCE; validate issuer, audience, signature, nonce, state, expiry and allowed redirect URI.
- MFA/passkeys (WebAuthn/FIDO2) with carefully designed recovery.
- SCIM 2.0 provisioning/deprovisioning for users and groups.
- Short-lived access tokens and rotating refresh tokens with reuse detection.
- Device enrollment with a device-bound key pair; store private key material in OS secure storage.
- Administrator-visible device/session inventory and immediate revocation.
- Scoped API tokens with expiry, last-used metadata and revocation.
- Audited break-glass administration with documented recovery and alerting.

Deprovisioning must revoke refresh tokens, API tokens and device grants, and block new sensitive actions within a documented bounded interval. Define how active SSH sessions are handled: immediate termination, grace period or policy-specific behavior.

## 6. Authorization and resource sharing

Use default-deny RBAC with organization, team, project and environment scopes. Folders and tags are navigation aids, not security boundaries.

Suggested built-in roles:
- **Owner:** organization ownership and recovery.
- **Administrator:** users, teams, policy and resource administration.
- **Operator:** connect and perform explicitly permitted operations.
- **Read-only:** view permitted inventory and health data.
- **Auditor:** read audit records and approved exports.
- **Custom:** administrator-defined least-privilege permissions.

Separate permissions for listing a host, viewing metadata, connecting, using a credential, editing a host, managing a credential reference, running a snippet, approving an operation, exporting data and administering policy.

Credential use must not imply permission to reveal or export the underlying secret. Enforce authorization in the trusted backend for every request and again at the point of sensitive action. UI hiding is not access control.

## 7. Policy and credential governance

Policies should be versioned, signed and scoped to organization/team/project/environment. Candidate controls include:

- Minimum SSH algorithms and host-key verification requirements.
- Session idle/maximum duration and device trust requirements.
- Clipboard/OSC52, file-transfer and port-forwarding restrictions.
- Production connection windows, command risk classifications and approval requirements.
- Rules for AI assistant use and data disclosure.
- Exception workflow with reason, approver, expiry and audit event.

Clients may cache policy for offline use, but must have a defined maximum age. Sensitive and state-changing operations must fail closed when policy is stale or unavailable. Read-only access may continue only if the approved policy explicitly permits it. Provide a separately audited break-glass path rather than silently bypassing policy.

Integrate an external secret provider through a provider interface. Start with one provider after the threat model is reviewed. Use workload identity or OS secure storage for provider authentication. Prefer short-lived retrieval grants and avoid putting secret values in config sync, audit events, AI prompts, crash reports or exports.

Support SSH certificate authorities and short-lived certificates as a separate credential track. Define issuance, principal mapping, TTL, renewal, revocation and offline behavior.

## 8. Audit and session governance

Create an append-only event model with actor, organization, device, action, target, result, timestamp, correlation ID and policy version. Cover:
- Login, SSO/MFA events, device enrollment and revocation.
- Host connection/disconnection and host-key trust changes.
- Credential-reference use (never credential contents).
- Host, team, role and policy changes.
- File transfers, tunnels and approved fleet operations.
- Approval, denial, cancellation, retry and per-host execution outcomes.
- Audit search/export and retention changes.

Make the ledger tamper-evident using hash chaining or signed batches, with documented limitations and independent verification. Sensitive administrative actions should not be acknowledged as complete until the corresponding audit event is durably recorded.

Session recording is not required for the first enterprise release. If introduced later, it must be separately opt-in, visible to users, legally reviewed, redacted, access-controlled and retention-governed. Never silently record terminal contents.

## 9. Fleet Operations Center

Build on the existing fleet health and approved snippet foundations rather than introducing a second monitoring stack or remote agent.

- Inventory overview, environment filters, saved scopes and per-host detail.
- Staged execution: canary, bounded batches, then remainder.
- Approval binds to an immutable digest of command, parameters, exact targets, policy version and expiry.
- Requester/reviewer separation and optional dual approval for privileged production changes.
- Maintenance windows, change-ticket reference and execution notes.
- Per-host completed/failed/cancelled/unknown outcomes.
- Safe retry classification; never blindly repeat a non-idempotent operation.
- Canary health checks, halt-on-failure and post-run verification.
- Exportable operational report with secret-safe output.

Approval must be revalidated by the trusted backend immediately before execution. Any change to command, parameters, target list or relevant policy invalidates the approval.

## 10. GUI and information architecture

Keep the existing host dashboard and terminal workflows familiar. Add enterprise surfaces progressively:

1. Overview — fleet health, alerts and recently changed resources.
2. Hosts — inventory, ownership, environment and effective-access indicators.
3. Workspaces — terminal sessions and saved layouts.
4. Fleet Operations — staged actions, approvals and run history.
5. Files — SFTP and transfer queue.
6. Credentials — vault and external secret references.
7. Automation — snippets and runbooks.
8. Security — policies, devices, sessions and audit search.
9. Administration — organizations, teams, users, identity and integrations.

Required UX quality gates: responsive desktop/mobile layouts, keyboard navigation, accessible labels/focus states, consistent empty/loading/error states, clear permission explanations, safe destructive-action confirmation and no silent changes to personal-mode workflows.

## 11. Deployment and enterprise operations

The control plane needs a production deployment story, not just a development server:

- Reproducible container image and documented minimal topology.
- TLS, secret injection, hardened defaults and least-privilege runtime.
- Database migrations with forward recovery; tested backup and restore.
- Explicit RPO/RTO, retention and data residency options.
- Readiness/liveness, metrics, tracing and structured redacted logs.
- Rate limits, quotas, health alerts and capacity guidance.
- Upgrade, rollback, incident-response and data-deletion runbooks.
- SBOM, build provenance, checksums and signed release artifacts where supported.
- Vulnerability disclosure, supported versions and security response process.

## 12. Delivery sequence and dependencies

| Phase | Deliverable | Tracking |
|---|---|---|
| P0 | Fix current fleet security findings, make snippet risk classification usable in both editors, and approve architecture/threat model | [#237](https://github.com/mwbreur/ValkyrieSSH/issues/237), [#242](https://github.com/mwbreur/ValkyrieSSH/issues/242), [#230](https://github.com/mwbreur/ValkyrieSSH/issues/230) |
| P1 | Identity, device lifecycle, organization and RBAC | [#231](https://github.com/mwbreur/ValkyrieSSH/issues/231), [#232](https://github.com/mwbreur/ValkyrieSSH/issues/232) |
| P2 | Audit ledger, policy distribution and secret-provider interface | [#233](https://github.com/mwbreur/ValkyrieSSH/issues/233), [#234](https://github.com/mwbreur/ValkyrieSSH/issues/234) |
| P3 | Fleet Operations Center and staged rollouts | [#235](https://github.com/mwbreur/ValkyrieSSH/issues/235) |
| Cross-cutting | Deployment, restore, observability and supply-chain assurance | [#236](https://github.com/mwbreur/ValkyrieSSH/issues/236) |
| Cross-cutting | GUI information architecture, accessibility and responsive UX | [#240](https://github.com/mwbreur/ValkyrieSSH/issues/240) |

Do not start a parallel implementation of identity, policy or RBAC until #230 settles the trust model and API/data ownership. #236 should progress alongside the control-plane implementation.

## 13. Enterprise release gates

Do not market a release as enterprise-ready until all applicable gates pass:

- [ ] Threat model and architecture decision reviewed and approved.
- [ ] Tenant isolation and authorization matrix tests pass.
- [ ] OIDC, MFA recovery, SCIM deprovisioning and device revocation tested.
- [ ] Stale policy and control-plane outage behavior verified.
- [ ] No secret leakage in logs, audit, exports, telemetry or crash reports.
- [ ] Audit integrity independently verified; audit access itself is audited.
- [ ] Fleet approvals bind to exact operation digest and target scope.
- [ ] Backup/restore and upgrade/rollback drills completed.
- [ ] Desktop and mobile support claims match actual device-level tests.
- [ ] SBOM, provenance and release verification are published.
- [ ] Admin, operator, user and incident-response documentation is complete.

## 14. Explicit non-goals

- No rewrite of the existing SSH engine.
- No mandatory cloud account or telemetry for personal users.
- No always-on target-host agent for baseline SSH management.
- No plaintext private-key/password storage in the control plane.
- No frontend-only authorization.
- No silent session recording or unreviewed AI execution.
- No claim of regulatory certification without an actual independent assessment.

## Related tracking

- [ADR-001: control-plane decisions](enterprise-control-plane-adr.md) — proposed, awaiting maintainer review (#230 deliverable)
- [GUI information-architecture spec](gui-information-architecture.md) — IA mapping and gating rules (#240 deliverable)
- [Enterprise roadmap #229](https://github.com/mwbreur/ValkyrieSSH/issues/229)
- [Architecture and threat model #230](https://github.com/mwbreur/ValkyrieSSH/issues/230)
- [Identity #231](https://github.com/mwbreur/ValkyrieSSH/issues/231)
- [RBAC #232](https://github.com/mwbreur/ValkyrieSSH/issues/232)
- [Audit #233](https://github.com/mwbreur/ValkyrieSSH/issues/233)
- [Policy and secrets #234](https://github.com/mwbreur/ValkyrieSSH/issues/234)
- [Fleet Operations Center #235](https://github.com/mwbreur/ValkyrieSSH/issues/235)
- [Deployment assurance #236](https://github.com/mwbreur/ValkyrieSSH/issues/236)
- [Enterprise GUI experience #240](https://github.com/mwbreur/ValkyrieSSH/issues/240)
- [Fleet history security fixes #237](https://github.com/mwbreur/ValkyrieSSH/issues/237)
- [Snippet risk classification UX #242](https://github.com/mwbreur/ValkyrieSSH/issues/242)
