use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::vibe_home;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipEntry {
    pub text: String,
    pub preview: String,
    pub looks_like_error: bool,
}

fn history_path() -> PathBuf {
    vibe_home().join("clipboard.json")
}

pub fn load_clipboard_history() -> Vec<ClipEntry> {
    fs::read_to_string(history_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_clipboard_history(entries: &[ClipEntry]) {
    let path = history_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(entries) {
        let _ = fs::write(path, json);
    }
}

/// Polls current Wayland clipboard (`wl-paste --no-newline`) and records new entries (up to 25).
pub fn poll_and_record_clipboard(history: &mut Vec<ClipEntry>) {
    let current = read_system_clipboard();
    let Some(text) = current else { return };
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 32_000 {
        return;
    }
    if history.first().map(|e| e.text.as_str()) == Some(trimmed) {
        return;
    }

    history.retain(|e| e.text != trimmed);
    let single_line: String = trimmed
        .lines()
        .take(2)
        .map(|l| l.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let preview = if single_line.chars().count() > 86 {
        let cut: String = single_line.chars().take(85).collect();
        format!("{cut}…")
    } else {
        single_line
    };

    let lower = trimmed.to_lowercase();
    let looks_like_error = lower.contains("error:")
        || lower.contains("exception")
        || lower.contains("traceback")
        || lower.contains("panicked at")
        || lower.contains("eaddrinuse")
        || lower.contains("failed");

    history.insert(
        0,
        ClipEntry {
            text: trimmed.to_string(),
            preview,
            looks_like_error,
        },
    );
    history.truncate(25);
    save_clipboard_history(history);
}

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        let mut child = Command::new("wl-copy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("wl-copy exited with status {status}"))
        }
    }
    #[cfg(windows)]
    {
        let mut child = Command::new("clip")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("clip exited with status {status}"))
        }
    }
}

fn read_system_clipboard() -> Option<String> {
    #[cfg(unix)]
    {
        // Try UTF-8 MIME type first (used by Chromium, VS Code, Electron, GTK4), then fallback to text/plain
        for mime in ["text/plain;charset=utf-8", "text/plain"] {
            if let Ok(out) = Command::new("wl-paste")
                .args(["--no-newline", "--type", mime])
                .stderr(Stdio::null())
                .output()
            {
                if out.status.success() {
                    if let Ok(txt) = String::from_utf8(out.stdout) {
                        if !txt.is_empty() {
                            return Some(txt);
                        }
                    }
                }
            }
        }
        None
    }
    #[cfg(windows)]
    {
        None
    }
}
