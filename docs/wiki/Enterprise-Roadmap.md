# Enterprise roadmap

> **Status: planned, not currently available.** The enterprise control plane, SSO, team RBAC, central audit and central policy management are proposed work. They must not be confused with the existing local vault, encrypted config sync or local fleet features.

ValkyrieSSH is being developed with two intended modes:

- **Community / Personal:** local-first SSH client and TUI. No mandatory account, server, telemetry or cloud dependency.
- **Enterprise / Team:** optional self-hosted management service for organizations that need identity, access governance, policy and fleet operations.

## What enterprise is intended to add

### Identity and teams
- OIDC single sign-on, MFA and passkeys.
- Optional SAML after OIDC is stable.
- SCIM provisioning and deprovisioning.
- Device and session inventory, revocation and scoped API tokens.

### Access control
- Organization, team, project and environment scopes.
- Owner, Administrator, Operator, Read-only and Auditor roles.
- Custom roles and host/folder/snippet-level grants.
- Separate permission to connect, use a credential, manage a credential and approve operations.

### Security and governance
- Centrally managed, signed and versioned policies.
- SSH certificate authority and short-lived credentials.
- External secret-provider integrations.
- Searchable, tamper-evident audit records.
- SIEM/webhook export and retention controls.
- Stale-policy and offline fail-closed behavior for sensitive operations.

### Fleet operations
- Fleet-wide overview and saved scopes.
- Canary and staged multi-host execution.
- Change approvals and maintenance windows.
- Per-host results, cancellation and safe retry.
- Runbooks and post-operation health verification.

### Enterprise operations
- Self-hosted deployment and upgrade guide.
- Database backup and restore procedures.
- Health checks, metrics and redacted logs.
- SBOM, build provenance and signed artifacts where supported.
- Security response and supported-version policy.

## What exists today

The existing application already provides SSH, terminal workspaces, SFTP, local encrypted vault, optional client-side encrypted configuration sync, metrics, diagnostics, fleet health scans and approved snippet-based fleet operations.

These are valuable foundations, but they do not constitute centralized enterprise identity or authorization. In particular:

- WebDAV configuration sync is not an organization control plane.
- Local vault encryption is not shared team credential governance.
- Local fleet approval is not multi-user separation of duties.
- A production host label is not a centrally enforced policy.
- Local operation history is not an organization-wide audit ledger.

## Implementation order

| Priority | Work | Issue |
|---|---|---|
| P0 | Fix fleet history security and retention defects | [#237](https://github.com/mwbreur/ValkyrieSSH/issues/237) |
| P0 | Architecture decision, trust boundaries and threat model | [#230](https://github.com/mwbreur/ValkyrieSSH/issues/230) |
| P1 | OIDC, MFA/passkeys, SCIM and device lifecycle | [#231](https://github.com/mwbreur/ValkyrieSSH/issues/231) |
| P1 | Team and resource-level RBAC | [#232](https://github.com/mwbreur/ValkyrieSSH/issues/232) |
| P2 | Tamper-evident audit and session governance | [#233](https://github.com/mwbreur/ValkyrieSSH/issues/233) |
| P2 | Central policies, SSH CA and secret providers | [#234](https://github.com/mwbreur/ValkyrieSSH/issues/234) |
| P3 | Fleet Operations Center and staged rollouts | [#235](https://github.com/mwbreur/ValkyrieSSH/issues/235) |
| Cross-cutting | Deployment, backup/restore and supply-chain assurance | [#236](https://github.com/mwbreur/ValkyrieSSH/issues/236) |
| Cross-cutting | Enterprise GUI navigation, accessibility and responsive UX | [#240](https://github.com/mwbreur/ValkyrieSSH/issues/240) |

## Product principles

1. Preserve the current personal experience and configuration compatibility.
2. Default-deny authorization and enforce it in the trusted backend.
3. Never store plaintext credentials or private keys in the control plane.
4. Require explicit approvals for state-changing fleet actions.
5. Fail closed for sensitive operations when required policy is stale or unavailable.
6. Keep target-host agents out of the baseline design.
7. Do not claim enterprise readiness until tests, deployment procedures and release evidence exist.

## Full engineering plan

See [Enterprise architecture and delivery plan](../design/enterprise-architecture.md) for proposed components, trust boundaries, threat cases, data ownership, offline behavior, API/security requirements, UI structure and release gates.
The specific decisions this plan waits on are recorded in [ADR-001: enterprise control plane](../design/enterprise-control-plane-adr.md) (proposed, awaiting review), and the desktop application's information architecture is specified in [the GUI IA spec](../design/gui-information-architecture.md). Both are engineering records awaiting maintainer approval, not shipped capabilities.

## Status and contribution

The roadmap is tracked in [issue #229](https://github.com/mwbreur/ValkyrieSSH/issues/229). Feature tickets and dependencies are linked from that issue. Proposed architecture is not a promise of implementation; decisions must be reviewed before code is written.
