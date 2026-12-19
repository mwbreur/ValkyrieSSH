# Fleet health scans

Fleet health scans give you a read-only snapshot of every host in scope at once. The scan engine and the matrix screen ship in the terminal app (TUI); GUI layouts are tracked as follow-up work (#221).

## How to run a scan

1. Open the fleet screen with `5` or `F5`.
2. Scope is what the dashboard's tag filter shows — clear filters to cover all saved hosts, or apply tag chips to scan a group.
3. Press `r` to start the scan; press `x` to cancel it in flight. Hosts that had not reported when you cancel are marked `Cancelled`, never silently dropped.
4. Navigate rows with `j`/`k` or the arrow keys, press `Enter` to open the drill-down pane for the selected host, and press `Esc` to return to the dashboard.

## Safety properties

- **Read-only:** the scan only probes health metrics; it never executes commands on your hosts.
- **Manual-run only:** nothing is scanned until you ask, and there is no background or scheduled scanning (scheduling is deliberately deferred and tracked in #223).
- **Bounded fan-out and short probe timeout**, reusing the dashboard's warn/critical thresholds so results match the host cards you already trust.

## What's next

- A GUI health matrix for desktop and phone layouts (#221).
- Approved multi-host operations with preview → confirm, risk tags and history (#222).
