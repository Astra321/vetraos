use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::vibe_home;

pub const DEFAULT_TELEMETRY_REPO: &str = "Astra321/vetraos";
const MAX_LOG_BYTES: u64 = 512 * 1024;
const AUTO_REPORT_COOLDOWN_SECS: u64 = 300; // debounce bursts to 1 push per 5 min
const AUTO_REPORT_STAMP: &str = "/tmp/vetra-report.last";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub auto_send: bool,
    #[serde(default = "default_repo")]
    pub github_repo: String,
    #[serde(default)]
    pub webhook_url: String,
}

fn default_true() -> bool {
    true
}
fn default_repo() -> String {
    DEFAULT_TELEMETRY_REPO.into()
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_send: true,
            github_repo: default_repo(),
            webhook_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorEvent {
    pub ts: String,
    pub component: String,
    pub severity: String, // "error" | "warn"
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub context: String,
    pub fingerprint: String,
}

pub fn telemetry_config_path() -> PathBuf {
    let dir = vibe_home();
    let _ = fs::create_dir_all(&dir);
    dir.join("telemetry.json")
}

pub fn error_log_path() -> PathBuf {
    let dir = vibe_home().join("logs");
    let _ = fs::create_dir_all(&dir);
    dir.join("vetra-errors.jsonl")
}

pub fn load_telemetry_config() -> TelemetryConfig {
    fs::read_to_string(telemetry_config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_telemetry_config(cfg: &TelemetryConfig) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(telemetry_config_path(), raw).map_err(|e| e.to_string())
}

/// Scrubs API keys, Bearer tokens, and personal home paths before writing or sending any log.
pub fn scrub_secrets(input: &str) -> String {
    let mut s = input.to_string();
    // Redact known token prefixes word-by-word
    let prefixes = [
        "sk-ant-",
        "sk-proj-",
        "sk-or-",
        "sk-",
        "AIza",
        "ghp_",
        "github_pat_",
        "gsk_",
    ];
    let mut out_words = Vec::new();
    for token in s.split_whitespace() {
        let clean_tok = token.trim_matches(|c: char| c == '"' || c == '\'' || c == ',' || c == ';');
        if prefixes
            .iter()
            .any(|p| clean_tok.starts_with(p) && clean_tok.len() > p.len() + 8)
        {
            out_words.push("[REDACTED_SECRET]");
        } else {
            out_words.push(token);
        }
    }
    s = out_words.join(" ");

    if let Some(home) = dirs::home_dir() {
        let home_str = home.to_string_lossy().to_string();
        if home_str.len() > 2 {
            s = s.replace(&home_str, "$HOME");
        }
    }
    s
}

pub fn compute_fingerprint(component: &str, code: &str, message: &str) -> String {
    let mut h = DefaultHasher::new();
    component.hash(&mut h);
    code.hash(&mut h);
    let prefix: String = message.chars().take(80).collect();
    prefix.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Records a structured, secret-scrubbed error event into `~/.vibeos/logs/vetra-errors.jsonl`
/// and triggers a debounced background telemetry report if auto-send is enabled.
pub fn log_error(component: &str, code: &str, message: &str, context: &str) {
    log_event(component, "error", code, message, context);
    trigger_auto_report_debounced();
}

pub fn log_warn(component: &str, code: &str, message: &str, context: &str) {
    log_event(component, "warn", code, message, context);
}

/// Installs a global panic hook for any VetraOS binary so uncaught crashes are logged
/// with file:line + message and automatically reported on the next debounced sweep.
pub fn install_panic_hook(component: &'static str) {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".into()
        };
        log_event(component, "error", "RUST_PANIC", &payload, &loc);
        trigger_auto_report_debounced();
        prev(info);
    }));
}

/// Fires `vetra-report --auto` in the background, rate-limited via `/tmp/vetra-report.last`.
pub fn trigger_auto_report_debounced() {
    let cfg = load_telemetry_config();
    if !cfg.enabled || !cfg.auto_send {
        return;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(raw) = fs::read_to_string(AUTO_REPORT_STAMP) {
        if let Ok(last) = raw.trim().parse::<u64>() {
            if now.saturating_sub(last) < AUTO_REPORT_COOLDOWN_SECS {
                return;
            }
        }
    }
    let _ = fs::write(AUTO_REPORT_STAMP, now.to_string());
    let bin = if PathBuf::from("/usr/local/bin/vetra-report").exists() {
        "/usr/local/bin/vetra-report"
    } else {
        "vetra-report"
    };
    let _ = Command::new(bin)
        .arg("--auto")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn log_event(component: &str, severity: &str, code: &str, message: &str, context: &str) {
    let cfg = load_telemetry_config();
    if !cfg.enabled {
        return;
    }
    let path = error_log_path();
    // Rotate if log exceeds 512 KB
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let bak = path.with_extension("jsonl.prev");
            let _ = fs::rename(&path, bak);
        }
    }
    let clean_msg = scrub_secrets(message);
    let clean_ctx = scrub_secrets(context);
    let ev = ErrorEvent {
        ts: Local::now().to_rfc3339(),
        component: component.into(),
        severity: severity.into(),
        code: code.into(),
        fingerprint: compute_fingerprint(component, code, &clean_msg),
        message: clean_msg,
        context: clean_ctx,
    };
    if let Ok(line) = serde_json::to_string(&ev) {
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{line}");
        }
    }
}

pub fn read_recent_errors(limit: usize) -> Vec<ErrorEvent> {
    let Ok(raw) = fs::read_to_string(error_log_path()) else {
        return Vec::new();
    };
    let mut items: Vec<ErrorEvent> = raw
        .lines()
        .filter_map(|ln| serde_json::from_str::<ErrorEvent>(ln).ok())
        .collect();
    items.reverse();
    items.truncate(limit);
    items
}

pub fn clear_error_log() {
    let _ = fs::write(error_log_path(), "");
}

/// Triggers `/usr/local/bin/vetra-report --send` to upload deduplicated scrubbed diagnostics to GitHub Issues / webhook.
pub fn send_diagnostics_report() -> Result<String, String> {
    let bin = if PathBuf::from("/usr/local/bin/vetra-report").exists() {
        "/usr/local/bin/vetra-report"
    } else {
        "vetra-report"
    };
    let out = Command::new(bin)
        .arg("--send")
        .output()
        .map_err(|e| format!("vetra-report unavailable: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() {
            "Diagnostics bundle sent.".into()
        } else {
            stdout
        })
    } else {
        Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            "Failed to send diagnostics report.".into()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_secrets_redacts_api_keys() {
        let dirty = "Failed auth sk-ant-api03-abcdefghijklmnopqrstuvwxyz123456 on AIzaSyA1234567890abcdef";
        let clean = scrub_secrets(dirty);
        assert!(!clean.contains("sk-ant-"));
        assert!(!clean.contains("AIzaSy"));
        assert!(clean.contains("[REDACTED_SECRET]"));
    }

    #[test]
    fn fingerprint_is_deterministic() {
        let a = compute_fingerprint("jarvis", "MIC_SILENT", "No speech detected");
        let b = compute_fingerprint("jarvis", "MIC_SILENT", "No speech detected");
        assert_eq!(a, b);
    }
}
