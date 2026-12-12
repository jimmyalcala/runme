# runme

A lightweight, interactive TUI process manager for developers and sysadmins. Replace your tmux session juggling with a single dashboard — define your processes in a TOML file, launch `runme`, and manage everything from one terminal.

```
╭─ ◈  runme                            2026-03-06  10:23:45 ─────────────────╮
│                                                                              │
│ ╭─ Scripts ───────╮  ╭─ scraper  ● running  [end] ─────────────────────── ╮│
│ │ ▶ ● scraper     │  │ [10:23:40] ▶  Started  (pid 1234)                  ││
│ │   ● worker      │  │ [10:23:41] Fetching page 1...                       ││
│ │   ● api         │  │ [10:23:42] Fetching page 2...                       ││
│ │   ↺ monitor  3s │  │ [10:23:43] Done. Sleeping 30s...                    ││
│ │   ○ backup      │  │                                                      ││
│ │   ⊘ cleaner     │  │                                                      ││
│ ╰─────────────────╯  ╰──────────────────────────────────────────────────── ╯│
│                                                                              │
│  ↑↓/jk navigate │ s start/stop │ r restart │ PgUp/Dn scroll │ q quit        │
╰──────────────────────────────────────────────────────────────────────────────╯
```

---

## Features

- **Live output panel** — stdout and stderr from each process, streamed in real time
- **Configurable auto-restart** — crashed processes restart automatically after a configurable delay
- **Blackout windows** — define weekly time ranges when a script must NOT run (e.g. maintenance windows, off-peak hours)
- **Process timeout** — automatically kill processes that run longer than a specified duration
- **TOML configuration** — define all your scripts, arguments, environment variables, and scheduling in one file
- **Start / Stop / Restart** any process with a single keypress
- **Scrollable output history** — per-process log buffer (up to 1 000 lines)
- **Visual status indicators** — instantly see which processes are running, stopped, crashed, restarting, or blacked out

---

## Requirements

