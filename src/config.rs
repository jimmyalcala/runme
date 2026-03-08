use serde::Deserialize;
use std::collections::HashMap;
use std::fmt;

use chrono::{Datelike, Local, Timelike, Weekday};

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub scripts: Vec<ScriptConfig>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ScriptConfig {
    /// Short name shown in the list (e.g. "scraper")
    pub name: String,

    /// Executable (e.g. "python3", "bash", "/usr/bin/node")
    pub command: String,

    /// Arguments passed to the executable
    #[serde(default)]
    pub args: Vec<String>,

    /// Extra environment variables for this process
    #[serde(default)]
    pub env: HashMap<String, String>,

    /// Start automatically when runme opens
    #[serde(default = "default_true")]
    pub autostart: bool,

    /// Restart automatically when the process crashes
    #[serde(default = "default_true")]
    pub auto_restart: bool,

    /// Seconds to wait before restarting
    #[serde(default = "default_delay")]
    pub restart_delay_secs: u64,

    /// Time windows when the script must NOT run
    #[serde(default)]
    pub blackout: Vec<BlackoutWindow>,

    /// Kill the process if it runs longer than this many seconds (0 = no timeout)
    #[serde(default)]
    pub timeout_secs: u64,

    /// Working directory for the process (default: current directory)
    #[serde(default)]
    pub working_dir: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct BlackoutWindow {
    pub start: String,
    pub end: String,
}

fn default_true() -> bool {
    true
}

fn default_delay() -> u64 {
    5
}

// ─── Blackout logic ────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum BlackoutError {
    InvalidFormat { script: String, value: String, detail: String },
    Overlap { script: String, a: String, b: String },
    ZeroLength { script: String, value: String },
}

impl fmt::Display for BlackoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BlackoutError::InvalidFormat { script, value, detail } => {
                write!(f, "[{}] invalid blackout \"{}\": {}", script, value, detail)
            }
            BlackoutError::Overlap { script, a, b } => {
                write!(f, "[{}] overlapping blackout windows: \"{}\" and \"{}\"", script, a, b)
            }
            BlackoutError::ZeroLength { script, value } => {
                write!(f, "[{}] zero-length blackout window: \"{}\"", script, value)
            }
        }
    }
}

/// Minutes since Monday 00:00 (0..10079)
fn parse_day_time(s: &str) -> Result<u32, String> {
    let parts: Vec<&str> = s.trim().splitn(2, ' ').collect();
    if parts.len() != 2 {
        return Err("expected format \"Day HH:MM\" (e.g. \"Sat 18:00\")".to_string());
    }

    let day = match parts[0].to_lowercase().as_str() {
        "mon" | "monday"    => Weekday::Mon,
        "tue" | "tuesday"   => Weekday::Tue,
        "wed" | "wednesday" => Weekday::Wed,
        "thu" | "thursday"  => Weekday::Thu,
        "fri" | "friday"    => Weekday::Fri,
        "sat" | "saturday"  => Weekday::Sat,
        "sun" | "sunday"    => Weekday::Sun,
        other => return Err(format!("unknown day \"{}\"", other)),
    };

    let time_parts: Vec<&str> = parts[1].split(':').collect();
    if time_parts.len() != 2 {
        return Err("time must be HH:MM".to_string());
    }
    let hour: u32 = time_parts[0].parse().map_err(|_| "invalid hour".to_string())?;
    let minute: u32 = time_parts[1].parse().map_err(|_| "invalid minute".to_string())?;

    if hour > 23 {
        return Err(format!("hour {} out of range (0-23)", hour));
    }
    if minute > 59 {
        return Err(format!("minute {} out of range (0-59)", minute));
    }

    let day_num = day.num_days_from_monday(); // Mon=0 .. Sun=6
    Ok(day_num * 1440 + hour * 60 + minute)
}

struct BlackoutRange {
    start: u32,
    end: u32,
    label: String,
}

