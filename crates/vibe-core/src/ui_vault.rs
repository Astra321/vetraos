use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::system_vibe_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiComponentRef {
    pub id: String,
    pub name: String,
    pub category: String, // "Text" | "Cards" | "Navigation" | "Backgrounds" | "Interactive" | "Layouts"
    pub source: String,   // "React Bits" | "Shadcn / Radix" | "Motion / Obsidian"
    pub description: String,
    pub deps: String,
    pub filename: String,
    pub code: String,
}

pub fn load_ui_vault() -> Vec<UiComponentRef> {
    let candidates = [
        system_vibe_dir().join("ui-vault/components.json"),
        PathBuf::from("os/mkosi.extra/usr/share/vibeos/ui-vault/components.json"),
    ];
    for p in candidates {
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(items) = serde_json::from_str::<Vec<UiComponentRef>>(&raw) {
                if !items.is_empty() {
                    return items;
                }
            }
        }
    }
    Vec::new()
}

pub fn drop_component_to_projects(comp: &UiComponentRef) -> Result<PathBuf, String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"));
    let dir = home.join("Projects").join("vetra-ui-components");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_name = std::path::Path::new(&comp.filename)
        .file_name()
        .ok_or_else(|| "Invalid component filename".to_string())?;
    let dest = dir.join(safe_name);
    fs::write(&dest, &comp.code).map_err(|e| e.to_string())?;
    Ok(dest)
}
