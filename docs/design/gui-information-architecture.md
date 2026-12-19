# GUI information architecture — specification and current-state audit

Tracking: [#240](https://github.com/mwbreur/ValkyrieSSH/issues/240) (cross-cutting, enterprise roadmap [#229](https://github.com/mwbreur/ValkyrieSSH/issues/229)). Decisions this spec implements: [ADR-001 §12](enterprise-control-plane-adr.md) (mode boundary), [delivery plan §10](enterprise-architecture.md) (nine-section IA).

Status: **specification — defines the target IA, audits what ships today, and gates future surfaces.** It deliberately proposes no placeholder screens.

## 1. Ground rules

1. **No placeholder screens.** Enterprise-only navigation and controls appear only when a control plane is configured *and* the signed-in user has permission for them (entitlements come from the plane, never from client-side flags). Community mode never shows enterprise chrome, login prompts or telemetry.
2. **Preserve existing workflows.** Host dashboard, terminal, SFTP and TUI flows keep their current behavior; new IA sections are re-organsations of what exists plus gated additions — not replacements that move familiar actions.
3. **TUI parity is a checkpoint, not a mirror.** Where the TUI already has a surface (fleet matrix, approved ops, schedules), the GUI spec states whether parity ships now or is gated; nothing disappears from either app.
4. Every new surface must extend the existing test gates: `svelte-check` + vitest in CI, plus the manual/a11y checklist in §5.

## 2. Current baseline (what ships today)

Evidence from `crates/valkyriessh-gui/ui/src/lib`:

- **Screens:** `Dashboard`, `TerminalView` (+ `TerminalFind`), `FleetMatrix`, `SftpView`/`SftpPane`/`FileEditor`/`SftpSyncModal`, `Snippets`/`SnippetEditor`/`SnippetRunner`/`SnippetResults`, `Assistant`, `Settings`, `HostEditor`, and prompt modals (`VaultPrompt`, `HostKeyPrompt`, `PassphrasePrompt`, `PasswordPrompt`, `KeySetup*`, `PuttyImportModal`, `ContainerManagerModal`, `SystemdManagerModal`, `MetricHistoryModal`, `ConnectionDiagnosticsModal`).
- **Command palette:** `stores/palette.ts` (`paletteItems`) — keyboard-first navigation exists.
- **Split-pane workspaces:** `stores/workspaceLayout.ts` — single / side-by-side / stacked / 2×2 grid, resizable ratio, focus pane; broadcast input off by default and never persisted as enabled; layout persisted per machine (`settings.json`). `stores/navigation.ts` composes session spawn/close so sidebar, split panes and active entity stay in step (close confirmation per #141).
- **Fleet health matrix:** shipped for GUI with dedicated desktop *and phone* layouts (#221), driven over Tauri IPC by the same scan engine as the TUI.
- **Approved operations** are TUI-only today (#222 preview→confirm, double-confirm for Destructive/Privileged snippets with editable risk classification #242); schedules are TUI-only (#223).
- **Accessibility substrate:** 161 `aria-*` attributes across `lib/`; i18n dictionaries (`dicts/en.ts`, `dicts/zh-CN.ts`) — new surfaces must extend both.
- **Store/component tests:** `fleet.test.ts`, `cardDrag.test.ts`, `serverCard.test.ts`, `hostForm.test.ts`, `snippetForm.test.ts`, terminal input/find/OSC52/reconnect tests — the pattern new surfaces follow.

## 3. Target IA — section mapping and status

| # | Proposed section (#240) | Status today | Existing components | Gap → tracking |
|---|---|---|---|---|
| 1 | **Overview** — fleet health, alerts, recent activity, quick actions | Partial | `Dashboard` (host cards, drag-reorder), `FleetMatrix` as the health surface | Alerts/recent-activity need plane data → gated with #233; community-local "recent activity" is a candidate polish item |
| 2 | **Hosts** — searchable inventory, groups, tags, environments, ownership, effective-access state | Shipped (community) | `Dashboard` + `HostEditor`; config/`~/.ssh/config` import (#183) | Environments/ownership/effective-access are server-computed → gated with #232 |
| 3 | **Workspaces** — terminal sessions, split-pane layouts, saved workspaces | Shipped | `TerminalView` + `workspaceLayout` (4 modes, persisted), session close-confirmation flow | Named workspace *library* (beyond per-machine layout) is a candidate; broadcast stays opt-in by design |
| 4 | **Fleet Operations** — health scans, approved operations, staged rollout progress, history | Partial | `FleetMatrix` (GUI); approved ops + schedules exist in TUI only (#222/#223); redacted local history | GUI approval surface + staged rollouts/approvals → #235 (P3, gated on ADR-001) |
| 5 | **Files** — SFTP sessions and transfer queue | Shipped (community) | `SftpView`/`SftpPane`/`FileEditor`, `SftpSyncModal` | Unified cross-session transfer *queue* view is a candidate polish item; policy restrictions on transfers → gated with #234 |
| 6 | **Credentials** — local vault; enterprise external secret references and usage permissions | Shipped (community vault) | Vault prompts + local encrypted vault (#vault design docs) | External-provider references + use-grants UI → gated with #234 |
| 7 | **Automation** — snippets, runbooks, operation templates | Partial | Full snippet suite incl. risk classification (#242) | Runbooks/templates arrive with #235; no placeholder until then |
| 8 | **Security** — policies, devices, active sessions, access review, audit search | Not present (correctly) | Community-side facts exist as prompts (host-key, vault), not as a governed surface | Entire section gated: devices/sessions → #231; policies → #234; audit search → #233 |
| 9 | **Administration** — organization, teams, IdPs, integrations, deployment status | Not present (correctly) | — | Gated with #231/#232/#236; enterprise-mode only |

Reading the table: sections 2, 3, 5 and 6 are *shipped community surfaces* that the IA formalizes rather than invents; 1, 4, 7 are partial by design (the missing halves depend on plane data); 8 and 9 must not exist in the UI until their capabilities ship — this is the "no placeholder" rule with teeth.

## 4. Gating rule (implementation contract)

- The nav model renders enterprise entries only when: control-plane configured **and** session authenticated **and** entitlement present for the signed-in user's role. Entitlements come from the plane's response, never hardcoded client-side.
- When the plane is unreachable: community surfaces keep working offline (local-first); enterprise entries hide or show a clearly-marked stale state — they never fake data as current (mirrors ADR-001 §7).
- Every gated surface ships with its own "what this needs" empty state *only after* the capability exists; before that, the entry is absent, not disabled-and-grey.
- Destructive or privileged actions keep the shipped confirmation discipline: explicit confirm dialogs (`confirmations` store), double-confirm for risky snippets (#242/#222 pattern), and no action succeeds without backend re-validation (ADR-001 §6).

## 5. UX requirement audit checklist

Per #240's requirements, current state and remaining work:

| Requirement | Current state | Remaining work |
|---|---|---|
| Responsive desktop + phone layouts, no horizontal overflow / clipped actions | `FleetMatrix` has dedicated phone layout (#221); Dashboard/terminal are responsive | Per-surface verification pass for Dashboard, SFTP, Snippets, Settings on narrow viewports; add a vitest/layout test hook per surface as touched |
| Keyboard-first navigation, command palette, consistent shortcuts | Command palette (`stores/palette.ts`), session-close flows keyboard-operable | Shortcut inventory + consistency audit across screens; visible-focus-state sweep (see next row) |
| Accessible labels, semantic controls, contrast, screen-reader status announcements | 161 `aria-*` attributes present; i18n dicts en/zh-CN | Contrast check on state colors; SR announcement pass for async status changes (scan progress, op results); extend both dicts for every new surface |
| Consistent loading / empty / error states | Modals and screens follow existing patterns; sync/scans have explicit states | Codify the pattern (component or doc) so gated surfaces inherit it instead of improvising |
| Clear permission explanations; safe destructive-action confirmation | Confirmation store + double-confirm for risky snippets shipped | Permission-denial messaging design lands with #232/#235 UI work |
| No silent changes to personal-mode workflows | Ground rule 2 above | Regression check in every wave: community flows unchanged when no plane is configured |

## 6. Rollout waves (no placeholders at any point)

1. **W0 (this document):** IA defined, baseline audited, gating rule fixed.
2. **W1 — verification pass on shipped surfaces:** responsive/keyboard/a11y checklist from §5 applied to Dashboard, SFTP, Snippets, Settings; findings become small issues (filed when the audit runs, not before).
3. **W2 — Fleet Operations GUI** with #235: approval surface, staged-rollout progress, run history — reusing `FleetMatrix` + snippet infrastructure, requester/reviewer separation from ADR-001 §9.
4. **W3 — Security & Administration surfaces** as capabilities land: devices/sessions (#231), audit search (#233), policy views (#234), org/team admin (#232/#236). Each wave adds its section *only when its backend exists and is gated by entitlements*.

## Related

- [ADR-001 — enterprise control plane decisions](enterprise-control-plane-adr.md) (§12 mode boundary; §7 offline semantics that gated surfaces must honor)
- [Enterprise architecture and delivery plan](enterprise-architecture.md) (§10 IA outline this spec expands)
- [Fleet operations design](fleet-operations.md) (scan/approval engine the Operations GUI builds on)
- Issues: #240 (this spec), #229 (roadmap parent), #235/#233/#231/#234/#232/#236 (gated surfaces' backends)