//! Fleet health matrix screen (#220 — F1 of #189). Read-only by design: the
//! screen renders the engine's per-host probe results as a status matrix with
//! an optional drill-down pane. No commands are executed from this layer;
//! scanning is triggered through [`AppAction`] so the app layer owns the SSH
//! side.
//! The #222 fleet-op preview popup follows the same rule: it renders the exact
//! command and target list and emits actions — running stays in the app layer.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Row, Table},
    Frame,
};

use crate::app::{fleet_targets, op_needs_stronger_confirm, AppAction, AppState, ViewState};
use valkyriessh_core::ssh::fleet::{FleetReport, HostResult, HostState};
use valkyriessh_core::ssh::fleet_ops::OpOutcome;

use super::theme::threshold_color_with;

/// One state's display triple: glyph, short label, colour.
fn state_visual(state: HostState, view: &ViewState) -> (&'static str, &'static str, Color) {
    match state {
        HostState::Healthy => ("●", "ok", view.theme.text_success),
        HostState::Warning => ("▲", "warn", view.theme.text_warning),
        HostState::Critical => ("●", "crit", view.theme.text_error),
        HostState::Unreachable => ("✕", "down", view.theme.text_muted),
        HostState::Cancelled => ("⊘", "cancelled", view.theme.text_muted),
    }
}

/// Keep long host names inside the matrix column.
fn trunc(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        return s.to_string();
    }
    let mut out: String = chars.iter().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// A metric cell: coloured percentage, or a muted em-dash when the probe
/// produced no value (degraded row — never blank, never an error string).
fn metric_span(value: Option<f64>, view: &ViewState) -> Span<'static> {
    match value {
        Some(p) => Span::styled(
            format!("{:.0}%", p),
            Style::default().fg(threshold_color_with(p, &view.thresholds)),
        ),
        None => Span::styled("—".to_string(), Style::default().fg(view.theme.text_muted)),
    }
}

/// Renders the fleet screen into `area`.
pub fn render(frame: &mut Frame, area: Rect, state: &AppState, view: &ViewState) {
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(area);

    render_header(frame, outer[0], state, view);

    let has_rows = state
        .fleet_report
        .as_ref()
        .is_some_and(|r| !r.results.is_empty());
    let detail_open = view.fleet_view.detail_open && has_rows;

    let (matrix_area, detail_area) = if detail_open {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(30), Constraint::Length(42)])
            .split(outer[1]);
        (cols[0], Some(cols[1]))
    } else {
        (outer[1], None)
    };

    render_matrix(frame, matrix_area, state, view);
    if let (Some(da), Some(report)) = (detail_area, state.fleet_report.as_ref()) {
        render_detail(frame, da, report, view);
    }

    // Fleet-op preview popup (#222) floats above everything while open.
    if view.fleet_view.op_preview.is_some() {
        render_op_preview(frame, area, state, view);
    }

    // Schedules popup (#223) floats the same way while open. Read-only view:
    // nothing rendered here can start anything on its own.
    if view.fleet_view.schedules_open {
        render_schedules(frame, area, view);
    }
}

