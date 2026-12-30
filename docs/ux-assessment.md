# UX & operations assessment (#334)

Task-based assessment of the advanced workflows, per the issue's areas. Basis: `main` at
`ca3d03d`. This document identifies friction and priorities; large UI rewrites would need
interaction specs first (none are started here). No feature duplication with existing terminal,
fleet or SFTP capabilities is proposed.

## Task flows and current state

| Flow | Shipped support | Friction identified | Priority |
|---|---|---|---|
| Find & act on many hosts | Search + groups/favourites (#307), persisted saved host filter presets + one-click reset (#370), fleet matrix drill-down + CSV export (#296) | Bulk selection across groups remains implicit | P1 (saved filters shipped in #370) |
| Work that survives restarts | Opt-in session restore (#305); resume ledger across app restarts (#293 wave, hardened in PR #338) | Restore is opt-in and quiet — discoverability gap for new users | P2 |
| Terminal daily use | Saved font profiles + scrollback search (#296), mobile pinch-zoom/auto-scale (#337) | Keyboard navigation discoverability on narrow layouts | P2 |
| SFTP correctness trust | History panel with integrity verdicts + plain-language local-verification gloss & legend (#370), throughput (#293), guarded resume visibility (#325 wave) | None — `Verified (local)`, `Unavailable`, and `Failed` now carry explicit plain-language tooltips and legend | P1 (shipped in #370) |
| Ops awareness | Maintenance/suppression mode (#304), metric alerts + history modal | Alert routing beyond local suppression is not wired | P3 |
| First run / troubleshooting | Onboarding wizard, diagnostics centre + redacted support bundle (#294), actionable Fleet empty states linking to Dashboard & Diagnostics (#370) | SFTP session picker empty state remains minimal | P3 (Fleet empty states shipped in #370) |

## Prioritisation rule applied

Value × complexity ÷ reliability/security risk. P1 items are cheap and trust-building
(saved filters; verdict gloss); P2 are polish after the reliability wave; P3 waits for demand.

## Coverage notes

- Critical flows already carry e2e: `keysetup`, `password`, `passphrase`, `fleet-health`,
  `maintenance` specs run in CI (Chromium). Any new P1 flow adds a spec before merge.
- Keyboard paths and narrow/mobile layouts must stay intact in any future rewrite — the
  qualification rules in [workload-matrix.md](../workload-matrix.md) W3/W8 apply to UI surfaces too.

## What is deliberately NOT proposed

- No new sync/compare surface duplicating SFTP compare already shipped (#293 wave).
- No enterprise-shaped UI before [enterprise-staged-plan.md](enterprise-staged-plan.md) E1 lands.
- No feature-count metrics as success criteria; the measure is task completion in the flows above.
