use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryNote {
    pub title: String,
    pub category: String, // "Profile" | "Preferences" | "Projects" | "People" | "Knowledge" | "Daily"
    pub rel_path: String,
    pub full_path: String,
    pub tags: Vec<String>,
    pub updated: String,
    pub preview: String,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct VaultStats {
    pub vault_path: String,
    pub total_notes: usize,
    pub projects: usize,
    pub knowledge: usize,
    pub daily_logs: usize,
    pub obsidian_installed: bool,
}

pub fn vault_dir() -> PathBuf {
    // Unit tests must never write into the memory of the developer
    #[cfg(test)]
    let home = Some(crate::vibe_home());
    #[cfg(not(test))]
    let home = dirs::home_dir();
    if let Ok(custom) = std::env::var("VETRA_MEMORY_VAULT") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    home.unwrap_or_else(|| PathBuf::from("/home/vibe")).join("VetraMemory")
}

/// Initializes an Obsidian-ready Markdown Memory Vault at `~/VetraMemory/`.
/// Open `~/VetraMemory` directly in Obsidian to explore Jarvis's live Knowledge Graph!
pub fn ensure_vault() -> PathBuf {
    let root = vault_dir();
    for sub in ["", ".obsidian", "Projects", "People", "Knowledge", "Daily"] {
        let _ = fs::create_dir_all(root.join(sub));
    }

    let app_json = root.join(".obsidian/app.json");
    if !app_json.exists() {
        let _ = fs::write(
            &app_json,
            r#"{
  "alwaysUpdateLinks": true,
  "newFileLocation": "folder",
  "newFileFolderPath": "Knowledge",
  "attachmentFolderPath": "Assets",
  "showLineNumber": true
}"#,
        );
    }

    let graph_json = root.join(".obsidian/graph.json");
    if !graph_json.exists() {
        let _ = fs::write(
            &graph_json,
            r#"{
  "collapse-filter": false,
  "search": "",
  "showTags": true,
  "showAttachments": false,
  "hideUnresolved": false,
  "showOrphans": true,
  "colorGroups": [
    { "query": "tag:#profile", "color": { "a": 1, "rgb": 3718648 } },
    { "query": "tag:#project", "color": { "a": 1, "rgb": 3462041 } },
    { "query": "tag:#preference", "color": { "a": 1, "rgb": 10980346 } },
    { "query": "tag:#knowledge", "color": { "a": 1, "rgb": 16498468 } },
    { "query": "tag:#daily", "color": { "a": 1, "rgb": 9740995 } }
  ]
}"#,
        );
    }

    let today = Local::now().format("%Y-%m-%d").to_string();
    let profile = root.join("00-Profile.md");
    if !profile.exists() {
        let _ = fs::write(
            &profile,
            format!(
                "---\ntitle: User Profile\ncategory: Profile\ntags: [profile, core]\nupdated: {today}\n---\n\n# User Profile\n\n- **OS:** [[VetraOS]] (Obsidian · Rust Wayland)\n- **Workspace:** `~/Projects`\n- **AI Assistant:** [[J.A.R.V.I.S.]] linked to Local Ollama + Cloud AI Harness\n\n> Say *\"Jarvis, remember my name is ... and my main stack is ...\"* to update this vault anytime.\n"
            ),
        );
    }

    let prefs = root.join("01-Preferences.md");
    if !prefs.exists() {
        let _ = fs::write(
            &prefs,
            format!(
                "---\ntitle: Preferences & Rules\ncategory: Preferences\ntags: [preference, core]\nupdated: {today}\n---\n\n# Preferences & Coding Rules\n\n- Prefer clean, minimal, high-craft dark Obsidian Glass UI/UX.\n- Keep spoken Jarvis replies concise, natural, and free of raw syntax.\n- Always link related notes with `[[wikilinks]]` for Obsidian Graph View.\n"
            ),
        );
    }

    if !root.join("MEMORY_INDEX.md").exists() {
        rebuild_index(&root);
    }
    root
}

fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in title.trim().chars() {
        if ch.is_alphanumeric() || ch == '_' {
            out.push(ch);
            last_dash = false;
        } else if (ch == ' ' || ch == '-' || ch == '/' || ch == ':') && !last_dash && !out.is_empty()
        {
            out.push('-');
            last_dash = true;
        }
    }
    let clean = out.trim_matches('-').to_string();
    if clean.is_empty() {
        format!("Note-{}", Local::now().format("%Y%m%d-%H%M%S"))
    } else {
        clean.chars().take(64).collect()
    }
}

fn parse_note(root: &Path, path: &Path) -> Option<MemoryNote> {
    let raw = fs::read_to_string(path).ok()?;
    let rel = path
        .strip_prefix(root)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    if rel.starts_with(".obsidian/") || rel == "MEMORY_INDEX.md" {
        return None;
    }

    let mut title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .replace('-', " ");
    let mut category = if rel.starts_with("Projects/") {
        "Projects".to_string()
    } else if rel.starts_with("People/") {
        "People".to_string()
    } else if rel.starts_with("Daily/") {
        "Daily".to_string()
    } else if rel.starts_with("Knowledge/") {
        "Knowledge".to_string()
    } else if rel.contains("Profile") {
        "Profile".to_string()
    } else if rel.contains("Preference") {
        "Preferences".to_string()
    } else {
        "Knowledge".to_string()
    };
    let mut tags: Vec<String> = Vec::new();
    let mut updated = String::new();

    let norm_raw = raw.replace("\r\n", "\n");
    let body = if let Some(rest) = norm_raw.strip_prefix("---\n") {
        if let Some(end) = rest.find("\n---\n") {
            let fm = &rest[..end];
            for line in fm.lines() {
                if let Some(v) = line.strip_prefix("title:") {
                    let t = v.trim().trim_matches('"');
                    if !t.is_empty() {
                        title = t.to_string();
                    }
                } else if let Some(v) = line.strip_prefix("category:") {
                    let c = v.trim();
                    if !c.is_empty() {
                        category = c.to_string();
                    }
                } else if let Some(v) = line.strip_prefix("updated:") {
                    updated = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("tags:") {
                    let clean = v.trim().trim_start_matches('[').trim_end_matches(']');
                    tags = clean
                        .split(',')
                        .map(|t| t.trim().trim_start_matches('#').to_string())
                        .filter(|t| !t.is_empty())
                        .collect();
                }
            }
            rest[end + 5..].trim().to_string()
        } else {
            norm_raw.clone()
        }
    } else {
        norm_raw.clone()
    };

    let preview_line = body
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('>'))
        .unwrap_or("")
        .chars()
        .take(140)
        .collect::<String>();

    Some(MemoryNote {
        title,
        category,
        rel_path: rel,
        full_path: path.to_string_lossy().to_string(),
        tags,
        updated,
        preview: preview_line,
        content: body,
    })
}

pub fn list_memories(category_filter: Option<&str>) -> Vec<MemoryNote> {
    let root = ensure_vault();
    let mut notes = Vec::new();
    for entry in WalkDir::new(&root).max_depth(3).into_iter().flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") {
            if let Some(note) = parse_note(&root, p) {
                if let Some(cat) = category_filter {
                    if !cat.eq_ignore_ascii_case("all") && !note.category.eq_ignore_ascii_case(cat)
                    {
                        continue;
                    }
                }
                notes.push(note);
            }
        }
    }
    notes.sort_by(|a, b| {
        let a_core = matches!(a.category.as_str(), "Profile" | "Preferences");
        let b_core = matches!(b.category.as_str(), "Profile" | "Preferences");
        b_core
            .cmp(&a_core)
            .then_with(|| b.updated.cmp(&a.updated))
            .then_with(|| a.title.cmp(&b.title))
    });
    notes
}