impl BlackoutRange {
    /// Check if a given minute-of-week falls within this range.
    /// Handles wrap-around (e.g. Sat 18:00 → Sun 15:00).
    fn contains(&self, minute: u32) -> bool {
        if self.start <= self.end {
            minute >= self.start && minute < self.end
        } else {
            // wraps around the week boundary
            minute >= self.start || minute < self.end
        }
    }

    fn overlaps(&self, other: &BlackoutRange) -> bool {
        // Check by testing if any boundary of one falls inside the other
        self.contains(other.start)
            || self.contains(if other.end == 0 { 10079 } else { other.end - 1 })
            || other.contains(self.start)
            || other.contains(if self.end == 0 { 10079 } else { self.end - 1 })
    }
}

/// Validate all blackout windows in the config. Returns errors if any.
pub fn validate_blackouts(config: &Config) -> Vec<BlackoutError> {
    let mut errors = Vec::new();

    for script in &config.scripts {
        let mut ranges: Vec<BlackoutRange> = Vec::new();

        for bw in &script.blackout {
            let start = match parse_day_time(&bw.start) {
                Ok(v) => v,
                Err(detail) => {
                    errors.push(BlackoutError::InvalidFormat {
                        script: script.name.clone(),
                        value: bw.start.clone(),
                        detail,
                    });
                    continue;
                }
            };

            let end = match parse_day_time(&bw.end) {
                Ok(v) => v,
                Err(detail) => {
                    errors.push(BlackoutError::InvalidFormat {
                        script: script.name.clone(),
                        value: bw.end.clone(),
                        detail,
                    });
                    continue;
                }
            };

            if start == end {
                errors.push(BlackoutError::ZeroLength {
                    script: script.name.clone(),
                    value: format!("{} → {}", bw.start, bw.end),
                });
                continue;
            }

            let label = format!("{} → {}", bw.start, bw.end);
            let range = BlackoutRange { start, end, label };

            for existing in &ranges {
                if range.overlaps(existing) {
                    errors.push(BlackoutError::Overlap {
                        script: script.name.clone(),
                        a: existing.label.clone(),
                        b: range.label.clone(),
                    });
                }
            }

            ranges.push(range);
        }
    }

    errors
}

/// Check if a given minute-of-week falls within any blackout window for a script.
fn is_in_blackout_at(script: &ScriptConfig, current_minute: u32) -> bool {
    for bw in &script.blackout {
        let start = match parse_day_time(&bw.start) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let end = match parse_day_time(&bw.end) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let range = BlackoutRange {
            start,
            end,
            label: String::new(),
        };

        if range.contains(current_minute) {
            return true;
        }
    }

    false
}

