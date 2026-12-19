//! Fleet health matrix screen (#220 — F1 of #189). Read-only by design: the
//! screen renders the engine's per-host probe results as a status matrix with
//! an optional drill-down pane. No commands are executed from this layer;
//! scanning is triggered through [`AppAction`] so the app layer owns the SSH
//! side.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Row, Table},
    Frame,
};

use crate::app::{fleet_targets, AppAction, AppState, ViewState};
use valkyriessh_core::ssh::fleet::{FleetReport, HostResult, HostState};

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
        .constraints([Constraint::Length(2), Constraint::Min(1)])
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
}

fn render_header(frame: &mut Frame, area: Rect, state: &AppState, view: &ViewState) {
    let title = Span::styled(
        "▦ Fleet health",
        Style::default()
            .fg(view.theme.text_primary)
            .add_modifier(Modifier::BOLD),
    );
    let lines = match (&state.fleet_report, state.fleet_running) {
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
        // `x` while idle is a no-op — the cancel handle only exists mid-scan.
        KeyCode::Char('x') => Some(AppAction::CancelFleetScan),
        _ => None,
    }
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
}