fn render_header(frame: &mut Frame, area: Rect, state: &AppState, view: &ViewState) {
    let title = Span::styled(
        "▦ Fleet health",
        Style::default()
            .fg(view.theme.text_primary)
            .add_modifier(Modifier::BOLD),
    );
    let mut lines = match (&state.fleet_report, state.fleet_running) {
        (_, true) => vec![Line::from(vec![
            title,
            Span::styled(
                " — scanning… (x to cancel)",
                Style::default().fg(view.theme.text_warning),
            ),
        ])],
        (Some(report), false) => {
            let counts = format!(
                "{} ok · {} warn · {} crit · {} down · {} cancelled",
                report.count(HostState::Healthy),
                report.count(HostState::Warning),
                report.count(HostState::Critical),
                report.count(HostState::Unreachable),
                report.count(HostState::Cancelled),
            );
            let mut lines = vec![Line::from(vec![
                title,
                Span::styled(format!(" — {counts}"), Style::default()),
            ])];
            if let Some(at) = &state.fleet_checked_at {
                lines.push(Line::styled(
                    format!(
                        "checked {at} · scan took {:.1}s",
                        report.elapsed.as_secs_f64()
                    ),
                    Style::default().fg(view.theme.text_muted),
                ));
            }
            lines
        }
        (None, false) => {
            let scope = fleet_targets(&state.hosts, view.host_list.tag_filter.as_deref());
            if scope.is_empty() {
                vec![Line::from(vec![
                    title,
                    Span::styled(
                        " — no saved hosts yet; add hosts on the dashboard",
                        Style::default().fg(view.theme.text_muted),
                    ),
                ])]
            } else {
                vec![Line::from(vec![
                    title,
                    Span::styled(
                        format!(
                            " — press r to scan {} host{} in scope",
                            scope.len(),
                            if scope.len() == 1 { "" } else { "s" }
                        ),
                        Style::default().fg(view.theme.text_secondary),
                    ),
                ])]
            }
        }
    };
    // Last-operation summary (#222): shown whenever an op finished, whether or
    // not a scan has run yet — the header is the only persistent surface.
    if let (Some(op_report), Some(label)) = (&state.fleet_op_report, &state.fleet_op_label) {
        lines.push(Line::styled(
            format!(
                "last op: {} — {} ok · {} failed · {} cancelled ({:.1}s)",
                trunc(label, 24),
                op_report.count(OpOutcome::Completed),
                op_report.count(OpOutcome::Failed),
                op_report.count(OpOutcome::Cancelled),
                op_report.elapsed.as_secs_f64()
            ),
            Style::default().fg(view.theme.text_muted),
        ));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

fn render_matrix(frame: &mut Frame, area: Rect, state: &AppState, view: &ViewState) {
    let title_style = Style::default()
        .fg(view.theme.text_secondary)
        .add_modifier(Modifier::BOLD);
    let header = Row::new(vec![
        Span::styled("Host", title_style),
        Span::styled("State", title_style),
        Span::styled("CPU", title_style),
        Span::styled("Mem", title_style),
        Span::styled("Disk", title_style),
    ]);

    let mut rows: Vec<Row<'static>> = Vec::new();
    match state.fleet_report.as_ref() {
        Some(report) => {
            let sel = view
                .fleet_view
                .selected
                .min(report.results.len().saturating_sub(1));
            for (i, r) in report.results.iter().enumerate() {
                rows.push(matrix_row(i == sel, r, view));
            }
        }
        None => {
            // Idle: list the configured scope so the matrix shape is visible
            // before the first scan ("what would be scanned").
            let muted = Style::default().fg(view.theme.text_muted);
            for h in fleet_targets(&state.hosts, view.host_list.tag_filter.as_deref()) {
                rows.push(Row::new(vec![
                    Span::raw(trunc(&h.name, 18)),
                    Span::styled("· pending", muted),
                    metric_span(None, view),
                    metric_span(None, view),
                    metric_span(None, view),
                ]));
            }
        }
    }

    let table = Table::new(
        rows,
        [
            Constraint::Length(18),
            Constraint::Length(11),
            Constraint::Min(5),
            Constraint::Min(5),
            Constraint::Min(5),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Fleet matrix "),
    );
    frame.render_widget(table, area);
}

fn matrix_row(selected: bool, r: &HostResult, view: &ViewState) -> Row<'static> {
    let (glyph, label, color) = state_visual(r.state, view);
    let snap = r.snapshot.as_ref();
    let mut row = Row::new(vec![
        Span::raw(trunc(&r.name, 18)),
        Span::styled(format!("{glyph} {label}"), Style::default().fg(color)),
        metric_span(snap.and_then(|s| s.cpu_percent), view),
        metric_span(snap.and_then(|s| s.mem_percent), view),
        metric_span(snap.and_then(|s| s.disk_percent), view),
    ]);
    if selected {
        row = row.style(Style::default().bg(view.theme.selected_bg));
    }
    row
}

fn render_detail(frame: &mut Frame, area: Rect, report: &FleetReport, view: &ViewState) {
    let sel = view
        .fleet_view
        .selected
        .min(report.results.len().saturating_sub(1));
    let r = &report.results[sel];
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" Detail — {} ", trunc(&r.name, 24)));
    frame.render_widget(Paragraph::new(detail_lines(r, view)).block(block), area);
}

