use chrono::Local;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::vibe_home;

pub const DEFAULT_TELEMETRY_REPO: &str = "Astra321/vetraos";
const MAX_LOG_BYTES: u64 = 512 * 1024;
const AUTO_REPORT_COOLDOWN_SECS: u64 = 300; // debounce bursts to 1 push per 5 min

thread_local! {
    static IN_PANIC_HOOK: Cell<bool> = const { Cell::new(false) };
}

fn auto_report_stamp_path() -> PathBuf {
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        let trimmed = rt.trim();
        if !trimmed.is_empty() && PathBuf::from(trimmed).is_dir() {
            return PathBuf::from(trimmed).join("vetra-report.last");
        }
    }
    let dir = vibe_home().join("logs");
    let _ = fs::create_dir_all(&dir);
    dir.join("vetra-report.last")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Prepares reports without being asked. Even then nothing is sent: reports land in a
    /// public issue tracker, so the person reads each one and sends it, or not.
    #[serde(default)]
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
            auto_send: false,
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

const SECRET: &str = "[REDACTED_SECRET]";

/// (prefix, minimum number of characters that must follow it)
const TOKEN_PREFIXES: &[(&str, usize)] = &[
    ("sk-", 8),
    ("sk_live_", 8),
    ("sk_test_", 8),
    ("rk_live_", 8),
    ("AIza", 8),
    ("ghp_", 8),
    ("gho_", 8),
    ("ghs_", 8),
    ("ghu_", 8),
    ("ghr_", 8),
    ("github_pat_", 8),
    ("glpat-", 8),
    ("gsk_", 8),
    ("hf_", 8),
    ("xai-", 8),
    ("xoxb-", 8),
    ("xoxp-", 8),
    ("AKIA", 16),
    ("ASIA", 16),
];

/// Labels whose value is hidden when written as `label=value`, `label: value` or `"label":"value"`.
const SECRET_LABELS: &[(&str, usize)] = &[
    ("password", 1),
    ("passwd", 1),
    ("passphrase", 1),
    ("wifi-sec.psk", 1),
    ("psk", 8),
    ("api_key", 8),
    ("api-key", 8),
    ("apikey", 8),
    ("secret", 8),
    ("token", 8),
    ("?key", 8),
    ("&key", 8),
];

fn is_secret_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

/// Compares bytes, never string slices: a slice taken at a fixed length panics when it
/// lands inside a multi-byte character (Arabic text, em dashes, emoji).
fn has_prefix_ci(bytes: &[u8], at: usize, prefix: &str) -> bool {
    bytes
        .get(at..at + prefix.len())
        .map(|b| b.eq_ignore_ascii_case(prefix.as_bytes()))
        .unwrap_or(false)
}

fn run_end(bytes: &[u8], from: usize, accept: fn(u8) -> bool) -> usize {
    let mut j = from;
    while j < bytes.len() && accept(bytes[j]) {
        j += 1;
    }
    j
}

