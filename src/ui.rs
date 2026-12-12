use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph},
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

    if app.show_help {
        draw_help(frame, area);
    }

    if app.show_about {
        draw_about(frame, area);
    }

    if app.show_info {
        draw_info(frame, app, area);
    }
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
        ("i",      "info"),
        ("?",      "help"),
        ("a",      "about"),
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

// ─── Help overlay ────────────────────────────────────────────────────────────

fn draw_help(frame: &mut Frame, area: Rect) {
    let help_lines = vec![
        ("↑ / ↓  or  k / j", "Navigate the script list"),
        ("s",                 "Start or stop the selected script"),
        ("r",                 "Restart the selected script"),
        ("PgUp / PgDn",      "Scroll through output"),
        ("g",                 "Jump to the beginning of output"),
        ("G",                 "Jump to the end (follow mode)"),
        ("c",                 "Clear the output of the selected script"),
        ("i",                 "Show info for the selected script"),
        ("?",                 "Toggle this help screen"),
        ("a",                 "About runme"),
        ("q",                 "Quit (kills all child processes)"),
    ];

    let mut lines: Vec<Line> = vec![Line::raw("")];
    for (key, desc) in &help_lines {
        lines.push(Line::from(vec![
            Span::styled(
                format!("  {:20}", key),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
            Span::styled(*desc, Style::default().fg(Color::White)),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        "  Press any key to close",
        Style::default().fg(Color::DarkGray),
    )));

    let height = lines.len() as u16 + 2;
    let width = 54;
    let x = area.width.saturating_sub(width) / 2;
    let y = area.height.saturating_sub(height) / 2;
    let popup = Rect::new(x, y, width.min(area.width), height.min(area.height));

    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .title(Span::styled(
                    " Help ",
                    Style::default().fg(COLOR_ACCENT).add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .style(Style::default().bg(Color::Rgb(30, 30, 45))),
        ),
        popup,
    );
}

// ─── About overlay ───────────────────────────────────────────────────────────

fn draw_about(frame: &mut Frame, area: Rect) {
    let lines = vec![
        Line::raw(""),
        Line::from(Span::styled(
            "  runme v0.1.0",
            Style::default().fg(COLOR_ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
        Line::from(Span::styled(
            "  A lightweight TUI process manager.",
            Style::default().fg(Color::White),
        )),
        Line::from(Span::styled(
            "  Define your scripts in a TOML file and",
            Style::default().fg(Color::White),
        )),
        Line::from(Span::styled(
            "  manage them from a single dashboard.",
            Style::default().fg(Color::White),
        )),
        Line::raw(""),
        Line::from(vec![
            Span::styled("  Features: ", Style::default().fg(Color::Yellow)),
            Span::styled(
                "auto-restart, timeouts, blackout",
                Style::default().fg(Color::Gray),
            ),
        ]),
        Line::from(Span::styled(
            "  windows, live output, and more.",
            Style::default().fg(Color::Gray),
        )),
        Line::raw(""),
        Line::from(vec![
            Span::styled("  GitHub:  ", Style::default().fg(Color::Yellow)),
            Span::styled(
                "github.com/jimmyalcala/runme",
                Style::default().fg(Color::White),
            ),
        ]),
        Line::from(vec![
            Span::styled("  License: ", Style::default().fg(Color::Yellow)),
            Span::styled("MIT", Style::default().fg(Color::White)),
        ]),
        Line::raw(""),
        Line::from(Span::styled(
            "  Press any key to close",
            Style::default().fg(Color::DarkGray),
        )),
    ];

    let height = lines.len() as u16 + 2;
    let width = 48;
    let x = area.width.saturating_sub(width) / 2;
    let y = area.height.saturating_sub(height) / 2;
    let popup = Rect::new(x, y, width.min(area.width), height.min(area.height));

    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .title(Span::styled(
                    " About ",
                    Style::default().fg(COLOR_ACCENT).add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .style(Style::default().bg(Color::Rgb(30, 30, 45))),
        ),
        popup,
    );
}

// ─── Info overlay ────────────────────────────────────────────────────────────

fn info_row<'a>(label: &'a str, value: String) -> Line<'a> {
    Line::from(vec![
        Span::styled(
            format!("  {:18}", label),
            Style::default().fg(Color::Yellow),
        ),
        Span::styled(value, Style::default().fg(Color::White)),
    ])
}

fn draw_info(frame: &mut Frame, app: &App, area: Rect) {
    let p = &app.processes[app.selected];
    let c = &p.config;

    let (status_text, status_color) = match &p.status {
        Status::Running       => ("running".to_string(),    COLOR_RUNNING),
        Status::Stopped       => ("stopped".to_string(),    COLOR_STOPPED),
        Status::Crashed(code) => (format!("crashed ({})", code), COLOR_CRASHED),
        Status::Restarting(s) => (format!("restarting in {}s", s), COLOR_RESTARTING),
        Status::BlackedOut    => ("blacked out".to_string(), COLOR_BLACKEDOUT),
    };

    let mut lines: Vec<Line> = vec![Line::raw("")];

    // Status with color
    lines.push(Line::from(vec![
        Span::styled(
            format!("  {:18}", "Status:"),
            Style::default().fg(Color::Yellow),
        ),
        Span::styled(status_text, Style::default().fg(status_color).add_modifier(Modifier::BOLD)),
    ]));

    // PID
    let pid_str = p.pid.map(|pid| pid.to_string()).unwrap_or_else(|| "-".to_string());
    lines.push(info_row("PID:", pid_str));

    // Uptime
    if let Some(started) = p.started_at {
        let elapsed = started.elapsed().as_secs();
        let h = elapsed / 3600;
        let m = (elapsed % 3600) / 60;
        let s = elapsed % 60;
        lines.push(info_row("Uptime:", format!("{}h {:02}m {:02}s", h, m, s)));
    }

    lines.push(info_row("Restarts:", p.restart_count.to_string()));

    lines.push(Line::raw(""));

    // Config
    lines.push(info_row("Command:", c.command.clone()));

    if !c.args.is_empty() {
        lines.push(info_row("Args:", c.args.join(" ")));
    }

    let dir = c.working_dir.as_deref().unwrap_or("(current directory)");
    lines.push(info_row("Working dir:", dir.to_string()));

    lines.push(info_row("Autostart:", c.autostart.to_string()));
    lines.push(info_row("Auto-restart:", c.auto_restart.to_string()));
    lines.push(info_row("Restart delay:", format!("{}s", c.restart_delay_secs)));

    if c.timeout_secs > 0 {
        lines.push(info_row("Timeout:", format!("{}s", c.timeout_secs)));
    } else {
        lines.push(info_row("Timeout:", "none".to_string()));
    }

    if !c.blackout.is_empty() {
        let windows: Vec<String> = c.blackout.iter()
            .map(|bw| format!("{} → {}", bw.start, bw.end))
            .collect();
        lines.push(info_row("Blackout:", windows[0].clone()));
        for w in windows.iter().skip(1) {
            lines.push(info_row("", w.clone()));
        }
    } else {
        lines.push(info_row("Blackout:", "none".to_string()));
    }

    // Env: names only. Values are hidden because they often hold secrets.
    if !c.env.is_empty() {
        let mut env_keys: Vec<&String> = c.env.keys().collect();
        env_keys.sort();
        lines.push(info_row("Env:", format!("{}=••••", env_keys[0])));
        for k in env_keys.iter().skip(1) {
            lines.push(info_row("", format!("{}=••••", k)));
        }
    }

    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        "  Press any key to close",
        Style::default().fg(Color::DarkGray),
    )));

    let height = lines.len() as u16 + 2;
    let width = 60;
    let x = area.width.saturating_sub(width) / 2;
    let y = area.height.saturating_sub(height) / 2;
    let popup = Rect::new(x, y, width.min(area.width), height.min(area.height));

    let title = format!(" {} ", c.name);

    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .title(Span::styled(
                    title,
                    Style::default().fg(COLOR_ACCENT).add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .style(Style::default().bg(Color::Rgb(30, 30, 45))),
        ),
        popup,
    );
}
