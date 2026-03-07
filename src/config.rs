use serde::Deserialize;
use std::collections::HashMap;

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
}

fn default_true() -> bool {
    true
}

fn default_delay() -> u64 {
    5
}