/// Check if the current time falls within any blackout window for a script.
pub fn is_in_blackout(script: &ScriptConfig) -> bool {
    if script.blackout.is_empty() {
        return false;
    }

    let now = Local::now();
    let day_num = now.weekday().num_days_from_monday();
    let current_minute = day_num * 1440 + now.hour() * 60 + now.minute();

    is_in_blackout_at(script, current_minute)
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_script(blackout: Vec<BlackoutWindow>) -> ScriptConfig {
        ScriptConfig {
            name: "test".to_string(),
            command: "echo".to_string(),
            args: vec![],
            env: HashMap::new(),
            autostart: true,
            auto_restart: true,
            restart_delay_secs: 5,
            blackout,
            timeout_secs: 0,
            working_dir: None,
        }
    }

    fn bw(start: &str, end: &str) -> BlackoutWindow {
        BlackoutWindow {
            start: start.to_string(),
            end: end.to_string(),
        }
    }

    // ─── Config parsing & defaults ────────────────────────────────────

    #[test]
    fn parse_toml_all_fields() {
        let toml_str = r#"
            [[scripts]]
            name = "api"
            command = "python3"
            args = ["server.py", "--port=8080"]
            autostart = false
            auto_restart = false
            restart_delay_secs = 10
            [scripts.env]
            DB_URL = "postgres://localhost/mydb"
            SECRET = "abc123"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let s = &config.scripts[0];
        assert_eq!(s.name, "api");
        assert_eq!(s.command, "python3");
        assert_eq!(s.args, vec!["server.py", "--port=8080"]);
        assert!(!s.autostart);
        assert!(!s.auto_restart);
        assert_eq!(s.restart_delay_secs, 10);
        assert_eq!(s.env.get("DB_URL").unwrap(), "postgres://localhost/mydb");
        assert_eq!(s.env.get("SECRET").unwrap(), "abc123");
    }

    #[test]
    fn parse_toml_defaults() {
        let toml_str = r#"
            [[scripts]]
            name = "minimal"
            command = "echo"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let s = &config.scripts[0];
        assert_eq!(s.name, "minimal");
        assert_eq!(s.command, "echo");
        assert!(s.args.is_empty());
        assert!(s.env.is_empty());
        assert!(s.autostart);          // default: true
        assert!(s.auto_restart);       // default: true
        assert_eq!(s.restart_delay_secs, 5); // default: 5
        assert!(s.blackout.is_empty()); // default: []
    }

    #[test]
    fn parse_toml_multiple_scripts() {
        let toml_str = r#"
            [[scripts]]
            name = "a"
            command = "echo"

            [[scripts]]
            name = "b"
            command = "bash"
            args = ["-c", "sleep 10"]

            [[scripts]]
            name = "c"
            command = "node"
            autostart = false
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts.len(), 3);
        assert_eq!(config.scripts[0].name, "a");
        assert_eq!(config.scripts[1].name, "b");
        assert_eq!(config.scripts[1].args, vec!["-c", "sleep 10"]);
        assert_eq!(config.scripts[2].name, "c");
        assert!(!config.scripts[2].autostart);
    }

    #[test]
    fn parse_toml_empty_scripts() {
        let toml_str = r#"
            scripts = []
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert!(config.scripts.is_empty());
    }

    #[test]
    fn parse_toml_empty_env() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            [scripts.env]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert!(config.scripts[0].env.is_empty());
    }

    #[test]
    fn parse_toml_empty_args() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            args = []
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert!(config.scripts[0].args.is_empty());
    }

    #[test]
    fn parse_toml_missing_name_fails() {
        let toml_str = r#"
            [[scripts]]
            command = "echo"
        "#;
        assert!(toml::from_str::<Config>(toml_str).is_err());
    }

    #[test]
    fn parse_toml_missing_command_fails() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
        "#;
        assert!(toml::from_str::<Config>(toml_str).is_err());
    }

    #[test]
    fn parse_toml_override_defaults_explicitly() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            autostart = true
            auto_restart = true
            restart_delay_secs = 5
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let s = &config.scripts[0];
        assert!(s.autostart);
        assert!(s.auto_restart);
        assert_eq!(s.restart_delay_secs, 5);
    }

    #[test]
    fn parse_toml_zero_restart_delay() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            restart_delay_secs = 0
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts[0].restart_delay_secs, 0);
    }

    #[test]
    fn parse_toml_env_with_special_chars() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            [scripts.env]
            URL = "postgres://user:p@ss@localhost:5432/db?ssl=true"
            PATH_EXTRA = "/usr/local/bin:/opt/bin"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(
            config.scripts[0].env.get("URL").unwrap(),
            "postgres://user:p@ss@localhost:5432/db?ssl=true"
        );
        assert_eq!(
            config.scripts[0].env.get("PATH_EXTRA").unwrap(),
            "/usr/local/bin:/opt/bin"
        );
    }

    // ─── parse_day_time ────────────────────────────────────────────────

    #[test]
    fn parse_day_time_valid() {
        // Mon 00:00 = 0
        assert_eq!(parse_day_time("Mon 00:00").unwrap(), 0);
        // Mon 01:30 = 90
        assert_eq!(parse_day_time("Mon 01:30").unwrap(), 90);
        // Tue 00:00 = 1440
        assert_eq!(parse_day_time("Tue 00:00").unwrap(), 1440);
        // Sun 23:59 = 6*1440 + 23*60 + 59 = 10079
        assert_eq!(parse_day_time("Sun 23:59").unwrap(), 10079);
        // Full day names
        assert_eq!(parse_day_time("Monday 12:00").unwrap(), 720);
        assert_eq!(parse_day_time("Saturday 18:00").unwrap(), 5 * 1440 + 18 * 60);
    }

    #[test]
    fn parse_day_time_case_insensitive() {
        assert_eq!(parse_day_time("MON 10:00").unwrap(), 600);
        assert_eq!(parse_day_time("sat 08:30").unwrap(), 5 * 1440 + 8 * 60 + 30);
    }

    #[test]
    fn parse_day_time_invalid_day() {
        assert!(parse_day_time("Xyz 10:00").is_err());
    }

    #[test]
    fn parse_day_time_invalid_time() {
        assert!(parse_day_time("Mon 25:00").is_err());
        assert!(parse_day_time("Mon 10:60").is_err());
        assert!(parse_day_time("Mon abc").is_err());
        assert!(parse_day_time("Mon").is_err());
    }

    #[test]
    fn parse_day_time_missing_parts() {
        assert!(parse_day_time("").is_err());
        assert!(parse_day_time("10:00").is_err());
    }

    // ─── BlackoutRange::contains ───────────────────────────────────────

    #[test]
    fn contains_normal_range() {
        let range = BlackoutRange {
            start: 100,
            end: 200,
            label: String::new(),
        };
        assert!(!range.contains(99));
        assert!(range.contains(100));
        assert!(range.contains(150));
        assert!(!range.contains(200)); // end is exclusive
        assert!(!range.contains(201));
    }

    #[test]
    fn contains_wrap_around() {
        // Sat 22:00 (8040) → Mon 06:00 (360) wraps around Sunday
        let range = BlackoutRange {
            start: 8040,
            end: 360,
            label: String::new(),
        };
        assert!(range.contains(8040)); // Sat 22:00
        assert!(range.contains(9000)); // Sun midday
        assert!(range.contains(0));    // Mon 00:00
        assert!(range.contains(359));  // Mon 05:59
        assert!(!range.contains(360)); // Mon 06:00 — end is exclusive
        assert!(!range.contains(5000)); // Wed — outside
    }

    // ─── BlackoutRange::overlaps ───────────────────────────────────────

    #[test]
    fn overlaps_fully_contained() {
        let a = BlackoutRange { start: 100, end: 500, label: "a".into() };
        let b = BlackoutRange { start: 200, end: 300, label: "b".into() };
        assert!(a.overlaps(&b));
        assert!(b.overlaps(&a));
    }

    #[test]
    fn overlaps_partial() {
        let a = BlackoutRange { start: 100, end: 300, label: "a".into() };
        let b = BlackoutRange { start: 200, end: 400, label: "b".into() };
        assert!(a.overlaps(&b));
        assert!(b.overlaps(&a));
    }

    #[test]
    fn no_overlap_adjacent() {
        let a = BlackoutRange { start: 100, end: 200, label: "a".into() };
        let b = BlackoutRange { start: 200, end: 300, label: "b".into() };
        assert!(!a.overlaps(&b));
        assert!(!b.overlaps(&a));
    }

    #[test]
    fn no_overlap_separate() {
        let a = BlackoutRange { start: 100, end: 200, label: "a".into() };
        let b = BlackoutRange { start: 500, end: 600, label: "b".into() };
        assert!(!a.overlaps(&b));
        assert!(!b.overlaps(&a));
    }

    // ─── validate_blackouts ────────────────────────────────────────────

    #[test]
    fn validate_valid_config() {
        let config = Config {
            scripts: vec![make_script(vec![
                bw("Sat 18:00", "Sun 15:00"),
                bw("Wed 02:00", "Wed 06:00"),
            ])],
        };
        assert!(validate_blackouts(&config).is_empty());
    }

    #[test]
    fn validate_no_blackouts() {
        let config = Config {
            scripts: vec![make_script(vec![])],
        };
        assert!(validate_blackouts(&config).is_empty());
    }

    #[test]
    fn validate_invalid_day() {
        let config = Config {
            scripts: vec![make_script(vec![bw("Xyz 10:00", "Mon 12:00")])],
        };
        let errors = validate_blackouts(&config);
        assert_eq!(errors.len(), 1);
        assert!(matches!(&errors[0], BlackoutError::InvalidFormat { .. }));
    }

    #[test]
    fn validate_invalid_time() {
        let config = Config {
            scripts: vec![make_script(vec![bw("Mon 25:00", "Mon 12:00")])],
        };
        let errors = validate_blackouts(&config);
        assert_eq!(errors.len(), 1);
        assert!(matches!(&errors[0], BlackoutError::InvalidFormat { .. }));
    }

    #[test]
    fn validate_zero_length() {
        let config = Config {
            scripts: vec![make_script(vec![bw("Mon 10:00", "Mon 10:00")])],
        };
        let errors = validate_blackouts(&config);
        assert_eq!(errors.len(), 1);
        assert!(matches!(&errors[0], BlackoutError::ZeroLength { .. }));
    }

    #[test]
    fn validate_overlap() {
        let config = Config {
            scripts: vec![make_script(vec![
                bw("Sat 10:00", "Sat 20:00"),
                bw("Sat 15:00", "Sun 02:00"),
            ])],
        };
        let errors = validate_blackouts(&config);
        assert_eq!(errors.len(), 1);
        assert!(matches!(&errors[0], BlackoutError::Overlap { .. }));
    }

    #[test]
    fn validate_multiple_errors() {
        let config = Config {
            scripts: vec![make_script(vec![
                bw("Xyz 10:00", "Mon 12:00"), // invalid day
                bw("Mon 10:00", "Mon 10:00"), // zero length
            ])],
        };
        let errors = validate_blackouts(&config);
        assert_eq!(errors.len(), 2);
    }

    // ─── is_in_blackout_at ─────────────────────────────────────────────

    #[test]
    fn blackout_check_inside_window() {
        // Sat 18:00 = 5*1440 + 18*60 = 8280
        // Sun 15:00 = 6*1440 + 15*60 = 9540
        let script = make_script(vec![bw("Sat 18:00", "Sun 15:00")]);
        // Sat 20:00 = 8400 — inside
        assert!(is_in_blackout_at(&script, 8400));
        // Sun 10:00 = 9000 — inside
        assert!(is_in_blackout_at(&script, 9000));
    }

    #[test]
    fn blackout_check_outside_window() {
        let script = make_script(vec![bw("Sat 18:00", "Sun 15:00")]);
        // Mon 10:00 = 600 — outside
        assert!(!is_in_blackout_at(&script, 600));
        // Sat 17:59 = 8279 — just before
        assert!(!is_in_blackout_at(&script, 8279));
        // Sun 15:00 = 9540 — end is exclusive
        assert!(!is_in_blackout_at(&script, 9540));
    }

    #[test]
    fn blackout_check_no_windows() {
        let script = make_script(vec![]);
        assert!(!is_in_blackout(&script));
    }

    #[test]
    fn blackout_check_multiple_windows() {
        let script = make_script(vec![
            bw("Sat 18:00", "Sun 15:00"),
            bw("Wed 02:00", "Wed 06:00"),
        ]);
        // Wed 03:00 = 2*1440 + 3*60 = 3060 — inside second window
        assert!(is_in_blackout_at(&script, 3060));
        // Wed 07:00 = 2*1440 + 7*60 = 3300 — outside
        assert!(!is_in_blackout_at(&script, 3300));
    }

    #[test]
    fn blackout_wrap_around_week() {
        // Sun 22:00 → Mon 06:00 wraps around the week boundary
        let script = make_script(vec![bw("Sun 22:00", "Mon 06:00")]);
        // Sun 23:00 = 6*1440 + 23*60 = 10020 — inside
        assert!(is_in_blackout_at(&script, 10020));
        // Mon 03:00 = 180 — inside (wrapped)
        assert!(is_in_blackout_at(&script, 180));
        // Mon 06:00 = 360 — end exclusive, outside
        assert!(!is_in_blackout_at(&script, 360));
        // Sun 21:00 = 9900 — before start, outside
        assert!(!is_in_blackout_at(&script, 9900));
    }

    // ─── TOML deserialization ──────────────────────────────────────────

    #[test]
    fn parse_toml_with_blackout() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            blackout = [
                { start = "Sat 18:00", end = "Sun 15:00" },
                { start = "Wed 02:00", end = "Wed 06:00" },
            ]
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts[0].blackout.len(), 2);
        assert_eq!(config.scripts[0].blackout[0].start, "Sat 18:00");
        assert_eq!(config.scripts[0].blackout[1].end, "Wed 06:00");
    }

    // ─── Edge cases: parse_day_time ───────────────────────────────────

    #[test]
    fn parse_day_time_with_leading_trailing_whitespace() {
        assert!(parse_day_time("  Sat 18:00  ").is_ok());
    }

    #[test]
    fn parse_day_time_all_days() {
        let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        for (i, day) in days.iter().enumerate() {
            let result = parse_day_time(&format!("{} 00:00", day)).unwrap();
            assert_eq!(result, i as u32 * 1440);
        }
    }

    #[test]
    fn parse_day_time_boundary_values() {
        // hour 23, minute 59 — max valid
        assert!(parse_day_time("Mon 23:59").is_ok());
        // hour 0, minute 0 — min valid
        assert!(parse_day_time("Mon 00:00").is_ok());
        // hour 24 — invalid
        assert!(parse_day_time("Mon 24:00").is_err());
    }

    // ─── Edge cases: contains at exact boundaries ──────────────────────

    #[test]
    fn blackout_check_at_exact_start() {
        // Sat 18:00 = 8280
        let script = make_script(vec![bw("Sat 18:00", "Sun 15:00")]);
        assert!(is_in_blackout_at(&script, 8280)); // exact start — inside
    }

    #[test]
    fn blackout_check_at_exact_end() {
        // Sun 15:00 = 9540
        let script = make_script(vec![bw("Sat 18:00", "Sun 15:00")]);
        assert!(!is_in_blackout_at(&script, 9540)); // exact end — outside (exclusive)
    }

    // ─── Edge case: nearly full-week blackout ──────────────────────────

    #[test]
    fn blackout_nearly_full_week() {
        // Mon 00:00 (0) → Sun 23:00 (10020) — almost the entire week
        let script = make_script(vec![bw("Mon 00:00", "Sun 23:00")]);
        assert!(is_in_blackout_at(&script, 0));      // Mon 00:00 — inside
        assert!(is_in_blackout_at(&script, 5000));    // midweek — inside
        assert!(!is_in_blackout_at(&script, 10020));  // Sun 23:00 — end, outside
        assert!(!is_in_blackout_at(&script, 10079));  // Sun 23:59 — outside
    }

    // ─── Edge case: overlaps with wrap-around ──────────────────────────

    #[test]
    fn overlaps_both_wrap_around() {
        // Range A: Sat 20:00 → Mon 02:00 (wraps)
        // Range B: Sun 10:00 → Tue 06:00 (wraps)
        // These overlap on Sunday
        let a = BlackoutRange {
            start: 5 * 1440 + 20 * 60, // 8400
            end: 0 * 1440 + 2 * 60,    // 120
            label: "a".into(),
        };
        let b = BlackoutRange {
            start: 6 * 1440 + 10 * 60, // 9240
            end: 1 * 1440 + 6 * 60,    // 1800
            label: "b".into(),
        };
        assert!(a.overlaps(&b));
        assert!(b.overlaps(&a));
    }

    #[test]
    fn overlaps_one_wraps_one_normal() {
        // Range A: Sat 22:00 → Mon 06:00 (wraps)
        // Range B: Sun 10:00 → Sun 20:00 (normal, inside the wrap)
        let a = BlackoutRange {
            start: 5 * 1440 + 22 * 60, // 8640 (Sat 22:00, but actually recalc: 5*1440=7200 + 22*60=1320 = 8520)
            end: 0 * 1440 + 6 * 60,    // 360
            label: "a".into(),
        };
        let b = BlackoutRange {
            start: 6 * 1440 + 10 * 60, // 9240
            end: 6 * 1440 + 20 * 60,   // 9360 (Sun 20:00, but 6*1440=8640+20*60=1200 = 9840)
            label: "b".into(),
        };
        assert!(a.overlaps(&b));
        assert!(b.overlaps(&a));
    }

    // ─── Edge case: multiple scripts validation ────────────────────────

    #[test]
    fn validate_multiple_scripts_independent() {
        let mut script_ok = make_script(vec![bw("Mon 10:00", "Mon 12:00")]);
        script_ok.name = "good".to_string();

        let mut script_bad = make_script(vec![bw("Xyz 10:00", "Mon 12:00")]);
        script_bad.name = "bad".to_string();

        let config = Config {
            scripts: vec![script_ok, script_bad],
        };
        let errors = validate_blackouts(&config);
        assert_eq!(errors.len(), 1);
        // Error should reference the "bad" script
        match &errors[0] {
            BlackoutError::InvalidFormat { script, .. } => assert_eq!(script, "bad"),
            _ => panic!("expected InvalidFormat"),
        }
    }

    // ─── Edge case: invalid end time in validation ─────────────────────

    #[test]
    fn validate_invalid_end_time() {
        let config = Config {
            scripts: vec![make_script(vec![bw("Mon 10:00", "Mon 25:00")])],
        };
        let errors = validate_blackouts(&config);
        assert_eq!(errors.len(), 1);
        assert!(matches!(&errors[0], BlackoutError::InvalidFormat { .. }));
    }

    // ─── Edge case: blackout with invalid window is skipped at runtime ─

    #[test]
    fn blackout_invalid_window_skipped_at_runtime() {
        // is_in_blackout_at should skip unparseable windows gracefully
        let script = make_script(vec![
            bw("Xyz 10:00", "Mon 12:00"), // invalid — skipped
            bw("Mon 10:00", "Mon 14:00"), // valid
        ]);
        // Mon 12:00 = 720 — inside the valid window
        assert!(is_in_blackout_at(&script, 720));
        // Mon 08:00 = 480 — outside both
        assert!(!is_in_blackout_at(&script, 480));
    }

    // ─── BlackoutError::Display ────────────────────────────────────────

    #[test]
    fn error_display_invalid_format() {
        let err = BlackoutError::InvalidFormat {
            script: "api".into(),
            value: "Xyz 10:00".into(),
            detail: "unknown day".into(),
        };
        let msg = format!("{}", err);
        assert!(msg.contains("[api]"));
        assert!(msg.contains("Xyz 10:00"));
        assert!(msg.contains("unknown day"));
    }

    #[test]
    fn error_display_overlap() {
        let err = BlackoutError::Overlap {
            script: "worker".into(),
            a: "Mon 10:00 → Mon 20:00".into(),
            b: "Mon 15:00 → Mon 22:00".into(),
        };
        let msg = format!("{}", err);
        assert!(msg.contains("[worker]"));
        assert!(msg.contains("overlapping"));
    }

    #[test]
    fn error_display_zero_length() {
        let err = BlackoutError::ZeroLength {
            script: "test".into(),
            value: "Mon 10:00 → Mon 10:00".into(),
        };
        let msg = format!("{}", err);
        assert!(msg.contains("[test]"));
        assert!(msg.contains("zero-length"));
    }

    // ─── TOML deserialization ──────────────────────────────────────────

    #[test]
    fn parse_toml_without_blackout() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert!(config.scripts[0].blackout.is_empty());
    }

    // ─── Timeout config parsing ────────────────────────────────────────

    #[test]
    fn parse_toml_with_timeout() {
        let toml_str = r#"
            [[scripts]]
            name = "job"
            command = "python3"
            args = ["task.py"]
            timeout_secs = 300
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts[0].timeout_secs, 300);
    }

    #[test]
    fn parse_toml_timeout_default_zero() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts[0].timeout_secs, 0);
    }

    #[test]
    fn parse_toml_timeout_zero_explicit() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            timeout_secs = 0
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts[0].timeout_secs, 0);
    }

    #[test]
    fn parse_toml_timeout_large_value() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            timeout_secs = 86400
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts[0].timeout_secs, 86400); // 24 hours
    }

    #[test]
    fn parse_toml_timeout_with_all_features() {
        let toml_str = r#"
            [[scripts]]
            name = "full"
            command = "python3"
            args = ["job.py"]
            autostart = true
            auto_restart = true
            restart_delay_secs = 10
            timeout_secs = 600
            blackout = [
                { start = "Sat 18:00", end = "Sun 15:00" },
            ]
            [scripts.env]
            MODE = "production"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let s = &config.scripts[0];
        assert_eq!(s.timeout_secs, 600);
        assert_eq!(s.blackout.len(), 1);
        assert_eq!(s.env.get("MODE").unwrap(), "production");
        assert_eq!(s.restart_delay_secs, 10);
    }

    // ─── Working directory config parsing ──────────────────────────────

    #[test]
    fn parse_toml_with_working_dir() {
        let toml_str = r#"
            [[scripts]]
            name = "api"
            command = "python3"
            args = ["server.py"]
            working_dir = "/home/user/projects/api"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(
            config.scripts[0].working_dir.as_deref(),
            Some("/home/user/projects/api")
        );
    }

    #[test]
    fn parse_toml_without_working_dir() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert!(config.scripts[0].working_dir.is_none());
    }

    #[test]
    fn parse_toml_mixed_working_dirs() {
        let toml_str = r#"
            [[scripts]]
            name = "a"
            command = "echo"
            working_dir = "/tmp/a"

            [[scripts]]
            name = "b"
            command = "echo"

            [[scripts]]
            name = "c"
            command = "echo"
            working_dir = "/opt/c"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts[0].working_dir.as_deref(), Some("/tmp/a"));
        assert!(config.scripts[1].working_dir.is_none());
        assert_eq!(config.scripts[2].working_dir.as_deref(), Some("/opt/c"));
    }

    #[test]
    fn parse_toml_working_dir_relative_path() {
        let toml_str = r#"
            [[scripts]]
            name = "test"
            command = "echo"
            working_dir = "./scripts"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.scripts[0].working_dir.as_deref(), Some("./scripts"));
    }

    #[test]
    fn parse_toml_all_features_with_working_dir() {
        let toml_str = r#"
            [[scripts]]
            name = "full"
            command = "python3"
            args = ["job.py"]
            working_dir = "/opt/jobs"
            autostart = true
            auto_restart = true
            restart_delay_secs = 10
            timeout_secs = 600
            blackout = [
                { start = "Sat 18:00", end = "Sun 15:00" },
            ]
            [scripts.env]
            MODE = "production"
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        let s = &config.scripts[0];
        assert_eq!(s.working_dir.as_deref(), Some("/opt/jobs"));
        assert_eq!(s.timeout_secs, 600);
        assert_eq!(s.blackout.len(), 1);
        assert_eq!(s.env.get("MODE").unwrap(), "production");
    }
}
