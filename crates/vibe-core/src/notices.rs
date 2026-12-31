//! Notifications that already left the screen, read from `mako`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::process::{Command, Stdio};

use crate::runtime::runtime_path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub id: u64,
    pub app: String,
    pub title: String,
    pub body: String,
    pub urgent: bool,
}

/// What was already read or cleared. `mako` counts from 1 again after a restart, so its process
/// number belongs to the mark.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Marks {
    daemon: String,
    seen: u64,
    cleared: u64,
}

/// Reads both forms that `makoctl` has had: a plain list, and the raw D-Bus answer of older versions.
fn parse_notices(json: &str) -> Option<Vec<Notice>> {
    let root: Value = serde_json::from_str(json).ok()?;
    let mut list = root.get("data").unwrap_or(&root).as_array()?;
    if let Some(inner) = list.first().and_then(Value::as_array) {
        list = inner;
    }
    let field = |entry: &Value, names: &[&str]| -> Value {
        names
            .iter()
            .find_map(|n| entry.get(*n))
            .map(|v| v.get("data").unwrap_or(v).clone())
            .unwrap_or(Value::Null)
    };
    let words = |v: Value| plain_text(v.as_str().unwrap_or_default());
    Some(
        list.iter()
            .filter_map(|e| {
                let urgency = field(e, &["urgency"]);
                Some(Notice {
                    id: field(e, &["id"]).as_u64()?,
                    app: words(field(e, &["app_name", "app-name"])),
                    title: words(field(e, &["summary"])),
                    body: words(field(e, &["body"])),
                    urgent: urgency.as_u64() == Some(2)
                        || matches!(urgency.as_str(), Some("critical" | "high")),
                })
            })
            .collect(),
    )
}

/// Notification texts may contain simple markup, which would otherwise be shown as it is written.
fn plain_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        let is_tag = tail.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
        match tail.find('>') {
            Some(end) if is_tag => rest = &tail[end + 1..],
            _ => {
                out.push('<');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

fn ask_mako(what: &str) -> Result<Vec<Notice>, String> {
    let run = |args: &[&str]| {
        Command::new("makoctl")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Notifications are not available: {e}"))
    };
    let mut out = run(&[what, "-j"])?;
    if !out.status.success() {
        // Older versions always answer in JSON and do not know the option
        out = run(&[what])?;
    }
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    parse_notices(&text).ok_or_else(|| "The list of notifications could not be read.".to_string())
}

/// Newest first, without the ones that were cleared.
fn combine(waiting: Vec<Notice>, past: Vec<Notice>, cleared: u64) -> Vec<Notice> {
    let mut all: Vec<Notice> = waiting;
    for n in past {
        if !all.iter().any(|a| a.id == n.id) {
            all.push(n);
        }
    }
    all.retain(|n| n.id > cleared);
    all.sort_by(|a, b| b.id.cmp(&a.id));
    all
}

fn daemon_id() -> String {
    Command::new("pgrep")
        .args(["-o", "-x", "mako"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn load_marks() -> Marks {
    let daemon = daemon_id();
    std::fs::read_to_string(runtime_path("vetra-notices.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Marks>(&s).ok())
        .filter(|m| m.daemon == daemon)
        .unwrap_or(Marks { daemon, ..Default::default() })
}

fn save_marks(m: &Marks) -> Result<(), String> {
    let json = serde_json::to_string(m).map_err(|e| e.to_string())?;
    crate::harness::write_secret_file(&runtime_path("vetra-notices.json"), &json)
}

/// All notifications of this session. With "Do not disturb" on, urgent ones wait in the first list
/// without being shown, so both lists are needed.
pub fn notices() -> Result<Vec<Notice>, String> {
    Ok(combine(ask_mako("list")?, ask_mako("history")?, load_marks().cleared))
}

/// How many arrived since the list was opened last.
pub fn unread_count() -> usize {
    let seen = load_marks().seen;
    notices().map(|l| l.iter().filter(|n| n.id > seen).count()).unwrap_or(0)
}

pub fn mark_read(list: &[Notice]) -> Result<(), String> {
    let mut marks = load_marks();
    marks.seen = marks.seen.max(list.iter().map(|n| n.id).max().unwrap_or(0));
    save_marks(&marks)
}

/// `mako` cannot delete its history, so the last number is kept and older ones are left out.
pub fn clear_notices(list: &[Notice]) -> Result<(), String> {
    let mut marks = load_marks();
    marks.cleared = marks.cleared.max(list.iter().map(|n| n.id).max().unwrap_or(0));
    marks.seen = marks.seen.max(marks.cleared);
    save_marks(&marks)?;
    let _ = Command::new("makoctl").args(["dismiss", "--all"]).status();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_forms_of_makoctl_give_the_same_list() {
        let new = r#"[{"app_name":"Mail","summary":"Hello <b>you</b>","body":"a &amp; b","id":7,"urgency":2,"actions":{}}]"#;
        let old = r#"{"type":"aa{sv}","data":[[{"app-name":{"type":"s","data":"Mail"},"summary":{"type":"s","data":"Hello <b>you</b>"},"body":{"type":"s","data":"a &amp; b"},"id":{"type":"u","data":7},"urgency":{"type":"y","data":2}}]]}"#;
        let want = vec![Notice {
            id: 7,
            app: "Mail".into(),
            title: "Hello you".into(),
            body: "a & b".into(),
            urgent: true,
        }];
        assert_eq!(parse_notices(new), Some(want.clone()));
        assert_eq!(parse_notices(old), Some(want));
        assert_eq!(parse_notices("[]"), Some(vec![]));
        assert_eq!(parse_notices(r#"{"type":"aa{sv}","data":[[]]}"#), Some(vec![]));
        assert_eq!(parse_notices("Notification 3: text"), None);
    }

    #[test]
    fn text_that_only_looks_like_markup_stays() {
        assert_eq!(plain_text("1 < 2 and 3 > 2"), "1 < 2 and 3 > 2");
        assert_eq!(plain_text("cut <i"), "cut <i");
    }

    #[test]
    fn cleared_ones_stay_away_and_none_appears_twice() {
        let n = |id| Notice { id, app: String::new(), title: String::new(), body: String::new(), urgent: false };
        let got = combine(vec![n(9)], vec![n(9), n(8), n(4), n(3)], 4);
        assert_eq!(got.iter().map(|x| x.id).collect::<Vec<_>>(), [9, 8]);
    }
}
