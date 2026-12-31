use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use crate::runtime::runtime_path;
use std::process::{Command, Stdio};

use crate::diagnostics::log_error;
use crate::vibe_home;

pub const GITHUB_REPO: &str = "Astra321/vetraos";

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
    /// "stable" (tagged versions) or "edge" (every change on `main`, unsigned)
    #[serde(default = "stable_channel")]
    pub channel: String,
}

fn stable_channel() -> String {
    "stable".into()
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
            channel: stable_channel(),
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
    fs::read_to_string(runtime_path("vetra-update-status.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<UpdateStatus>(&s).ok())
}

pub fn read_update_progress() -> UpdateProgress {
    read_update_progress_opt().unwrap_or_default()
}

/// Returns `None` if `vetra-update-progress.json` is transiently unreadable/mid-write
/// so callers don't falsely conclude an in-progress update finished.
pub fn read_update_progress_opt() -> Option<UpdateProgress> {
    let raw = fs::read_to_string(runtime_path("vetra-update-progress.json")).ok()?;
    let mut prog = serde_json::from_str::<UpdateProgress>(&raw).ok()?;

    if let Ok(log) = fs::read_to_string(runtime_path("vetra-update.log")) {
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
        .unwrap_or_else(|| format!("{} Obsidian", crate::OS_VERSION));

    // The one in /etc first: it goes back together with the system, the one in the home folder does
    // not. `current_commit` in `vetra-update` does the same.
    for file in [PathBuf::from("/etc/vetraos-commit"), vibe_home().join("installed-commit")] {
        if let Ok(sha) = fs::read_to_string(file) {
            let clean = sha.trim();
            if is_hex_sha(clean) {
                return (version, clean.chars().take(7).collect());
            }
        }
    }
    // Last: ~/Projects/VetraOS git HEAD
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

/// Asks `vetra-update --check`, which looks at GitHub, APT and Flatpak. The same script installs
/// updates, so what is offered here is exactly what would be installed.
pub fn check_for_updates() -> UpdateStatus {
    let (current_version, current_commit) = detect_installed_version();
    let before = fs::metadata(runtime_path("vetra-update-status.json")).and_then(|m| m.modified()).ok();
    let run = Command::new("timeout")
        .args(["60s", updater_bin(), "--check"])
        .stdin(Stdio::null())
        .output();
    let after = fs::metadata(runtime_path("vetra-update-status.json")).and_then(|m| m.modified()).ok();
    if after.is_some() && after != before {
        if let Some(status) = load_cached_update_status() {
            return status;
        }
    }
    let detail = match run {
        Ok(out) => String::from_utf8_lossy(&out.stderr).trim().to_string(),
        Err(e) => e.to_string(),
    };
    log_error("ota-updater", "CHECK_FAILED", &detail, GITHUB_REPO);
    UpdateStatus {
        checked: true,
        checked_at: Local::now().format("%b %d · %H:%M").to_string(),
        current_version,
        latest_commit: current_commit.clone(),
        current_commit,
        error: Some(if detail.is_empty() {
            "The update check did not finish. Check your connection and try again.".into()
        } else {
            detail
        }),
        ..UpdateStatus::default()
    }
}

fn updater_bin() -> &'static str {
    if PathBuf::from("/usr/local/bin/vetra-update").exists() {
        "/usr/local/bin/vetra-update"
    } else {
        "vetra-update"
    }
}

/// A state of the whole system from before an update (`vetra-snapshot`)
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SavedState {
    pub name: String,
    pub title: String,
    /// The computer was started with this state right now
    pub running: bool,
}

const SNAPSHOT_BIN: &str = "/usr/local/bin/vetra-snapshot";

/// Newest first; empty where the system is not on Btrfs or has the boot menu of an older version
pub fn saved_states() -> Vec<SavedState> {
    let supported = Command::new(SNAPSHOT_BIN)
        .arg("supported")
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !supported {
        return Vec::new();
    }
    Command::new(SNAPSHOT_BIN)
        .arg("list")
        .output()
        .map(|o| parse_saved_states(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

fn parse_saved_states(json: &str) -> Vec<SavedState> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Makes a saved state the one that the next start uses. Files in the home folder stay as they are.
pub fn restore_saved_state(name: &str) -> Result<String, String> {
    change_saved_states("restore", name)
}

pub fn delete_saved_state(name: &str) -> Result<String, String> {
    change_saved_states("delete", name)
}

fn change_saved_states(action: &str, name: &str) -> Result<String, String> {
    let out = Command::new("sudo")
        .args(["-n", SNAPSHOT_BIN, action, name])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let last = said.lines().last().unwrap_or("").trim_start_matches("ERROR: ").to_string();
    if out.status.success() {
        Ok(last)
    } else if last.is_empty() {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    } else {
        Err(last)
    }
}

/// `vetra-update` holds this lock for as long as it runs, and the kernel drops it if it dies.
fn update_process_is_alive() -> bool {
    match Command::new("flock").arg("-n").arg(runtime_path("vetra-update.lock")).arg("true").status() {
        Ok(status) => !status.success(),
        // Without `flock` there is no way to tell, so trust the progress file
        Err(_) => true,
    }
}

/// Launches `/usr/local/bin/vetra-update --apply` in the background with live JSON progress tracking.
pub fn start_system_update(cfg: &UpdaterConfig) -> Result<(), String> {
    // Do not clobber an active update in progress!
    if let Some(cur) = read_update_progress_opt() {
        // After a crash or power cut the file still says "running"; the lock tells the truth
        if cur.running && !cur.done && update_process_is_alive() {
            return Err("A VetraOS update is already running.".into());
        }
    }
    let bin = updater_bin();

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
    // Written before the start, so it can never overwrite the updater's own progress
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
        let tmp = runtime_path("vetra-update-progress.json.tmp");
        if fs::write(&tmp, &raw).is_ok() {
            let _ = fs::rename(&tmp, runtime_path("vetra-update-progress.json"));
        }
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            let msg = format!("Failed starting vetra-update: {e}");
            log_error("ota-updater", "SPAWN_FAILED", &msg, bin);
            let _ = fs::remove_file(runtime_path("vetra-update-progress.json"));
            msg
        })?;

    std::thread::spawn(move || {
        let _ = child.wait();
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_states_are_read_from_the_script() {
        let json = r#"[{"name": "vetra-20261231-003854", "title": "2026-12-31 00:38 before an update", "version": "", "running": true}]"#;
        let states = parse_saved_states(json);
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].name, "vetra-20261231-003854");
        assert!(states[0].running);
        assert!(parse_saved_states("ERROR: something").is_empty());
    }
}