/// Drill-down content. Acceptance rule from #220: a degraded row whose probe
/// missed a section shows `—` per field; an unreachable host shows its error;
/// the two must never look alike.
fn detail_lines(r: &HostResult, view: &ViewState) -> Vec<Line<'static>> {
    let muted = Style::default().fg(view.theme.text_muted);
    let (glyph, label, color) = state_visual(r.state, view);
    let mut lines = vec![Line::from(vec![
        Span::styled(
            format!("{glyph} {label}"),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(
                " ({})",
                match r.state {
                    HostState::Healthy => "healthy",
                    HostState::Warning => "warning thresholds exceeded",
                    HostState::Critical => "critical thresholds exceeded",
                    HostState::Unreachable => "unreachable",
                    HostState::Cancelled => "cancelled by user",
                }
            ),
            muted,
        ),
    ])];

    match r.state {
        HostState::Unreachable => {
            lines.push(Line::styled(
                format!(
                    "✕ {}",
                    r.error.clone().unwrap_or_else(|| "unreachable".to_string())
                ),
                Style::default().fg(view.theme.text_error),
            ));
            return lines;
        }
        HostState::Cancelled => {
            lines.push(Line::styled(
                "⊘ scan cancelled before this host reported",
                muted,
            ));
            return lines;
        }
        _ => {}
    }

    match &r.snapshot {
        Some(s) => {
            let field = |name: &'static str, value: String| {
                Line::from(vec![
                    Span::styled(format!("{name:<8}"), muted),
                    Span::raw(value),
                ])
            };
            lines.push(field("os", s.os.clone().unwrap_or_else(|| "—".to_string())));
            lines.push(field(
                "uptime",
                s.uptime.clone().unwrap_or_else(|| "—".to_string()),
            ));
            lines.push(field(
                "loadavg",
                s.loadavg.clone().unwrap_or_else(|| "—".to_string()),
            ));
            lines.push(Line::from(vec![
                Span::styled("cpu     ", muted),
                metric_span(s.cpu_percent, view),
                Span::styled("  mem ", muted),
                metric_span(s.mem_percent, view),
                Span::styled("  disk ", muted),
                metric_span(s.disk_percent, view),
            ]));
            let runtimes = if s.runtimes.is_empty() {
                "none".to_string()
            } else {
                s.runtimes.join(", ")
            };
            lines.push(field("runtimes", runtimes));
            if s.failed_services.is_empty() {
                lines.push(field("failed svc", "none".to_string()));
            } else {
                lines.push(Line::from(vec![
                    Span::styled("failed svc", muted),
                    Span::styled(
                        s.failed_services.join(", "),
                        Style::default().fg(view.theme.text_warning),
                    ),
                ]));
            }
        }
        None => lines.push(Line::styled("— no data collected", muted)),
    }
    lines
}

