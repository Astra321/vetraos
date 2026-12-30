use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::diagnostics::log_error;
use crate::vibe_home;

pub const GITHUB_REPO: &str = "Astra321/vetraos";
pub const UPDATE_STATUS_CACHE: &str = "/tmp/vetra-update-status.json";
pub const UPDATE_PROGRESS_FILE: &str = "/tmp/vetra-update-progress.json";
pub const UPDATE_LOG_FILE: &str = "/tmp/vetra-update.log";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdaterConfig {
    #[serde(default = "default_true")]
    pub auto_check: bool,
    #[serde(default = "default_true")]
    pub btrfs_snapshot: bool,
    #[serde(default = "default_true")]
    pub include_apt: bool,
    #[serde(default = "default_true")]
    pub include_flatpak: bool,
}

fn default_true() -> bool {
    true
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            auto_check: true,
            btrfs_snapshot: true,
            include_apt: true,
            include_flatpak: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub checked: bool,
    pub checked_at: String,
    pub current_version: String,
    pub current_commit: String,
    pub latest_commit: String,
    pub latest_date: String,
    pub os_update_available: bool,
    pub commits_behind: usize,
    pub changelog: Vec<String>,
    pub apt_updates: usize,
    pub flatpak_updates: usize,
    pub error: Option<String>,
}

impl UpdateStatus {
    pub fn has_any_update(&self) -> bool {
        self.os_update_available || self.apt_updates > 0 || self.flatpak_updates > 0
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub running: bool,
    pub step: u8,
    pub total_steps: u8,
    pub percent: f32,
    pub label: String,
    pub done: bool,
    pub ok: bool,
    pub log_tail: String,
}

fn updater_config_path() -> PathBuf {
    let dir = vibe_home();
    let _ = fs::create_dir_all(&dir);
    dir.join("updater.json")
}

pub fn load_updater_config() -> UpdaterConfig {
    fs::read_to_string(updater_config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_updater_config(cfg: &UpdaterConfig) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(updater_config_path(), raw).map_err(|e| e.to_string())
}

pub fn load_cached_update_status() -> Option<UpdateStatus> {
    fs::read_to_string(UPDATE_STATUS_CACHE)
        .ok()
        .and_then(|s| serde_json::from_str::<UpdateStatus>(&s).ok())
}

pub fn read_update_progress() -> UpdateProgress {
    read_update_progress_opt().unwrap_or_default()
}

/// Returns `None` if `/tmp/vetra-update-progress.json` is transiently unreadable/mid-write
/// so callers don't falsely conclude an in-progress update finished.
pub fn read_update_progress_opt() -> Option<UpdateProgress> {
    let raw = fs::read_to_string(UPDATE_PROGRESS_FILE).ok()?;
    let mut prog = serde_json::from_str::<UpdateProgress>(&raw).ok()?;

    if let Ok(log) = fs::read_to_string(UPDATE_LOG_FILE) {
        let lines: Vec<&str> = log.lines().collect();
        let start = lines.len().saturating_sub(14);
        prog.log_tail = lines[start..].join("\n");
    }
    Some(prog)
}

fn is_hex_sha(s: &str) -> bool {
    s.len() >= 7 && s.chars().take(7).all(|c| c.is_ascii_hexdigit())
}

pub fn detect_installed_version() -> (String, String) {
    let version = fs::read_to_string("/etc/vetraos-version")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "2.6 Obsidian".into());

    // Priority 1: ~/.vibeos/installed-commit (written by vetra-update after each successful apply)
    if let Ok(sha) = fs::read_to_string(vibe_home().join("installed-commit")) {
        let clean = sha.trim();
        if is_hex_sha(clean) {
            return (version, clean.chars().take(7).collect());
        }
    }
    // Priority 2: /etc/vetraos-commit (baked into ISO)
    if let Ok(sha) = fs::read_to_string("/etc/vetraos-commit") {
        let clean = sha.trim();
        if is_hex_sha(clean) {
            return (version, clean.chars().take(7).collect());
        }
    }
    // Priority 3: ~/Projects/VetraOS git HEAD
    let repo = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("/home/vibe"))
        .join("Projects/VetraOS");
    if repo.join(".git").exists() {
        if let Ok(out) = Command::new("git")
            .args(["-C", &repo.to_string_lossy(), "rev-parse", "--short=7", "HEAD"])
            .output()
        {
            let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if is_hex_sha(&sha) {
                return (version, sha);
            }
        }
    }
    (version, "base-iso".into())
}

fn count_apt_updates() -> usize {
    let out = Command::new("timeout")
        .args(["10s", "apt", "list", "--upgradable"])
        .output()
        .or_else(|_| Command::new("apt").args(["list", "--upgradable"]).output());
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|l| l.contains('/') && !l.starts_with("Listing"))
            .count(),
        Err(_) => 0,
    }
}

fn count_flatpak_updates() -> usize {
    let out = Command::new("timeout")
        .args(["12s", "flatpak", "remote-ls", "--updates", "--columns=application"])
        .output()
        .or_else(|_| {
            Command::new("flatpak")
                .args(["remote-ls", "--updates", "--columns=application"])
                .output()
        });
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .count(),
        _ => 0,
    }
}

