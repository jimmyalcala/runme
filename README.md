# runme

> Replace your tmux session juggling with an interactive terminal dashboard. Define your processes in a TOML file, run it, and everything starts automatically.

```
╭─ ◈  runme                            2026-03-06  10:23:45 ─────────────────╮
│                                                                              │
│ ╭─ Scripts ───────╮  ╭─ scraper  ● running  [end] ─────────────────────── ╮│
│ │ ▶ ● scraper     │  │ [10:23:40] ▶  Started  (pid 1234)                  ││
│ │   ● worker      │  │ [10:23:41] Fetching page 1...                       ││
│ │   ● api         │  │ [10:23:42] Fetching page 2...                       ││
│ │   ↺ monitor  3s │  │ [10:23:43] Done. Sleeping 30s...                    ││
│ │   ○ backup      │  │                                                      ││
│ │   ● cleaner     │  │                                                      ││
│ ╰─────────────────╯  ╰──────────────────────────────────────────────────── ╯│
│                                                                              │
│  ↑↓/jk navigate │ s start/stop │ r restart │ PgUp/Dn scroll │ q quit        │
╰──────────────────────────────────────────────────────────────────────────────╯
```

---

## Features

- **Live output panel** — stdout and stderr from each process, in real time
- **Configurable auto-restart** — if a process crashes, it restarts automatically after N seconds
- **TOML config** — define all your scripts, arguments, and environment variables in one file
- **Start / Stop / Restart** with a single keypress
- **Scrollable output history** per process
- **Visual status indicators** — green running, gray stopped, red crashed, yellow restarting

---

## Installation

You need [Rust](https://rustup.rs) installed:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Then build the project:

```bash
git clone https://github.com/your-username/runme
cd runme
cargo build --release
```

The binary will be at `./target/release/runme`. You can copy it to `/usr/local/bin` to use it from anywhere:

```bash
sudo cp target/release/runme /usr/local/bin/
```

---

## Configuration

Create a `scripts.toml` file in the directory where you'll run `runme`:

```toml
[[scripts]]
name        = "scraper"
command     = "python3"
args        = ["scripts/scraper.py"]
autostart   = true
auto_restart = true
restart_delay_secs = 5

[[scripts]]
name        = "api"
command     = "python3"
args        = ["api/server.py", "--port=8080"]
autostart   = true
auto_restart = true
restart_delay_secs = 3
[scripts.env]
DATABASE_URL = "postgres://localhost/mydb"
SECRET_KEY   = "my-secret-key"

[[scripts]]
name        = "backup"
command     = "bash"
args        = ["scripts/backup.sh"]
autostart   = false       # start manually with 's'
auto_restart = false
```

### Per-script options

| Field | Type | Description |
|-------|------|-------------|
| `name` | string | Label shown in the process list |
| `command` | string | Executable to run (`python3`, `bash`, `node`, etc.) |
| `args` | array | Arguments passed to the command |
| `env` | table | Additional environment variables |
| `autostart` | bool | Start automatically when runme opens (default: `true`) |
| `auto_restart` | bool | Restart automatically on crash (default: `true`) |
| `restart_delay_secs` | int | Seconds to wait before restarting (default: `5`) |

---

## Usage

```bash
# Uses scripts.toml in the current directory
runme

# Point to a specific config file
runme /etc/my-server/scripts.toml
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
| `q` | Quit (kills all child processes) |

---

## Status indicators

| Indicator | Meaning |
|-----------|---------|
| `●` green | Running |
| `○` gray | Manually stopped |
| `✖` red | Exited or crashed |
| `↺` yellow + seconds | Waiting to restart |

---

## Migrating from tmux

If you currently have something like this on your server:

```bash
tmux new-session -d -s scraper  'python3 scraper.py'
tmux new-session -d -s worker   'python3 worker.py --workers=4'
tmux new-session -d -s api      'python3 api.py --port=8080'
```

Just create a `scripts.toml` with those same commands and replace that entire setup with:

```bash
runme
```

---

## License

MIT