/// Key handling for the fleet screen. Selection moves unclamped (render clamps)
/// because the row count lives in `AppState`, not the view.
pub fn handle_input(key: KeyEvent, view: &mut ViewState) -> Option<AppAction> {
    // Schedules popup (#223): while open, keys belong to the popup — `l`,
    // `Esc` or `q` close it; everything else is ignored. Read-only view: no
    // key here can ever produce an action.
    if view.fleet_view.schedules_open {
        match key.code {
            KeyCode::Char('l') | KeyCode::Esc | KeyCode::Char('q') => {
                view.fleet_view.schedules_open = false;
            }
            _ => {}
        }
        return None;
    }
    // Fleet-op preview popup (#222): while it is open, every key belongs to
    // the popup — j/k switch snippets, y/Enter confirm (twice for risky),
    // Esc/n backs out without running anything.
    if view.fleet_view.op_preview.is_some() {
        let mut close_popup = false;
        let mut confirmed = false;
        if let Some(preview) = view.fleet_view.op_preview.as_mut() {
            match key.code {
                KeyCode::Char('j') | KeyCode::Down => {
                    if !preview.entries.is_empty() {
                        preview.selected = (preview.selected + 1) % preview.entries.len();
                        preview.risk_acknowledged = false;
                    }
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    if !preview.entries.is_empty() {
                        preview.selected =
                            (preview.selected + preview.entries.len() - 1) % preview.entries.len();
                        preview.risk_acknowledged = false;
                    }
                }
                KeyCode::Enter | KeyCode::Char('y') => {
                    match preview.entries.get(preview.selected) {
                        Some(entry)
                            if op_needs_stronger_confirm(entry.risk, preview.risk_acknowledged) =>
                        {
                            preview.risk_acknowledged = true;
                            view.status_message =
                                Some("Risky snippet — press y again to confirm".to_string());
                        }
                        Some(_) => confirmed = true,
                        None => close_popup = true,
                    }
                }
                KeyCode::Esc | KeyCode::Char('n') => close_popup = true,
                _ => {}
            }
        }
        if close_popup {
            view.fleet_view.op_preview = None;
        }
        return if confirmed {
            Some(AppAction::ConfirmFleetOp)
        } else {
            None
        };
    }

    match key.code {
        KeyCode::Char('j') | KeyCode::Down => {
            view.fleet_view.selected = view.fleet_view.selected.saturating_add(1);
            None
        }
        KeyCode::Char('k') | KeyCode::Up => {
            view.fleet_view.selected = view.fleet_view.selected.saturating_sub(1);
            None
        }
        KeyCode::Enter => {
            view.fleet_view.detail_open = !view.fleet_view.detail_open;
            None
        }
        KeyCode::Char('r') => Some(AppAction::StartFleetScan),
        // Open the fleet-op preview over the saved snippets (#222).
        KeyCode::Char('o') => Some(AppAction::OpenFleetOpPreview),
        // `x` cancels whatever fleet work is in flight — the operation first,
        // then the scan. Idle it is a no-op: the handles only exist mid-run.
        KeyCode::Char('x') => {
            if view.fleet_view.op_cancel_tx.is_some() {
                Some(AppAction::CancelFleetOp)
            } else {
                Some(AppAction::CancelFleetScan)
            }
        }
        // Open the schedules popup (#223). While it is open the gate above
        // swallows every key, so this arm only ever runs while it is closed.
        KeyCode::Char('l') => {
            view.fleet_view.schedules_open = true;
            None
        }
        _ => None,
    }
}

/// Schedules popup (#223): what may run on its own, at which cadence and over
/// which scope, plus any entries dropped as config typos. Pure rendering; the
/// firing decision lives in `App::maybe_run_due_fleet_scans`.
fn render_schedules(frame: &mut Frame, area: Rect, view: &ViewState) {
    let fv = &view.fleet_view;
    let muted = Style::default().fg(view.theme.text_muted);
    let secondary = Style::default().fg(view.theme.text_secondary);

    let mut lines = Vec::new();
    if !fv.schedules_enabled {
        lines.push(Line::styled(
            "Scheduled scans are OFF.",
            Style::default().add_modifier(Modifier::BOLD),
        ));
        lines.push(Line::from(vec![
            Span::styled("enable in config:", muted),
            Span::raw("  [schedules] enabled = true"),
        ]));
    } else if fv.sched_entries.is_empty() {
        lines.push(Line::styled(
            "No schedules defined.",
            Style::default().add_modifier(Modifier::BOLD),
        ));
        lines.push(Line::from(vec![
            Span::styled("add one in config:", muted),
            Span::raw("  [[schedules.entries]]"),
        ]));
    } else {
        let now = std::time::Instant::now();
        for (i, entry) in fv.sched_entries.iter().enumerate() {
            let last = fv.sched_last_fire.get(i).copied().flatten();
            let last_txt = match last {
                Some(t) => format!("{} ago", human_elapsed(now.saturating_duration_since(t))),
                None => "never (first run one interval after launch)".to_string(),
            };
            let scope = entry.host_tag.as_deref().unwrap_or("all hosts");
            let cadence = human_elapsed(std::time::Duration::from_secs(entry.interval_secs));
            let mut spans = vec![
                Span::styled(
                    trunc(&entry.label, 18),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("  every {cadence} · {scope}"), muted),
            ];
            if !entry.enabled {
                spans.push(Span::styled(
                    " (off)",
                    Style::default().fg(view.theme.text_warning),
                ));
            }
            lines.push(Line::from(spans));
            lines.push(Line::from(vec![Span::styled(
                format!("  last: {last_txt}"),
                muted,
            )]));
        }
        for (label, why) in &fv.sched_dropped {
            lines.push(Line::from(vec![
                Span::styled(
                    trunc(label, 18),
                    Style::default().fg(view.theme.text_warning),
                ),
                Span::styled(format!("  skipped — {why}"), muted),
            ]));
        }
    }
    lines.push(Line::styled(
        "runs while ValkyrieSSH is open · manual scan via r · Esc closes",
        secondary,
    ));

    let width = ((area.width as u32 * 7 / 10).clamp(34, area.width as u32)) as u16;
    let height = (lines.len() as u16 + 2).clamp(6, area.height.saturating_sub(2));
    let popup = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Scheduled scans ");
    frame.render_widget(Paragraph::new(lines).block(block), popup);
}