/// Walks `s` one character at a time. When `find` matches at position `i` it returns
/// `(keep_until, resume_at, replacement)`.
fn replace_matches(
    s: &str,
    find: impl Fn(&[u8], usize) -> Option<(usize, usize, &'static str)>,
) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if let Some((keep, resume, repl)) = find(bytes, i) {
            out.push_str(&s[i..keep]);
            out.push_str(repl);
            i = resume;
            continue;
        }
        let Some(ch) = s[i..].chars().next() else { break };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn at_word_start(bytes: &[u8], i: usize) -> bool {
    i == 0 || !bytes[i - 1].is_ascii_alphanumeric()
}

fn match_token(bytes: &[u8], i: usize) -> Option<(usize, usize, &'static str)> {
    if !at_word_start(bytes, i) {
        return None;
    }
    for (prefix, min) in TOKEN_PREFIXES {
        if bytes[i..].starts_with(prefix.as_bytes()) {
            let start = i + prefix.len();
            let end = run_end(bytes, start, is_secret_char);
            if end - start >= *min {
                return Some((i, end, SECRET));
            }
        }
    }
    // JSON Web Token: three dot-separated parts, the first starting with `eyJ`
    if bytes[i..].starts_with(b"eyJ") {
        let end = run_end(bytes, i, is_secret_char);
        if bytes[i..end].iter().filter(|b| **b == b'.').count() >= 2 {
            return Some((i, end, SECRET));
        }
    }
    None
}

fn match_auth_scheme(bytes: &[u8], i: usize) -> Option<(usize, usize, &'static str)> {
    for (scheme, min) in [("bearer ", 10), ("basic ", 20)] {
        if at_word_start(bytes, i) && has_prefix_ci(bytes, i, scheme) {
            let start = run_end(bytes, i + scheme.len(), |b| b == b' ');
            let end = run_end(bytes, start, |b| {
                is_secret_char(b) || matches!(b, b'+' | b'/' | b'=' | b'~')
            });
            if end - start >= min {
                return Some((start, end, SECRET));
            }
        }
    }
    None
}

fn match_label(bytes: &[u8], i: usize) -> Option<(usize, usize, &'static str)> {
    for (label, min) in SECRET_LABELS {
        if !has_prefix_ci(bytes, i, label) {
            continue;
        }
        let mut j = run_end(bytes, i + label.len(), |b| matches!(b, b'"' | b'\'' | b' '));
        if !matches!(bytes.get(j).copied(), Some(b'=') | Some(b':')) {
            continue;
        }
        j = run_end(bytes, j + 1, |b| matches!(b, b'"' | b'\'' | b' '));
        let end = run_end(bytes, j, |b| {
            !b.is_ascii_whitespace() && !matches!(b, b'"' | b'\'' | b'&' | b',' | b';' | b'}')
        });
        if end - j >= *min && !bytes[j..].starts_with(b"[REDACTED") {
            return Some((j, end, SECRET));
        }
    }
    None
}

/// `scheme://user:password@host` keeps the scheme and host.
fn match_url_credentials(bytes: &[u8], i: usize) -> Option<(usize, usize, &'static str)> {
    if !bytes[i..].starts_with(b"://") {
        return None;
    }
    let start = i + 3;
    let end = run_end(bytes, start, |b| {
        !b.is_ascii_whitespace() && !matches!(b, b'/' | b'"' | b'\'' | b'?' | b'#')
    });
    let at = bytes[start..end].iter().rposition(|b| *b == b'@')?;
    bytes[start..start + at]
        .contains(&b':')
        .then_some((start, start + at, "[REDACTED_LOGIN]"))
}

fn match_personal(bytes: &[u8], i: usize) -> Option<(usize, usize, &'static str)> {
    if !at_word_start(bytes, i) || !bytes[i].is_ascii_alphanumeric() {
        return None;
    }
    // MAC address
    if let Some(mac) = bytes.get(i..i + 17) {
        let shaped = mac.iter().enumerate().all(|(n, b)| {
            if n % 3 == 2 { *b == b':' } else { b.is_ascii_hexdigit() }
        });
        let ends = bytes.get(i + 17).map(|b| !b.is_ascii_alphanumeric() && *b != b':').unwrap_or(true);
        if shaped && ends {
            return Some((i, i + 17, "[MAC]"));
        }
    }
    // IPv4 (loopback and the wildcard address identify nobody and help debugging)
    if bytes[i].is_ascii_digit() {
        let end = run_end(bytes, i, |b| b.is_ascii_digit() || b == b'.');
        let text = std::str::from_utf8(&bytes[i..end]).unwrap_or("").trim_end_matches('.');
        if let Ok(ip) = text.parse::<std::net::Ipv4Addr>() {
            if !ip.is_loopback() && !ip.is_unspecified() {
                return Some((i, i + text.len(), "[IP]"));
            }
        }
    }
    // Email address
    let local_end = run_end(bytes, i, |b| is_secret_char(b) || matches!(b, b'+' | b'%'));
    if bytes.get(local_end) == Some(&b'@') {
        let end = run_end(bytes, local_end + 1, |b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'));
        let domain = std::str::from_utf8(&bytes[local_end + 1..end]).unwrap_or("").trim_end_matches('.');
        // `name@1.2.service`-style systemd units are not addresses
        let tld = domain.rsplit('.').next().unwrap_or("");
        if domain.contains('.')
            && tld.len() >= 2
            && tld.bytes().all(|b| b.is_ascii_alphabetic())
            && !matches!(tld, "service" | "socket" | "timer" | "target" | "scope" | "slice" | "mount")
        {
            return Some((i, local_end + 1 + domain.len(), "[EMAIL]"));
        }
    }
    None
}

/// Removes API keys, tokens, passwords, logins in URLs, email addresses, IP and MAC addresses
/// and the home folder path, while preserving line breaks. Safe on any UTF-8 text.
pub fn scrub_secrets(input: &str) -> String {
    let mut s = replace_matches(input, match_url_credentials);
    s = replace_matches(&s, match_token);
    s = replace_matches(&s, match_auth_scheme);
    s = replace_matches(&s, match_label);
    s = replace_matches(&s, match_personal);
    if let Some(home) = dirs::home_dir() {
        let home_str = home.to_string_lossy().to_string();
        if home_str.len() > 2 {
            s = s.replace(&home_str, "$HOME");
        }
    }
    s
}

/// Stable FNV-1a 64-bit fingerprint (consistent across all Rust compiler versions).
pub fn compute_fingerprint(component: &str, code: &str, message: &str) -> String {
    let prefix: String = message.chars().take(80).collect();
    let payload = format!("{component}:{code}:{prefix}");
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in payload.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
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

/// Installs a re-entrancy-safe global panic hook for any VetraOS binary so uncaught crashes
/// are logged with file:line + message and automatically reported on the next debounced sweep.
pub fn install_panic_hook(component: &'static str) {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let already_in = IN_PANIC_HOOK.with(|flag| {
            let v = flag.get();
            flag.set(true);
            v
        });
        if !already_in {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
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
            }));
            IN_PANIC_HOOK.with(|flag| flag.set(false));
        }
        prev(info);
    }));
}

