# CLAUDE.md

## Project Overview

**runme** is a TUI (Terminal User Interface) process manager written in Rust. It replaces tmux session juggling by letting you define processes in a `scripts.toml` file and manage them from an interactive dashboard.

## Build & Run

```bash
cargo build --release        # build optimized binary → target/release/runme
cargo clippy                 # lint
cargo run                    # run in dev mode (uses scripts.toml in cwd)
cargo run -- path/to.toml    # run with custom config
```

## Project Structure

```
src/
  main.rs    — entry point, event loop, keyboard handling
  app.rs     — App state, process spawning, auto-restart logic
  config.rs  — TOML config parsing (ScriptConfig, scripts.toml schema)
  ui.rs      — ratatui rendering (script list, output panel, status bar)
```

## Key Dependencies

- **ratatui** (0.29) + **crossterm** (0.28) — TUI rendering
- **serde** + **toml** — config parsing
- **chrono** — timestamps in output

## Architecture

- `App` holds all state: script configs, child processes, output buffers, selected index
- Communication between threads uses `mpsc` channels (`AppEvent` enum)
- Each spawned process gets two reader threads (stdout + stderr) that send `AppEvent::Output` messages
- The main loop polls events with `recv_timeout(50ms)` and redraws the UI each tick

## Configuration

Scripts are defined in `scripts.toml` with fields: `name`, `command`, `args`, `env`, `autostart`, `auto_restart`, `restart_delay_secs`, `blackout`.

## Blackout Windows

- Defined per-script as `blackout = [{ start = "Day HH:MM", end = "Day HH:MM" }]`
- Validated on startup in `config::validate_blackouts()` (format, overlaps, zero-length)
- Runtime check via `config::is_in_blackout()` — called in `spawn_process()` and `tick()`
- Status: `Status::BlackedOut` — shown as `⊘` magenta in UI

## Code Conventions

- Run `cargo clippy` before committing — keep it warning-free
- Use `map_while(Result::ok)` instead of `flatten()` on `lines()` iterators
- Prefix unused match bindings with `_`
