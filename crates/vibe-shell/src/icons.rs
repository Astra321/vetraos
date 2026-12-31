use iced::widget::image;
use std::collections::HashMap;
use std::path::PathBuf;
use vibe_core::apps::{AppEntry, AppKind};

/// Cached high-resolution PNG icon bank for VetraOS.
/// Pre-loads icons from `/usr/share/kodaos/icons/` and auto-resolves dynamic window `app_id`s
/// against system hicolor & pixmap directories.
#[derive(Clone, Default)]
pub struct IconBank {
    cache: HashMap<String, image::Handle>,
}

// Dock and panel each use a part of this
#[allow(dead_code)]
impl IconBank {
    pub fn load() -> Self {
        let mut bank = Self {
            cache: HashMap::new(),
        };
        let keys = [
            "koda",
            "chromium",
            "antigravity",
            "claude-desktop",
            "vscode",
            "zed",
            "files",
            "terminal",
            "wine",
            "cli-agent",
            "monitor",
            "recorder",
            "wizard",
            "calculator",
            "notes",
            "lazygit",
            "gpumon",
            "ai-studio",
            "installer",
        ];
        for key in keys {
            if let Some(handle) = find_icon_by_name(key) {
                bank.cache.insert(key.to_string(), handle);
            }
        }
        bank
    }

    pub fn get(&self, key: &str) -> Option<image::Handle> {
        self.cache.get(key).cloned()
    }

    pub fn for_app(&self, app: &AppEntry) -> Option<image::Handle> {
        if let Some(h) = self.cache.get(&app.id) {
            return Some(h.clone());
        }
        if app.id.starts_with("desktop-") {
            return None; // its letters say more than one terminal icon for every program
        }
        let fallback_key = match app.id.as_str() {
            "opencode" | "claude-code" | "aider" | "goose" | "yazi" => "cli-agent",
            _ => match app.kind {
                AppKind::Browser => "chromium",
                AppKind::Ide => "vscode",
                AppKind::AiAgent => "cli-agent",
                AppKind::WindowsExe => "wine",
                AppKind::System => "terminal",
            },
        };
        self.cache.get(fallback_key).cloned()
    }

    /// Resolves an icon for any non-pinned running Wayland/XWayland window by `app_id`.
    pub fn for_window(&self, app_id: &str, title: &str) -> Option<image::Handle> {
        let low = app_id.to_lowercase();
        let tlow = title.to_lowercase();
        if low.contains("wine") || low.ends_with(".exe") || tlow.ends_with(".exe") {
            return self.get("wine");
        }
        if low.contains("chrom") {
            return self.get("chromium");
        }
        if low.contains("antigravity") {
            return self.get("antigravity");
        }
        if low.contains("claude") {
            return self.get("claude-desktop");
        }
        if low == "code" || low.contains("vscode") {
            return self.get("vscode");
        }
        if low.contains("zed") {
            return self.get("zed");
        }
        if low.contains("thunar") || low.contains("files") {
            return self.get("files");
        }
        if low.contains("alacritty") || low.contains("term") {
            return self.get("terminal");
        }
        if low.contains("jarvis") {
            return self.get("jarvis").or_else(|| self.get("ai-studio"));
        }
        if low.contains("ai-studio") || tlow.contains("vetra ai studio") {
            return self.get("ai-studio");
        }
        if low.contains("install") || tlow.contains("vetraos setup") {
            return self.get("installer");
        }
        if low.contains("blueman") || low.contains("pavucontrol") || low.contains("settings") {
            return self.get("wizard");
        }
        if !app_id.is_empty() {
            if let Some(h) = find_icon_by_name(app_id) {
                return Some(h);
            }
            if low != app_id {
                if let Some(h) = find_icon_by_name(&low) {
                    return Some(h);
                }
            }
        }
        None
    }
}

fn find_icon_by_name(name: &str) -> Option<image::Handle> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    let candidates = [
        PathBuf::from(format!("/usr/share/kodaos/icons/{name}.png")),
        PathBuf::from(format!("os/mkosi.extra/usr/share/kodaos/icons/{name}.png")),
        PathBuf::from(format!("/usr/share/icons/hicolor/128x128/apps/{name}.png")),
        PathBuf::from(format!("/usr/share/icons/hicolor/256x256/apps/{name}.png")),
        PathBuf::from(format!("/usr/share/icons/hicolor/64x64/apps/{name}.png")),
        PathBuf::from(format!("/usr/share/icons/hicolor/48x48/apps/{name}.png")),
        PathBuf::from(format!("/var/lib/flatpak/exports/share/icons/hicolor/128x128/apps/{name}.png")),
        PathBuf::from(format!("/usr/share/pixmaps/{name}.png")),
    ];
    for p in candidates {
        if p.exists() {
            return Some(image::Handle::from_path(p));
        }
    }
    None
}