pub fn vault_stats() -> VaultStats {
    let root = ensure_vault();
    let notes = list_memories(None);
    let obsidian_installed = Command::new("bash")
        .args([
            "-c",
            "command -v obsidian >/dev/null 2>&1 || flatpak info md.obsidian.Obsidian >/dev/null 2>&1",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    VaultStats {
        vault_path: root.to_string_lossy().to_string(),
        total_notes: notes.len(),
        projects: notes.iter().filter(|n| n.category == "Projects").count(),
        knowledge: notes.iter().filter(|n| n.category == "Knowledge").count(),
        daily_logs: notes.iter().filter(|n| n.category == "Daily").count(),
        obsidian_installed,
    }
}

/// Saves or appends a persistent Obsidian Markdown memory note with YAML frontmatter & wikilinks.
pub fn remember(
    category: &str,
    title: &str,
    fact: &str,
    extra_tags: &[String],
) -> Result<MemoryNote, String> {
    let root = ensure_vault();
    let now_date = Local::now().format("%Y-%m-%d").to_string();
    let now_time = Local::now().format("%H:%M").to_string();

    let (cat_norm, rel_path, default_tag) = match category.to_lowercase().as_str() {
        "profile" => ("Profile", "00-Profile.md".to_string(), "profile"),
        "preferences" | "preference" | "rule" => {
            ("Preferences", "01-Preferences.md".to_string(), "preference")
        }
        "project" | "projects" => (
            "Projects",
            format!("Projects/{}.md", slugify(title)),
            "project",
        ),
        "person" | "people" | "client" => (
            "People",
            format!("People/{}.md", slugify(title)),
            "person",
        ),
        "daily" => ("Daily", format!("Daily/{now_date}.md"), "daily"),
        _ => (
            "Knowledge",
            format!("Knowledge/{}.md", slugify(title)),
            "knowledge",
        ),
    };

    let full = root.join(&rel_path);
    if let Some(parent) = full.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if full.exists() {
        let existing = fs::read_to_string(&full).unwrap_or_default();
        let entry = format!("\n- **[{now_date} {now_time}]** {}\n", fact.trim());
        // Recall sorts by this date, so a note that just grew must count as recent
        let mut in_header = existing.starts_with("---");
        let mut text = String::with_capacity(existing.len() + entry.len());
        for (i, line) in existing.lines().enumerate() {
            if in_header && line.starts_with("updated:") {
                text.push_str(&format!("updated: {now_date}\n"));
            } else {
                text.push_str(line);
                text.push('\n');
            }
            if i > 0 && line == "---" {
                in_header = false;
            }
        }
        text.push_str(&entry);
        fs::write(&full, text).map_err(|e| e.to_string())?;
    } else {
        let mut all_tags = vec![default_tag.to_string()];
        for t in extra_tags {
            let clean = t.trim().trim_start_matches('#').to_lowercase();
            if !clean.is_empty() && !all_tags.contains(&clean) {
                all_tags.push(clean);
            }
        }
        let body = format!(
            "---\ntitle: \"{}\"\ncategory: {}\ntags: [{}]\nupdated: {}\n---\n\n# {}\n\n- **[{now_date} {now_time}]** {}\n\n---\nRelated: [[MEMORY_INDEX]] · [[00-Profile]]\n",
            title.replace('"', "'"),
            cat_norm,
            all_tags.join(", "),
            now_date,
            title.trim(),
            fact.trim()
        );
        fs::write(&full, body).map_err(|e| e.to_string())?;
    }

    rebuild_index(&root);
    parse_note(&root, &full).ok_or_else(|| "Saved memory but failed to parse note".into())
}

/// Logs a compact entry to `~/VetraMemory/Daily/YYYY-MM-DD.md` for long-term continuity.
pub fn log_daily_interaction(source: &str, user_prompt: &str, summary: &str, model_tag: &str) {
    let root = ensure_vault();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let time = Local::now().format("%H:%M").to_string();
    let daily_path = root.join("Daily").join(format!("{today}.md"));

    if !daily_path.exists() {
        let header = format!(
            "---\ntitle: \"Daily Log {today}\"\ncategory: Daily\ntags: [daily, jarvis]\nupdated: {today}\n---\n\n# Daily Engineering Log · {today}\n\nLinked: [[MEMORY_INDEX]] · [[00-Profile]]\n\n"
        );
        let _ = fs::write(&daily_path, header);
    }

    // One line each. The diary is read again later, see `lookback`
    let line = |text: &str, most: usize| -> String {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ").replace(" → ", " - ");
        if text.chars().count() > most { format!("{}…", text.chars().take(most).collect::<String>()) } else { text }
    };
    let line = format!("- **{time}** `[{source} · {model_tag}]` **Q:** {} → {}\n", line(user_prompt, 300), line(summary, 600));
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&daily_path) {
        // It has to be there after a power cut too
        let _ = f.write_all(line.as_bytes()).and_then(|()| f.sync_all());
    }
}

pub fn delete_memory(rel_path: &str) -> Result<(), String> {
    if Path::new(rel_path).is_absolute() || rel_path.contains("..") {
        return Err("Invalid memory note path.".into());
    }
    let root = ensure_vault();
    let canon_root = fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
    let full = root.join(rel_path);
    let canon_full = fs::canonicalize(&full).map_err(|e| e.to_string())?;
    if !canon_full.starts_with(&canon_root) {
        return Err("Blocked path outside VetraMemory vault.".into());
    }
    let norm_rel = canon_full
        .strip_prefix(&canon_root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    if norm_rel == "00-Profile.md" || norm_rel == "01-Preferences.md" || norm_rel == "MEMORY_INDEX.md" {
        return Err("Protected core memory note.".into());
    }
    fs::remove_file(&canon_full).map_err(|e| e.to_string())?;
    rebuild_index(&root);
    Ok(())
}

/// Weighted keyword + tag + core-note recall across the entire Obsidian Memory Vault.
pub fn recall_for_prompt(query: &str, max_notes: usize) -> Vec<MemoryNote> {
    let all = list_memories(None);
    if all.is_empty() {
        return Vec::new();
    }

    let stop: HashSet<&str> = [
        "the", "and", "for", "with", "that", "this", "from", "have", "what", "when", "where",
        "your", "about", "into", "please", "jarvis", "make", "build", "create", "can", "you",
    ]
    .into_iter()
    .collect();

    let tokens: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !stop.contains(*w))
        .map(|s| s.to_string())
        .collect();

    let mut scored: Vec<(i32, MemoryNote)> = Vec::new();
    for note in all {
        let mut score: i32 = 0;
        if note.category == "Profile" {
            score += 40;
        } else if note.category == "Preferences" {
            score += 35;
        }
        let title_low = note.title.to_lowercase();
        let body_low = note.content.to_lowercase();
        let tags_low = note.tags.join(" ").to_lowercase();

        for tok in &tokens {
            if title_low.contains(tok) {
                score += 25;
            }
            if tags_low.contains(tok) {
                score += 18;
            }
            if body_low.contains(tok) {
                score += 10;
            }
        }
        if score > 0 {
            scored.push((score, note));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored
        .into_iter()
        .take(max_notes.max(2))
        .map(|(_, n)| n)
        .collect()
}

/// New facts are appended to a note, so a long one is shortened in the middle: the heading and
/// the newest entries stay.
fn note_excerpt(content: &str, max_chars: usize) -> String {
    let total = content.chars().count();
    if total <= max_chars {
        return content.to_string();
    }
    let head: String = content.chars().take(max_chars / 4).collect();
    let tail: String = content.chars().skip(total - max_chars * 3 / 4).collect();
    let tail = tail.split_once('\n').map(|(_, rest)| rest).unwrap_or(&tail);
    format!("{head}\n[...]\n{tail}")
}

/// Formats recalled Obsidian memories into a compact system-prompt block + list of wikilink titles.
pub fn build_memory_context(query: &str) -> (String, Vec<String>) {
    // Days are read entry by entry, see `lookback`
    let notes: Vec<MemoryNote> = recall_for_prompt(query, 8).into_iter().filter(|n| n.category != "Daily").take(5).collect();
    if notes.is_empty() {
        return (String::new(), Vec::new());
    }
    let mut titles = Vec::new();
    let mut out = String::from(
        "\n--- LONG-TERM OBSIDIAN MEMORY VAULT (~/VetraMemory) ---\nUse these remembered facts seamlessly without announcing them awkwardly:\n",
    );
    for n in notes {
        titles.push(n.title.clone());
        let snippet = note_excerpt(&n.content, 1200);
        out.push_str(&format!("\n### [[{}]] ({})\n{}\n", n.title, n.category, snippet));
    }
    out.push_str("--- END MEMORY VAULT ---\n");
    (out, titles)
}

fn rebuild_index(root: &Path) {
    let mut sections: Vec<(String, Vec<String>)> = vec![
        ("Core".into(), Vec::new()),
        ("Projects".into(), Vec::new()),
        ("Knowledge".into(), Vec::new()),
        ("People".into(), Vec::new()),
        ("Daily".into(), Vec::new()),
    ];
    for entry in WalkDir::new(root).max_depth(3).into_iter().flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") {
            if let Some(n) = parse_note(root, p) {
                let stem = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&n.title);
                let link = format!("- [[{stem}|{}]]", n.title);
                let sec_idx = match n.category.as_str() {
                    "Profile" | "Preferences" => 0,
                    "Projects" => 1,
                    "Knowledge" => 2,
                    "People" => 3,
                    _ => 4,
                };
                sections[sec_idx].1.push(link);
            }
        }
    }
    let mut md = String::from(
        "---\ntitle: VetraOS Memory Vault Index\ntags: [index, jarvis]\n---\n\n# VetraOS Long-Term Memory Vault\n\nOpen this folder (`~/VetraMemory`) in **Obsidian** to explore the live Knowledge Graph of everything J.A.R.V.I.S. and Vetra AI Studio remember.\n\n",
    );
    for (name, mut items) in sections {
        items.sort();
        if !items.is_empty() {
            md.push_str(&format!("## {name}\n{}\n\n", items.join("\n")));
        }
    }
    let _ = fs::write(root.join("MEMORY_INDEX.md"), md);
}

