use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::event::{self, KeyCode, KeyEventKind};

use crate::config::{self, ScriptConfig};

pub const MAX_LINES: usize = 1000;

// ─── Process status ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Running,
    Stopped,
    Crashed(i32),
    Restarting(u64),
    BlackedOut,
}

pub struct ManagedProcess {
    pub config: ScriptConfig,
    pub status: Status,
    pub child: Option<Child>,
    pub output: VecDeque<String>,
    pub scroll: usize, // usize::MAX = follow end
    pub restart_at: Option<Instant>,
    pub restart_count: u32,
    pub pid: Option<u32>,
    pub started_at: Option<Instant>,
}

// ─── Internal events ─────────────────────────────────────────────────────────

pub enum AppEvent {
    Output(usize, String),
    Key(crossterm::event::KeyEvent),
    Tick,
}

// ─── App state ───────────────────────────────────────────────────────────────

pub struct App {
    pub processes: Vec<ManagedProcess>,
    pub selected: usize,
    pub tx: Sender<AppEvent>,
    pub rx: Receiver<AppEvent>,
    pub should_quit: bool,
    pub viewport_height: usize,
    pub show_help: bool,
    pub show_about: bool,
    pub show_info: bool,
}

impl App {
    pub fn new(configs: Vec<ScriptConfig>) -> Self {
        let (tx, rx) = channel();

        // Keyboard thread
        let tx_key = tx.clone();
        thread::spawn(move || loop {
            if event::poll(Duration::from_millis(50)).unwrap_or(false) {
                if let Ok(event::Event::Key(k)) = event::read() {
                    if tx_key.send(AppEvent::Key(k)).is_err() {
                        break;
                    }
                }
            }
        });

        // Tick thread — checks process status every 250ms
        let tx_tick = tx.clone();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(250));
            if tx_tick.send(AppEvent::Tick).is_err() {
                break;
            }
        });

        let processes = configs
            .into_iter()
            .map(|c| ManagedProcess {
                config: c,
                status: Status::Stopped,
                child: None,
                output: VecDeque::new(),
                scroll: usize::MAX,
                restart_at: None,
                restart_count: 0,
                pid: None,
                started_at: None,
            })
            .collect();

        App {
            processes,
            selected: 0,
            tx,
            rx,
            should_quit: false,
            viewport_height: 20,
            show_help: false,
            show_about: false,
            show_info: false,
        }
    }

    // ─── Autostart ───────────────────────────────────────────────────────

    pub fn autostart(&mut self) {
        for i in 0..self.processes.len() {
            if self.processes[i].config.autostart {
                self.spawn_process(i);
            }
        }
    }

    // ─── Spawn a process ─────────────────────────────────────────────────

    pub fn spawn_process(&mut self, id: usize) {
        let c = &self.processes[id].config;

        if config::is_in_blackout(c) {
            self.processes[id].status = Status::BlackedOut;
            self.processes[id].restart_at = None;
            self.log(id, "⊘  Blackout window active — not starting".to_string());
            return;
        }

        let mut cmd = Command::new(&c.command);
        cmd.args(&c.args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if let Some(ref dir) = c.working_dir {
            cmd.current_dir(dir);
        }

        for (k, v) in &c.env {
            cmd.env(k, v);
        }

        match cmd.spawn() {
            Ok(mut child) => {
                let pid = child.id();

                if let Some(out) = child.stdout.take() {
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        for line in BufReader::new(out).lines().map_while(Result::ok) {
                            if tx.send(AppEvent::Output(id, line)).is_err() {
                                break;
                            }
                        }
                    });
                }

                if let Some(err) = child.stderr.take() {
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        for line in BufReader::new(err).lines().map_while(Result::ok) {
                            if tx
                                .send(AppEvent::Output(id, format!("[stderr] {}", line)))
                                .is_err()
                            {
                                break;
                            }
                        }
                    });
                }

                self.processes[id].child = Some(child);
                self.processes[id].status = Status::Running;
                self.processes[id].restart_at = None;
                self.processes[id].pid = Some(pid);
                self.processes[id].started_at = Some(Instant::now());
                self.log(id, format!("▶  Started  (pid {})", pid));
            }
            Err(e) => {
                self.processes[id].status = Status::Crashed(-1);
                self.log(id, format!("✖  Failed to start: {}", e));
            }
        }
    }

    // ─── Stop a process ──────────────────────────────────────────────────

    pub fn stop_process(&mut self, id: usize) {
        if let Some(ref mut c) = self.processes[id].child {
            let _ = c.kill();
        }
        self.processes[id].child = None;
        self.processes[id].status = Status::Stopped;
        self.processes[id].restart_at = None;
        self.processes[id].pid = None;
        self.processes[id].started_at = None;
        self.log(id, "■  Stopped".to_string());
    }

    // ─── Restart a process ───────────────────────────────────────────────

    pub fn restart_process(&mut self, id: usize) {
        self.log(id, "↺  Restarting...".to_string());
        self.stop_process(id);
        self.spawn_process(id);
    }

    // ─── Tick: check if any process died ─────────────────────────────────

    pub fn tick(&mut self) {
        for i in 0..self.processes.len() {
            let in_blackout = config::is_in_blackout(&self.processes[i].config);

            // Stop running processes that enter a blackout window
            if self.processes[i].status == Status::Running && in_blackout {
                self.stop_process(i);
                self.processes[i].status = Status::BlackedOut;
                self.log(i, "⊘  Blackout window started — process stopped".to_string());
                continue;
            }

            // Cancel pending restarts during blackout
            if in_blackout && self.processes[i].restart_at.is_some() {
                self.processes[i].restart_at = None;
                self.processes[i].status = Status::BlackedOut;
                self.log(i, "⊘  Blackout window active — restart cancelled".to_string());
                continue;
            }

            // Resume when blackout ends
            if self.processes[i].status == Status::BlackedOut && !in_blackout {
                self.log(i, "✔  Blackout window ended".to_string());
                if self.processes[i].config.autostart {
                    self.spawn_process(i);
                } else {
                    self.processes[i].status = Status::Stopped;
                }
                continue;
            }

            // Kill process if it exceeded its timeout
            if self.processes[i].status == Status::Running {
                let timeout = self.processes[i].config.timeout_secs;
                if timeout > 0 {
                    if let Some(started) = self.processes[i].started_at {
                        if started.elapsed() >= Duration::from_secs(timeout) {
                            self.log(
                                i,
                                format!("⏱  Timeout ({}s exceeded) — killing process", timeout),
                            );
                            if let Some(ref mut c) = self.processes[i].child {
                                let _ = c.kill();
                            }
                            self.processes[i].child = None;
                            self.processes[i].pid = None;
                            self.processes[i].started_at = None;
                            self.processes[i].status = Status::Crashed(-1);
                            self.processes[i].restart_count += 1;

                            if self.processes[i].config.auto_restart {
                                let delay = self.processes[i].config.restart_delay_secs;
                                let at = Instant::now() + Duration::from_secs(delay);
                                self.processes[i].restart_at = Some(at);
                                self.processes[i].status = Status::Restarting(delay);
                                self.log(i, format!("↺  Restarting in {}s...", delay));
                            }
                            continue;
                        }
                    }
                }
            }

            if self.processes[i].status == Status::Running {
                let exit_code = self.processes[i]
                    .child
                    .as_mut()
                    .and_then(|c| c.try_wait().ok().flatten())
                    .map(|s| s.code().unwrap_or(-1));

                if let Some(code) = exit_code {
                    self.processes[i].child = None;
                    self.processes[i].pid = None;
                    self.processes[i].restart_count += 1;

                    let auto_restart = self.processes[i].config.auto_restart;
                    let delay = self.processes[i].config.restart_delay_secs;

                    if auto_restart {
                        let at = Instant::now() + Duration::from_secs(delay);
                        self.processes[i].restart_at = Some(at);
                        self.processes[i].status = Status::Restarting(delay);
                        self.log(
                            i,
                            format!("✖  Exited (code {}). Restarting in {}s...", code, delay),
                        );
                    } else {
                        self.processes[i].status = Status::Crashed(code);
                        self.log(i, format!("✖  Exited (code {})", code));
                    }
                }
            }

            if let Some(at) = self.processes[i].restart_at {
                let now = Instant::now();
                if now >= at {
                    self.processes[i].restart_at = None;
                    self.spawn_process(i);
                } else {
                    let secs_left = (at - now).as_secs() + 1;
                    self.processes[i].status = Status::Restarting(secs_left);
                }
            }
        }
    }

    // ─── Handle keypresses ───────────────────────────────────────────────

    pub fn handle_key(&mut self, key: crossterm::event::KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }

        if self.show_help {
            self.show_help = false;
            return;
        }

        if self.show_about {
            self.show_about = false;
            return;
        }

        if self.show_info {
            self.show_info = false;
            return;
        }

        let id = self.selected;
        let n = self.processes.len();
        let vh = self.viewport_height;

        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => self.should_quit = true,

            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected > 0 {
                    self.selected -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selected < n - 1 {
                    self.selected += 1;
                }
            }

            KeyCode::Char('r') => self.restart_process(id),

            KeyCode::Char('s') => {
                if self.processes[id].status == Status::Running {
                    self.stop_process(id);
                } else {
                    self.spawn_process(id);
                }
            }

            KeyCode::PageUp => {
                let p = &mut self.processes[self.selected];
                let max = p.output.len().saturating_sub(vh);
                let current = p.scroll.min(max);
                p.scroll = current.saturating_sub(vh / 2);
            }
            KeyCode::PageDown => {
                let p = &mut self.processes[self.selected];
                let max = p.output.len().saturating_sub(vh);
                if p.scroll != usize::MAX {
                    let next = p.scroll.saturating_add(vh / 2);
                    if next >= max {
                        p.scroll = usize::MAX;
                    } else {
                        p.scroll = next;
                    }
                }
            }

            KeyCode::Char('G') => {
                self.processes[self.selected].scroll = usize::MAX;
            }
            KeyCode::Char('g') => {
                self.processes[self.selected].scroll = 0;
            }

            KeyCode::Char('c') => {
                self.processes[self.selected].output.clear();
            }

            KeyCode::Char('?') => {
                self.show_help = true;
            }

            KeyCode::Char('a') => {
                self.show_about = true;
            }

            KeyCode::Char('i') => {
                self.show_info = true;
            }

            _ => {}
        }
    }

    // ─── Add output line ─────────────────────────────────────────────────

    pub fn add_output(&mut self, id: usize, line: String) {
        self.log(id, line);
    }

    // ─── Internal log with timestamp ─────────────────────────────────────

    fn log(&mut self, id: usize, msg: String) {
        let ts = chrono::Local::now().format("%H:%M:%S").to_string();
        let p = &mut self.processes[id];
        p.output.push_back(format!("[{}] {}", ts, msg));
        while p.output.len() > MAX_LINES {
            p.output.pop_front();
        }
    }

    // ─── Kill all processes on exit ──────────────────────────────────────

    pub fn kill_all(&mut self) {
        for p in self.processes.iter_mut() {
            if let Some(ref mut c) = p.child {
                let _ = c.kill();
            }
        }
    }
}