/// Fires `vetra-report --auto` in the background, rate-limited per-user to 1 run per 5 minutes.
pub fn trigger_auto_report_debounced() {
    let cfg = load_telemetry_config();
    if !cfg.enabled || !cfg.auto_send {
        return;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stamp = auto_report_stamp_path();
    if let Ok(raw) = fs::read_to_string(&stamp) {
        if let Ok(last) = raw.trim().parse::<u64>() {
            if now.saturating_sub(last) < AUTO_REPORT_COOLDOWN_SECS {
                return;
            }
        }
    }
    let _ = fs::write(&stamp, now.to_string());
    let bin = if PathBuf::from("/usr/local/bin/vetra-report").exists() {
        "/usr/local/bin/vetra-report"
    } else {
        "vetra-report"
    };
    if let Ok(mut child) = Command::new(bin)
        .arg("--auto")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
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

/// Writes a report and returns it word for word, with the places it would go to.
pub fn preview_diagnostics_report() -> Result<String, String> {
    run_reporter("--preview")
}

/// Sends exactly the text of the last preview.
pub fn send_diagnostics_report() -> Result<String, String> {
    run_reporter("--send")
}

fn run_reporter(mode: &str) -> Result<String, String> {
    let bin = "/usr/local/bin/vetra-report";
    let out = Command::new("timeout")
        .args(["40s", bin, mode])
        .output()
        .map_err(|e| format!("vetra-report could not be started: {e}"))?;
    let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
    let (stdout, stderr) = (said(&out.stdout), said(&out.stderr));
    if out.status.success() && !stdout.is_empty() {
        return Ok(stdout);
    }
    Err([stderr, stdout].into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| "vetra-report gave no answer.".into()))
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
    fn scrub_secrets_never_panics_on_multibyte_text() {
        // Each of these used to slice through the middle of a character
        for s in [
            "تعذر الاتصال بالخادم",
            "No speech — try again",
            "bearer — abc",
            "🙂🙂🙂 api_key=🙂",
            "كلمة ?key=مرحبا",
            "é",
            "",
        ] {
            let _ = scrub_secrets(s);
        }
        assert_eq!(scrub_secrets("تعذر الاتصال — حاول"), "تعذر الاتصال — حاول");
    }

    #[test]
    fn scrub_secrets_covers_common_credentials_and_identity() {
        let cases = [
            ("Authorization: Bearer abcdefghij1234567890", "abcdefghij1234567890"),
            ("AKIAIOSFODNN7EXAMPLE in log", "AKIAIOSFODNN7EXAMPLE"),
            ("gho_16C7e42F292c6912E7710c838347Ae178B4a", "gho_16C7"),
            ("hf_abcdefghijklmnop", "hf_abc"),
            ("eyJhbGciOi.eyJzdWIiOi.SflKxwRJSM", "SflKxwRJSM"),
            ("password=hunter2", "hunter2"),
            ("{\"password\": \"hunter2\"}", "hunter2"),
            ("nmcli wifi-sec.psk: correcthorse", "correcthorse"),
            ("https://bob:s3cret@example.com/x", "s3cret"),
            ("GET /v1?key=abcdefgh12345", "abcdefgh12345"),
            ("mail someone@example.com now", "someone@example.com"),
            ("route via 192.168.1.44", "192.168.1.44"),
            ("ap aa:bb:cc:dd:ee:ff joined", "aa:bb:cc:dd:ee:ff"),
        ];
        for (dirty, secret) in cases {
            let clean = scrub_secrets(dirty);
            assert!(!clean.contains(secret), "leaked {secret:?} in {clean:?}");
        }
    }

    #[test]
    fn scrub_secrets_keeps_useful_debug_text() {
        for keep in [
            "connect 127.0.0.1:11434 refused",
            "task-management-system failed",
            "disk-partitioning-helper exited 1",
            "Failed to start getty@tty1.service",
            "src/panel.rs:120:5",
            "https://example.com/a?b=c",
        ] {
            assert_eq!(scrub_secrets(keep), keep);
        }
    }

    #[test]
    fn uploading_reports_is_off_until_the_user_opts_in() {
        assert!(!TelemetryConfig::default().auto_send);
        let old: TelemetryConfig = serde_json::from_str("{}").unwrap();
        assert!(old.enabled && !old.auto_send);
    }

    #[test]
    fn fingerprint_is_deterministic() {
        let a = compute_fingerprint("jarvis", "MIC_SILENT", "No speech detected");
        let b = compute_fingerprint("jarvis", "MIC_SILENT", "No speech detected");
        assert_eq!(a, b);
    }
}
