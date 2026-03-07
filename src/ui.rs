use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::app::{App, Status};

const COLOR_RUNNING: Color    = Color::Green;
const COLOR_STOPPED: Color    = Color::DarkGray;
const COLOR_CRASHED: Color    = Color::Red;
const COLOR_RESTARTING: Color = Color::Yellow;
const COLOR_BLACKEDOUT: Color = Color::Magenta;
const COLOR_ACCENT: Color     = Color::Cyan;
const COLOR_BG_BAR: Color     = Color::Rgb(25, 25, 35);
const COLOR_SELECTED_BG: Color = Color::Rgb(45, 45, 65);

// ─── Entry point ─────────────────────────────────────────────────────────────

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(26),
            Constraint::Min(0),
        ])
        .split(rows[1]);

    app.viewport_height = cols[1].height.saturating_sub(2) as usize;

    draw_header(frame, rows[0]);
    draw_script_list(frame, app, cols[0]);
    draw_output(frame, app, cols[1]);
    draw_footer(frame, rows[2]);
}

// ─── Header ──────────────────────────────────────────────────────────────────

fn draw_header(frame: &mut Frame, area: Rect) {
    let line = Line::from(vec![
        Span::styled(
            "  ◈  runme  ",
            Style::default().fg(COLOR_ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {}", chrono::Local::now().format("%Y-%m-%d  %H:%M:%S")),
            Style::default().fg(Color::DarkGray),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(line).style(Style::default().bg(COLOR_BG_BAR)),
        area,
    );
}

// ─── Script list ─────────────────────────────────────────────────────────────

fn draw_script_list(frame: &mut Frame, app: &mut App, area: Rect) {
    let items: Vec<ListItem> = app
        .processes
        .iter()
        .map(|p| {
            let (icon, color) = match &p.status {
                Status::Running       => ("●", COLOR_RUNNING),
                Status::Stopped       => ("○", COLOR_STOPPED),
                Status::Crashed(_)    => ("✖", COLOR_CRASHED),
                Status::Restarting(_) => ("↺", COLOR_RESTARTING),
                Status::BlackedOut    => ("⊘", COLOR_BLACKEDOUT),
            };

            let extra = match &p.status {
                Status::Restarting(s) => format!(" {}s", s),
                Status::Crashed(c)    => format!(" ({})", c),
                Status::Running => {
                    let pid_str = p.pid.map(|pid| format!(" {}", pid)).unwrap_or_default();
                    if p.config.timeout_secs > 0 {
                        let elapsed = p.started_at.map(|s| s.elapsed().as_secs()).unwrap_or(0);
                        let remaining = p.config.timeout_secs.saturating_sub(elapsed);
                        format!("{} ⏱{}s", pid_str, remaining)
                    } else {
                        pid_str
                    }
                }
                _                     => String::new(),
            };

            let extra_color = match &p.status {
                Status::Running => Color::DarkGray,
                _               => color,
            };

            ListItem::new(Line::from(vec![
                Span::styled(
                    format!(" {} ", icon),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
                Span::raw(p.config.name.clone()),
                Span::styled(extra, Style::default().fg(extra_color)),
            ]))
        })
        .collect();

    let mut state = ListState::default();
    state.select(Some(app.selected));

    frame.render_stateful_widget(
        List::new(items)
            .block(
                Block::default()
                    .title(Span::styled(
                        " Scripts ",
                        Style::default().fg(COLOR_ACCENT).add_modifier(Modifier::BOLD),
                    ))
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded),
            )
            .highlight_style(
                Style::default()
                    .bg(COLOR_SELECTED_BG)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▶ "),
        area,
        &mut state,
    );
}

// ─── Output panel ────────────────────────────────────────────────────────────

fn draw_output(frame: &mut Frame, app: &mut App, area: Rect) {
    let p = &app.processes[app.selected];
    let vh    = area.height.saturating_sub(2) as usize;
    let total = p.output.len();
    let max_scroll = total.saturating_sub(vh);
    let scroll = p.scroll.min(max_scroll);

    let scroll_label = if scroll < max_scroll {
        format!("  ↑{} ↓{}  ", scroll, max_scroll - scroll)
    } else {
        "  [end]  ".to_string()
    };

    let (status_label, status_color) = match &p.status {
        Status::Running         => (" ● running",    COLOR_RUNNING),
        Status::Stopped         => (" ○ stopped",    COLOR_STOPPED),
        Status::Crashed(_)      => (" ✖ crashed",    COLOR_CRASHED),
        Status::Restarting(_)   => (" ↺ restarting", COLOR_RESTARTING),
        Status::BlackedOut      => (" ⊘ blacked out", COLOR_BLACKEDOUT),
    };

    let title = Line::from(vec![
        Span::raw(" "),
        Span::styled(
            p.config.name.clone(),
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        ),
        Span::styled(status_label.to_string(), Style::default().fg(status_color)),
        Span::styled(scroll_label, Style::default().fg(Color::DarkGray)),
    ]);

    let lines: Vec<Line> = p
        .output
        .iter()
        .skip(scroll)
        .take(vh)
        .map(|line| {
            let color = if line.contains("[stderr]") || line.contains("✖") {
                COLOR_CRASHED
            } else if line.contains("▶") || line.contains("Started") {
                COLOR_RUNNING
            } else if line.contains("↺") || line.contains("Restarting") {
                COLOR_RESTARTING
            } else if line.contains("■") || line.contains("Stopped") {
                COLOR_STOPPED
            } else {
                Color::White
            };
            Line::from(Span::styled(line.clone(), Style::default().fg(color)))
        })
        .collect();

    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded),
        ),
        area,
    );

    // Persist clamped scroll back to state
    let p_mut = &mut app.processes[app.selected];
    if p_mut.scroll != usize::MAX {
        p_mut.scroll = scroll;
    }
}

// ─── Footer ──────────────────────────────────────────────────────────────────

fn draw_footer(frame: &mut Frame, area: Rect) {
    let keys = [
        ("↑↓/jk", "navigate"),
        ("s",      "start/stop"),
        ("r",      "restart"),
        ("PgUp/Dn","scroll"),
        ("g/G",    "top/end"),
        ("c",      "clear"),
        ("q",      "quit"),
    ];

    let mut spans = vec![Span::raw("  ")];
    for (i, (key, desc)) in keys.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled("  │  ", Style::default().fg(Color::DarkGray)));
        }
        spans.push(Span::styled(
            key.to_string(),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {}", desc),
            Style::default().fg(Color::Gray),
        ));
    }

    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(COLOR_BG_BAR)),
        area,
    );
}
