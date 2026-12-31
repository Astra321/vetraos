use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

use crate::{system_vibe_dir, vibe_home};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub source: String,
    pub path: PathBuf,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRepoEntry {
    pub id: String,
    pub repo: String,
    pub name: String,
    pub category: String,
    pub stars_hint: String,
    pub description: String,
    #[serde(default)]
    pub install_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillsManifest {
    #[serde(default)]
    pub repos: Vec<SkillRepoEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillsState {
    #[serde(default)]
    pub disabled: Vec<String>,
}

pub fn state_file_path() -> PathBuf {
    vibe_home().join("skills-state.json")
}

pub fn load_state() -> SkillsState {
    let path = state_file_path();
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_state(state: &SkillsState) -> Result<()> {
    let path = state_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(state)?)?;
    Ok(())
}

/// All standard directories where Agent Skills (`SKILL.md`) live on VibeOS and host OSes.
pub fn skill_search_roots() -> Vec<(String, PathBuf)> {
    let mut roots = Vec::new();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));

    roots.push(("VibeOS User".to_string(), vibe_home().join("skills")));
    roots.push(("VibeOS System".to_string(), system_vibe_dir().join("skills")));
    roots.push(("Local".to_string(), home.join(".agents").join("skills")));
    roots.push(("Claude".to_string(), home.join(".claude").join("skills")));
    roots.push((
        "OpenCode".to_string(),
        home.join(".config").join("opencode").join("skill"),
    ));
    roots.push((
        "Antigravity".to_string(),
        home.join(".gemini").join("config").join("skills"),
    ));

    // Also inspect workspace-local skills if running from the VibeOS source tree
    if let Ok(cwd) = std::env::current_dir() {
        let local_vault = cwd.join("os/mkosi.extra/usr/share/vibeos/skills");
        if local_vault.exists() {
            roots.push(("VibeOS Repo".to_string(), local_vault));
        }
    }

    roots
}

/// Target directories that should receive synced skill symlinks across every vibe-coding tool.
pub fn agent_sync_targets() -> Vec<(&'static str, PathBuf)> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));
    vec![
        ("agents", home.join(".agents").join("skills")),
        ("claude", home.join(".claude").join("skills")),
        ("opencode", home.join(".config").join("opencode").join("skill")),
        ("antigravity", home.join(".gemini").join("config").join("skills")),
        ("codex", home.join(".codex").join("skills")),
        ("cursor", home.join(".cursor").join("skills")),
    ]
}

fn is_skippable_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    matches!(
        entry.file_name().to_str(),
        Some(".git" | "node_modules" | "target" | "dist" | "__pycache__" | ".venv")
    )
}

/// Discover every `SKILL.md` across all configured roots up to depth 5 (skips duplicate symlink trees).
pub fn discover_skills() -> Vec<SkillInfo> {
    let state = load_state();
    let mut map: BTreeMap<String, SkillInfo> = BTreeMap::new();
    let mut visited_canon: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();

    for (source_label, root) in skill_search_roots() {
        if !root.exists() {
            continue;
        }
        // Only follow links in user roots (avoid re-walking 5x symlink mirrors of /usr/share/vibeos/skills)
        let follow = source_label == "VibeOS User" || source_label == "VibeOS System";
        let walker = WalkDir::new(&root)
            .max_depth(5)
            .follow_links(follow)
            .into_iter()
            .filter_entry(|e| !is_skippable_dir(e));

        for entry in walker.filter_map(|e| e.ok()) {
            if entry.file_type().is_file() && entry.file_name() == "SKILL.md" {
                if let Some(parent) = entry.path().parent() {
                    if let Ok(canon) = fs::canonicalize(parent) {
                        if !visited_canon.insert(canon) {
                            continue;
                        }
                    }
                    let dir_name = parent
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("unknown")
                        .to_string();

                    if map.contains_key(&dir_name) {
                        continue;
                    }

                    let (parsed_name, description) = parse_skill_frontmatter(entry.path())
                        .unwrap_or_else(|| (dir_name.clone(), "Open-source agent skill".into()));

                    let pack_label = infer_pack_label(parent, &source_label);
                    let category = infer_category(&dir_name, &description);
                    let enabled = !state.disabled.contains(&dir_name);

                    map.insert(
                        dir_name.clone(),
                        SkillInfo {
                            id: dir_name,
                            name: parsed_name,
                            description,
                            category,
                            source: pack_label,
                            path: parent.to_path_buf(),
                            enabled,
                        },
                    );
                }
            }
        }
    }

    map.into_values().collect()
}