/// Compact duration for schedule labels ("15 m", "2 h 30 m", "3 d").
fn human_elapsed(d: std::time::Duration) -> String {
    let secs = d.as_secs();
    if secs < 60 {
        format!("{secs} s")
    } else if secs < 3600 {
        format!("{} m", secs / 60)
    } else if secs < 86_400 {
        format!("{} h {} m", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{} d", secs / 86_400)
    }
}

/// Centered preview→confirm popup (#222): the exact command, the exact target
/// list and — for risky snippets — the state of the stronger confirmation.
/// Pure rendering; nothing here can start an operation on its own.
fn render_op_preview(frame: &mut Frame, area: Rect, state: &AppState, view: &ViewState) {
    let preview = match view.fleet_view.op_preview.as_ref() {
        Some(p) => p,
        None => return,
    };
    let entry = match preview.entries.get(preview.selected) {
        Some(e) => e,
        None => return,
    };
    let targets = fleet_targets(&state.hosts, view.host_list.tag_filter.as_deref());

    let width = ((area.width as u32 * 7 / 10).clamp(30, area.width as u32)) as u16;
    let height = ((area.height as u32 * 3 / 5).clamp(8, area.height as u32)) as u16;
    let popup = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    };

    let muted = Style::default().fg(view.theme.text_muted);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("snippet  ", muted),
            Span::styled(
                trunc(&entry.name, width.saturating_sub(14) as usize),
                Style::default().add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("command  ", muted),
            Span::raw(trunc(&entry.command, width.saturating_sub(12) as usize)),
        ]),
    ];
    if entry.risk.is_risky() {
        lines.push(Line::from(vec![
            Span::styled("risk     ", muted),
            Span::styled(
                format!(
                    "{:?} — {}",
                    entry.risk,
                    if preview.risk_acknowledged {
                        "acknowledged"
                    } else {
                        "press y again to confirm"
                    }
                ),
                Style::default().fg(view.theme.text_warning),
            ),
        ]));
    }
    let names: Vec<String> = targets.iter().map(|h| trunc(&h.name, 16)).collect();
    lines.push(Line::from(vec![
        Span::styled(format!("targets ({}) ", targets.len()), muted),
        Span::raw(trunc(&names.join(", "), width.saturating_sub(14) as usize)),
    ]));
    lines.push(Line::styled(
        "j/k switch · y run · Esc cancel",
        Style::default().fg(view.theme.text_secondary),
    ));

    frame.render_widget(Clear, popup);
    let block = Block::default().borders(Borders::ALL).title(format!(
        " Run on fleet — {}/{} ",
        preview.selected + 1,
        preview.entries.len()
    ));
    frame.render_widget(Paragraph::new(lines).block(block), popup);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ratatui::{backend::TestBackend, buffer::Buffer, Terminal};
    use valkyriessh_core::ssh::client::Host;
    use valkyriessh_core::ssh::fleet::{FleetReport, HealthSnapshot};

    use super::*;

    fn snapshot_full() -> HealthSnapshot {
        HealthSnapshot {
            os: Some("Ubuntu 24.04".to_string()),
            uptime: Some("up 12 days".to_string()),
            cpu_percent: Some(12.0),
            mem_percent: Some(88.0),
            disk_percent: Some(91.0),
            loadavg: Some("0.42 0.31 0.20".to_string()),
            runtimes: vec!["docker".to_string()],
            failed_services: vec![],
        }
    }

    /// One row per engine state, plus a degraded snapshot with missing fields.
    fn mixed_report() -> FleetReport {
        FleetReport {
            elapsed: Duration::from_millis(1234),
            results: vec![
                HostResult {
                    name: "web-1".to_string(),
                    state: HostState::Healthy,
                    snapshot: Some(snapshot_full()),
                    error: None,
                },
                HostResult {
                    name: "db-1".to_string(),
                    state: HostState::Warning,
                    snapshot: Some(snapshot_full()),
                    error: None,
                },
                HostResult {
                    // Degraded probe: ran, but sections came back missing.
                    name: "ci-1".to_string(),
                    state: HostState::Critical,
                    snapshot: Some(HealthSnapshot {
                        cpu_percent: None,
                        ..Default::default()
                    }),
                    error: None,
                },
                HostResult {
                    name: "edge-1".to_string(),
                    state: HostState::Unreachable,
                    snapshot: None,
                    error: Some("connection refused".to_string()),
                },
                HostResult {
                    name: "lab-1".to_string(),
                    state: HostState::Cancelled,
                    snapshot: None,
                    error: None,
                },
            ],
        }
    }

    fn draw(state: &AppState, view: &ViewState) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("terminal");
        terminal
            .draw(|f| render(f, f.area(), state, view))
            .expect("draw");
        terminal.backend().buffer().clone()
    }

    fn grid_text(buffer: &Buffer) -> String {
        let area = buffer.area();
        let mut out = String::new();
        for y in 0..area.height {
            for x in 0..area.width {
                out.push_str(buffer[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn matrix_renders_every_state_including_partial_failure() {
        let state = AppState {
            fleet_report: Some(mixed_report()),
            ..Default::default()
        };
        let view = ViewState::default();
        let text = grid_text(&draw(&state, &view));

        for name in ["web-1", "db-1", "ci-1", "edge-1", "lab-1"] {
            assert!(text.contains(name), "row for {name} missing:\n{text}");
        }
        assert!(text.contains("ok"), "healthy label missing");
        assert!(text.contains("warn"), "warning label missing");
        assert!(text.contains("crit"), "critical label missing");
        assert!(text.contains("down"), "unreachable label missing");
        assert!(text.contains("cancelled"), "cancelled label missing");
        // Header summary counts every state exactly once.
        assert!(
            text.contains("1 ok · 1 warn · 1 crit · 1 down · 1 cancelled"),
            "header count line wrong:\n{text}"
        );
    }

    #[test]
    fn degraded_row_shows_dash_not_error_or_blank() {
        let state = AppState {
            fleet_report: Some(mixed_report()),
            ..Default::default()
        };
        let mut view = ViewState::default();
        view.fleet_view.detail_open = true;
        // Select ci-1 (Critical, snapshot without cpu/mem/disk).
        view.fleet_view.selected = 2;
        let text = grid_text(&draw(&state, &view));

        assert!(text.contains("—"), "degraded fields must render em-dash");
        assert!(
            !text.contains("connection refused"),
            "unreachable error must not leak into a degraded row:\n{text}"
        );
    }

    #[test]
    fn drill_down_unreachable_shows_error_not_dash() {
        let state = AppState {
            fleet_report: Some(mixed_report()),
            ..Default::default()
        };
        let mut view = ViewState::default();
        view.fleet_view.detail_open = true;
        // Select edge-1 (Unreachable with error).
        view.fleet_view.selected = 3;
        let text = grid_text(&draw(&state, &view));

        assert!(text.contains("connection refused"), "error text missing");
        assert!(text.contains("unreachable"), "state line missing");
    }

    #[test]
    fn running_banner_and_idle_scope_hint() {
        let state = AppState {
            fleet_running: true,
            ..Default::default()
        };
        let text = grid_text(&draw(&state, &ViewState::default()));
        assert!(text.contains("scanning"), "running banner missing");

        // Idle with saved hosts: scope listed as pending.
        let mut idle = AppState::default();
        idle.hosts.push(Host {
            name: "web-1".to_string(),
            ..Default::default()
        });
        let text = grid_text(&draw(&idle, &ViewState::default()));
        assert!(text.contains("press r to scan"), "idle hint missing");
        assert!(text.contains("pending"), "idle rows missing");
    }

    use crossterm::event::KeyModifiers;

    use crate::app::{FleetOpPreview, OpPreviewEntry};
    use valkyriessh_core::config::snippets::SnippetRisk;
    use valkyriessh_core::ssh::fleet_ops::{FleetOpReport, HostOpResult};

    fn entry(name: &str, risk: SnippetRisk) -> OpPreviewEntry {
        OpPreviewEntry {
            name: name.to_string(),
            command: format!("echo {name}"),
            risk,
        }
    }

    fn preview_with(entries: Vec<OpPreviewEntry>, selected: usize) -> FleetOpPreview {
        FleetOpPreview {
            entries,
            selected,
            risk_acknowledged: false,
        }
    }

    #[test]
    fn preview_popup_shows_exact_command_targets_and_risk_warning() {
        let mut state = AppState::default();
        state.hosts.push(Host {
            name: "web-1".to_string(),
            ..Default::default()
        });
        state.hosts.push(Host {
            name: "db-1".to_string(),
            ..Default::default()
        });
        let mut view = ViewState::default();
        view.fleet_view.op_preview = Some(preview_with(
            vec![entry("reboot", SnippetRisk::Privileged)],
            0,
        ));
        let text = grid_text(&draw(&state, &view));
        assert!(
            text.contains("echo reboot"),
            "exact command missing:\n{text}"
        );
        assert!(
            text.contains("web-1") && text.contains("db-1"),
            "target list missing:\n{text}"
        );
        assert!(
            text.contains("press y again to confirm"),
            "risk warning missing:\n{text}"
        );
    }

    #[test]
    fn risky_op_needs_a_second_press_and_confirming_fires_the_action() {
        let mut view = ViewState::default();
        view.fleet_view.op_preview = Some(preview_with(
            vec![
                entry("uptime", SnippetRisk::Low),
                entry("reboot", SnippetRisk::Privileged),
            ],
            1,
        ));
        // First press acknowledges; nothing runs yet.
        let act = handle_input(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
            &mut view,
        );
        assert!(act.is_none(), "first press must not confirm a risky op");
        assert!(
            view.fleet_view
                .op_preview
                .as_ref()
                .unwrap()
                .risk_acknowledged
        );
        // Second press confirms.
        let act = handle_input(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
            &mut view,
        );
        assert!(matches!(act, Some(AppAction::ConfirmFleetOp)));
    }

    #[test]
    fn low_risk_op_confirms_immediately_and_cycling_wraps_resetting_ack() {
        let mut view = ViewState::default();
        view.fleet_view.op_preview = Some(preview_with(vec![entry("uptime", SnippetRisk::Low)], 0));
        let act = handle_input(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
            &mut view,
        );
        assert!(matches!(act, Some(AppAction::ConfirmFleetOp)));

        // j/k wrap in both directions and reset any acknowledgement.
        let mut view = ViewState::default();
        view.fleet_view.op_preview = Some(preview_with(
            vec![
                entry("a", SnippetRisk::Low),
                entry("b", SnippetRisk::Privileged),
            ],
            1,
        ));
        view.fleet_view
            .op_preview
            .as_mut()
            .unwrap()
            .risk_acknowledged = true;
        handle_input(
            KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE),
            &mut view,
        );
        let preview = view.fleet_view.op_preview.as_ref().unwrap();
        assert_eq!(preview.selected, 0);
        assert!(
            !preview.risk_acknowledged,
            "switching entries must reset the ack"
        );
        handle_input(
            KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE),
            &mut view,
        );
        assert_eq!(view.fleet_view.op_preview.as_ref().unwrap().selected, 1);
    }

    #[test]
    fn header_reports_the_last_operation_summary() {
        let state = AppState {
            fleet_op_report: Some(FleetOpReport {
                elapsed: Duration::from_millis(900),
                results: vec![
                    HostOpResult {
                        name: "web-1".to_string(),
                        outcome: OpOutcome::Completed,
                        output: String::new(),
                        exit_status: Some(0),
                        error: None,
                    },
                    HostOpResult {
                        name: "db-1".to_string(),
                        outcome: OpOutcome::Failed,
                        output: String::new(),
                        exit_status: None,
                        error: Some("timeout".to_string()),
                    },
                ],
            }),
            fleet_op_label: Some("uptime".to_string()),
            ..Default::default()
        };
        let text = grid_text(&draw(&state, &ViewState::default()));
        assert!(
            text.contains("last op: uptime"),
            "op summary missing:\n{text}"
        );
        assert!(
            text.contains("1 ok · 1 failed · 0 cancelled"),
            "counts wrong:\n{text}"
        );
    }
}