/// Queries GitHub (`Astra321/vetraos`) + APT + Flatpak for available OS & app updates.
pub fn check_for_updates() -> UpdateStatus {
    let (current_version, current_commit) = detect_installed_version();
    let checked_at = Local::now().format("%b %d · %H:%M").to_string();

    let mut status = UpdateStatus {
        checked: true,
        checked_at,
        current_version,
        current_commit: current_commit.clone(),
        latest_commit: current_commit.clone(),
        latest_date: String::new(),
        os_update_available: false,
        commits_behind: 0,
        changelog: Vec::new(),
        apt_updates: count_apt_updates(),
        flatpak_updates: count_flatpak_updates(),
        error: None,
    };

    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/commits?sha=main&per_page=8");
    let curl = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "10",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: VetraOS-Updater/2.6",
            &url,
        ])
        .output();

    match curl {
        Ok(out) if out.status.success() => {
            let body = String::from_utf8_lossy(&out.stdout);
            if let Ok(Value::Array(commits)) = serde_json::from_str::<Value>(&body) {
                if let Some(first) = commits.first() {
                    let latest_full = first
                        .get("sha")
                        .and_then(|s| s.as_str())
                        .unwrap_or("");
                    let latest_short: String = latest_full.chars().take(7).collect();
                    let date_raw = first
                        .pointer("/commit/committer/date")
                        .and_then(|s| s.as_str())
                        .unwrap_or("");
                    status.latest_commit = latest_short.clone();
                    status.latest_date = date_raw.chars().take(10).collect();

                    let mut unseen = Vec::new();
                    for c in &commits {
                        let sha = c.get("sha").and_then(|s| s.as_str()).unwrap_or("");
                        if !current_commit.is_empty()
                            && current_commit != "base-iso"
                            && sha.starts_with(&current_commit)
                        {
                            break;
                        }
                        let msg = c
                            .pointer("/commit/message")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("")
                            .trim();
                        if !msg.is_empty() {
                            let short: String = sha.chars().take(7).collect();
                            unseen.push(format!("[{short}] {msg}"));
                        }
                    }

                    if !latest_short.is_empty() && latest_short != current_commit {
                        status.os_update_available = true;
                        status.commits_behind = unseen.len().max(1);
                        status.changelog = unseen.into_iter().take(6).collect();
                    }
                }
            } else {
                let api_msg = serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(|s| s.to_string()))
                    .unwrap_or_else(|| "Unexpected response from GitHub update server.".into());
                log_error("ota-updater", "BAD_API_RESPONSE", &api_msg, GITHUB_REPO);
                status.error = Some(api_msg);
            }
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = if err.is_empty() {
                "Offline or GitHub rate-limited — check Wi-Fi connection.".into()
            } else {
                err
            };
            log_error("ota-updater", "CHECK_FAILED", &msg, GITHUB_REPO);
            status.error = Some(msg);
        }
        Err(e) => {
            let msg = format!("curl unavailable: {e}");
            log_error("ota-updater", "CURL_MISSING", &msg, GITHUB_REPO);
            status.error = Some(msg);
        }
    }

    if let Ok(raw) = serde_json::to_string_pretty(&status) {
        let tmp = format!("{UPDATE_STATUS_CACHE}.tmp");
        if fs::write(&tmp, &raw).is_ok() {
            let _ = fs::rename(&tmp, UPDATE_STATUS_CACHE);
        }
    }
    status
}

/// Launches `/usr/local/bin/vetra-update --apply` in the background with live JSON progress tracking.
pub fn start_system_update(cfg: &UpdaterConfig) -> Result<(), String> {
    // Do not clobber an active update in progress!
    if let Some(cur) = read_update_progress_opt() {
        if cur.running && !cur.done {
            return Err("A VetraOS update is already running.".into());
        }
    }
    let bin = if PathBuf::from("/usr/local/bin/vetra-update").exists() {
        "/usr/local/bin/vetra-update"
    } else {
        "vetra-update"
    };

    let mut cmd = Command::new(bin);
    cmd.arg("--apply");
    if !cfg.btrfs_snapshot {
        cmd.arg("--no-snapshot");
    }
    if !cfg.include_apt {
        cmd.arg("--no-apt");
    }
    if !cfg.include_flatpak {
        cmd.arg("--no-flatpak");
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            let msg = format!("Failed starting vetra-update: {e}");
            log_error("ota-updater", "SPAWN_FAILED", &msg, bin);
            msg
        })?;

    std::thread::spawn(move || {
        let _ = child.wait();
    });

    let init_prog = UpdateProgress {
        running: true,
        step: 1,
        total_steps: 7,
        percent: 5.0,
        label: "Starting VetraOS Software Update...".into(),
        done: false,
        ok: true,
        log_tail: String::new(),
    };
    if let Ok(raw) = serde_json::to_string(&init_prog) {
        let tmp = format!("{UPDATE_PROGRESS_FILE}.tmp");
        if fs::write(&tmp, &raw).is_ok() {
            let _ = fs::rename(&tmp, UPDATE_PROGRESS_FILE);
        }
    }
    Ok(())
}