fn infer_pack_label(path: &Path, fallback: &str) -> String {
    let s = path.to_string_lossy().to_lowercase();
    if s.contains("curated/ecc") || s.contains("curated\\ecc") {
        "ECC".into()
    } else if s.contains("ponytail") {
        "Ponytail".into()
    } else if s.contains("superpowers") {
        "Superpowers".into()
    } else if s.contains("mattpocock") {
        "Matt Pocock".into()
    } else if s.contains("anthropics-skills") {
        "Anthropic".into()
    } else if s.contains("karpathy") {
        "Karpathy".into()
    } else if s.contains("ui-ux-pro-max") {
        "UI/UX Pro Max".into()
    } else if s.contains("gstack") {
        "GStack".into()
    } else if s.contains("caveman") {
        "Caveman".into()
    } else if s.contains("addyosmani") {
        "Addy Osmani".into()
    } else if s.contains("skills/local") || s.contains("skills\\local") {
        "Local Vault".into()
    } else {
        fallback.to_string()
    }
}

pub fn load_curated_manifest() -> SkillsManifest {
    let candidates = [
        system_vibe_dir().join("skills-manifest.toml"),
        vibe_home().join("skills-manifest.toml"),
        PathBuf::from("os/mkosi.extra/usr/share/vibeos/skills-manifest.toml"),
    ];
    for path in candidates {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(manifest) = toml::from_str::<SkillsManifest>(&content) {
                return manifest;
            }
        }
    }
    SkillsManifest::default()
}

/// `name` and `description` from the lines between `---`. A description may go on over several
/// indented lines, with or without a `>-` or `|` in front.
fn skill_header(raw: &str) -> Option<(Option<String>, Option<String>)> {
    let mut lines = raw.lines();
    let (mut name, mut description): (Option<String>, Option<String>) = (None, None);
    if lines.next()?.trim_start_matches('\u{feff}').trim() != "---" {
        return Some((None, None));
    }
    let mut in_description = false;
    for line in lines.take_while(|l| l.trim() != "---") {
        let text = line.trim();
        if line.starts_with([' ', '\t']) || text.is_empty() {
            if let (true, Some(d), false) = (in_description, description.as_mut(), text.is_empty()) {
                if !d.is_empty() {
                    d.push(' ');
                }
                d.push_str(text);
            }
            continue;
        }
        in_description = false;
        if let Some(value) = text.strip_prefix("name:") {
            name = Some(value.trim().to_string());
        } else if let Some(value) = text.strip_prefix("description:") {
            let value = value.trim();
            let block = value.starts_with(['>', '|']) && value.len() <= 3;
            description = Some(if block { String::new() } else { value.to_string() });
            in_description = true;
        }
    }
    let clean = |v: String| v.trim_matches('"').trim_matches('\'').to_string();
    Some((name.map(clean), description.map(clean).filter(|d| !d.is_empty())))
}

fn parse_skill_frontmatter(path: &Path) -> Option<(String, String)> {
    let raw = fs::read_to_string(path).ok()?;
    let (name, description) = skill_header(&raw)?;

    let fallback_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("skill")
        .to_string();

    Some((
        name.unwrap_or(fallback_name),
        description.unwrap_or_else(|| "Agent skill loaded from SKILL.md".to_string()),
    ))
}

fn infer_category(id: &str, desc: &str) -> String {
    let hay = format!("{} {}", id.to_lowercase(), desc.to_lowercase());
    if hay.contains("design")
        || hay.contains("ui")
        || hay.contains("ux")
        || hay.contains("frontend")
        || hay.contains("motion")
        || hay.contains("css")
        || hay.contains("apple")
    {
        "Design & UI".into()
    } else if hay.contains("seo")
        || hay.contains("marketing")
        || hay.contains("ad")
        || hay.contains("copy")
        || hay.contains("ig-")
        || hay.contains("social")
        || hay.contains("pricing")
    {
        "Growth & Content".into()
    } else if hay.contains("debug")
        || hay.contains("test")
        || hay.contains("review")
        || hay.contains("git")
        || hay.contains("ponytail")
        || hay.contains("plan")
        || hay.contains("tdd")
        || hay.contains("ecc")
    {
        "Engineering".into()
    } else if hay.contains("agent")
        || hay.contains("mcp")
        || hay.contains("skill")
        || hay.contains("claude")
        || hay.contains("workflow")
    {
        "Agents & AI".into()
    } else {
        "Utilities".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_over_several_lines_are_read() {
        let read = |raw: &str| skill_header(raw).unwrap();
        let (name, text) = read("---\nname: \"one\"\ndescription: >-\n  First part\n  and the rest.\nmetadata:\n  name: other\n---\nBody");
        assert_eq!((name.as_deref(), text.as_deref()), (Some("one"), Some("First part and the rest.")));
        assert_eq!(read("---\ndescription: |\r\n  Windows lines\r\n---\n").1.as_deref(), Some("Windows lines"));
        assert_eq!(read("---\ndescription: Starts here\n  goes on\n---\n").1.as_deref(), Some("Starts here goes on"));
        assert_eq!(read("---\ndescription: 'Short'\nother: x\n  not this\n---\n").1.as_deref(), Some("Short"));
        assert_eq!(read("No header"), (None, None));
    }
}