/// Opens `~/VetraMemory` in Obsidian (native or Flatpak) if installed, otherwise in File Explorer.
pub fn open_vault_in_obsidian() -> String {
    let root = ensure_vault();
    let path_str = root.to_string_lossy().to_string();
    let uri = format!("obsidian://open?path={}", path_str.replace(' ', "%20"));

    let launch = |bin: &str, args: &[&str]| -> bool {
        match Command::new(bin)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                true
            }
            Err(_) => false,
        }
    };

    if launch("obsidian", &[&uri]) {
        return format!("Opened {path_str} in Obsidian.");
    }

    // `flatpak run` starts even when the app is missing, so ask first
    let has_flatpak = Command::new("flatpak")
        .args(["info", "md.obsidian.Obsidian"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if has_flatpak && launch("flatpak", &["run", "md.obsidian.Obsidian", &uri]) {
        return format!("Opened {path_str} in Obsidian (Flatpak).");
    }

    if !launch("vetra-files", &[&path_str]) && !launch("cosmic-files", &[&path_str]) {
        return format!("Could not open a file manager. Your notes are in {path_str}.");
    }
    format!("Opened {path_str} in Files (install Obsidian from Vetra Store for Graph View).")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_facts_survive_shortening() {
        let note: String = (1..200).map(|n| format!("- fact number {n}\n")).collect();
        let e = note_excerpt(&note, 1200);
        assert!(e.contains("fact number 1\n") && e.contains("fact number 199"));
        assert!(e.chars().count() < 1300);
        assert_eq!(note_excerpt("short", 1200), "short");
    }
}