- [Rust](https://rustup.rs) 1.70 or later

---

## Installation

### From source

```bash
git clone https://github.com/jimmyalcala/runme.git
cd runme
cargo build --release
```

The compiled binary will be at `./target/release/runme`.

### Add to your PATH (optional)

```bash
# Linux / macOS
sudo cp target/release/runme /usr/local/bin/

# Or add to a local bin directory
cp target/release/runme ~/.local/bin/
```

---

## Quick Start

1. Create a `scripts.toml` file in your project directory:

```toml
[[scripts]]
name    = "web-server"
command = "python3"
args    = ["app.py", "--port=8080"]

[[scripts]]
name    = "worker"
command = "node"
args    = ["worker.js"]
```

2. Run it:

```bash
runme
```

That's it. Both processes start automatically and you can monitor, stop, or restart them interactively.

---

## Usage

```bash
# Use scripts.toml in the current directory
runme

# Use a specific config file
runme /path/to/my-config.toml
```

---

## Configuration

All configuration lives in a single TOML file (default: `scripts.toml`).

### Basic example

```toml
[[scripts]]
name        = "api"
command     = "python3"
args        = ["api/server.py", "--port=8080"]
autostart   = true
auto_restart = true
restart_delay_secs = 3
[scripts.env]
DATABASE_URL = "postgres://localhost/mydb"
SECRET_KEY   = "change-me"

[[scripts]]
name        = "backup"
command     = "bash"
args        = ["scripts/backup.sh"]
autostart   = false       # start manually with 's'
auto_restart = false
```

### Per-script options

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `name` | string | *required* | Label shown in the process list |
| `command` | string | *required* | Executable to run (`python3`, `bash`, `node`, etc.) |
| `args` | array of strings | `[]` | Arguments passed to the command |
| `env` | table | `{}` | Additional environment variables for this process |
| `autostart` | bool | `true` | Start automatically when runme launches |
| `auto_restart` | bool | `true` | Restart automatically if the process crashes |
| `restart_delay_secs` | int | `5` | Seconds to wait before auto-restarting |
| `blackout` | array of objects | `[]` | Weekly time windows when the script must NOT run |
| `timeout_secs` | int | `0` | Kill the process after this many seconds (`0` = no timeout) |
| `working_dir` | string | *current dir* | Working directory for the process |

### Working directory

By default, all processes run in the directory where you launched `runme`. You can override this per script with `working_dir`:

```toml
[[scripts]]
name        = "api"
command     = "python3"
args        = ["server.py"]
working_dir = "/home/user/projects/api"

[[scripts]]
name        = "worker"
command     = "node"
args        = ["worker.js"]
# no working_dir — runs in the current directory
```

This is especially useful when you keep all your TOML configs in a central folder and run `runme myproject.toml` from there, while each process needs to run in its own project directory.

### Process timeout

Set `timeout_secs` to automatically kill a process that runs longer than the specified duration. This is useful for batch jobs, scrapers, or any task that should not run indefinitely.

```toml
[[scripts]]
name         = "data-export"
command      = "python3"
args         = ["export.py"]
timeout_secs = 300          # kill after 5 minutes
auto_restart = true         # restart after timeout
restart_delay_secs = 10
```

**Behavior:**
- When the elapsed time exceeds `timeout_secs`, the process is **killed immediately**
- If `auto_restart = true`, the process will restart after `restart_delay_secs`
- The script list shows a countdown (`⏱120s`) next to processes with a timeout
- Set to `0` (default) to disable the timeout

### Blackout windows

Define one or more weekly time windows during which a script will be automatically stopped and prevented from starting. Useful for maintenance windows, off-peak restrictions, or scheduled downtime.

```toml
[[scripts]]
name    = "scraper"
command = "python3"
args    = ["scripts/scraper.py"]
blackout = [
    { start = "Sat 18:00", end = "Sun 15:00" },
    { start = "Wed 02:00", end = "Wed 06:00" },
]
```

**Time format:** `"Day HH:MM"`

Accepted day names (case-insensitive):

| Short | Full |
|-------|------|
| `Mon` | `Monday` |
| `Tue` | `Tuesday` |
| `Wed` | `Wednesday` |
| `Thu` | `Thursday` |
| `Fri` | `Friday` |
| `Sat` | `Saturday` |
| `Sun` | `Sunday` |

**How it works:**

| Event | What happens |
|-------|-------------|
| Blackout starts | Running process is **automatically stopped** |
| Blackout ends | Process **restarts automatically** if `autostart = true` |
| Manual start during blackout | **Blocked** — the process won't start |
| Auto-restart during blackout | **Cancelled** — restart is deferred until the window ends |

**Startup validation:** When runme launches, it validates all blackout configurations and **exits with a clear error** if it finds any of these issues:

- Invalid day names or time formats
- Zero-length windows (start equals end)
- Overlapping windows within the same script

Example error output:

```
Blackout configuration errors:
  • [scraper] invalid blackout "Xyz 18:00": unknown day "xyz"
  • [worker] overlapping blackout windows: "Sat 10:00 → Sat 20:00" and "Sat 15:00 → Sun 02:00"
```

---

## Keyboard shortcuts

| Key | Action |
|-----|--------|
| `↑` / `↓` or `k` / `j` | Navigate the script list |
| `s` | Start / Stop the selected script |
| `r` | Restart the selected script |
| `PgUp` / `PgDn` | Scroll through output |
| `g` | Jump to the beginning of output |
| `G` | Jump to the end (follow mode) |
| `c` | Clear the output of the selected script |
| `i` | Show configuration and runtime info for the selected script |
| `?` | Show help overlay |
| `a` | Show about screen |
| `q` | Quit (kills all child processes) |

---

## Status indicators

| Icon | Color | Meaning |
|------|-------|---------|
| `●` | Green | Running |
| `○` | Gray | Manually stopped |
| `✖` | Red | Exited or crashed |
| `↺` | Yellow | Waiting to auto-restart (shows countdown) |
| `⊘` | Magenta | Blackout window active |

---

## Migrating from tmux

If you currently manage processes like this:

```bash
tmux new-session -d -s scraper  'python3 scraper.py'
tmux new-session -d -s worker   'python3 worker.py --workers=4'
tmux new-session -d -s api      'python3 api.py --port=8080'
```

Create a `scripts.toml` with those same commands and replace the entire setup with:

```bash
runme
```

You get the same process isolation plus live output, auto-restart, blackout scheduling, and interactive controls — all in one terminal.

---

## Why I built this

I run a lot of long-lived processes — scrapers, bots, workers, APIs — and managing them was always the same story: write a `.sh` script for each one, wrap it with `timeout` for safety, hack together `cron` rules for blackout windows, and juggle `tmux` sessions to see what's actually happening. Every new project meant repeating the same boilerplate.

I wanted a single tool where I could declare all my processes in one config file and get auto-restart, timeouts, blackout scheduling, and live output monitoring out of the box — without writing another shell script. So I built `runme`.

---

## Contributing

Contributions are welcome! Feel free to open an issue or submit a pull request.

---

## License

This project is licensed under the [MIT License](LICENSE).
