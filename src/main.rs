mod app;
mod config;
mod ui;

use std::fs;
use std::io;
use std::time::Duration;

use crossterm::{
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};

use app::{App, AppEvent};
use config::{Config, validate_blackouts};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ── Load config ─────────────────────────────────────────────────────────
    let config_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "scripts.toml".to_string());

    let config_str = fs::read_to_string(&config_path).unwrap_or_else(|e| {
        eprintln!("Error reading {}: {}", config_path, e);
        eprintln!("Usage: runme [path/to/scripts.toml]");
        std::process::exit(1);
    });

    let config: Config = toml::from_str(&config_str).unwrap_or_else(|e| {
        eprintln!("Error parsing TOML: {}", e);
        std::process::exit(1);
    });

    if config.scripts.is_empty() {
        eprintln!("No scripts defined in {}", config_path);
        std::process::exit(1);
    }

    // ── Validate blackout windows ─────────────────────────────────────────────
    let blackout_errors = validate_blackouts(&config);
    if !blackout_errors.is_empty() {
        eprintln!("Blackout configuration errors:");
        for err in &blackout_errors {
            eprintln!("  • {}", err);
        }
        std::process::exit(1);
    }

    // ── Init terminal ────────────────────────────────────────────────────────
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.hide_cursor()?;

    // ── Create app and autostart processes ───────────────────────────────────
    let mut app = App::new(config.scripts);
    app.autostart();

    // ── Run event loop ───────────────────────────────────────────────────────
    let result = run_loop(&mut terminal, &mut app);

    // ── Always restore terminal ──────────────────────────────────────────────
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    app.kill_all();

    if let Err(e) = result {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }

    Ok(())
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;

        if let Ok(event) = app.rx.recv_timeout(Duration::from_millis(50)) {
            handle_event(app, event);
        }

        while let Ok(event) = app.rx.try_recv() {
            handle_event(app, event);
        }

        if app.should_quit {
            break;
        }
    }
    Ok(())
}

fn handle_event(app: &mut App, event: AppEvent) {
    match event {
        AppEvent::Output(id, line) => app.add_output(id, line),
        AppEvent::Tick             => app.tick(),
        AppEvent::Key(key)         => app.handle_key(key),
    }
}
