use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum AppKind {
    Ide,
    AiAgent,
    System,
    Browser,
    WindowsExe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub command: String,
    pub args: Vec<String>,
    pub icon_badge: String,
    pub kind: AppKind,
    pub pinned: bool,
}

/// Default pinned apps in VibeOS — Vibe Coder's Heaven + Windows-familiar essentials.
pub fn default_apps() -> Vec<AppEntry> {
    vec![
        AppEntry {
            id: "chromium".into(),
            name: "Browser".into(),
            subtitle: "Chromium · DevTools & Localhost Preview".into(),
            command: "chromium".into(),
            args: vec!["--ozone-platform-hint=auto".into()],
            icon_badge: "WEB".into(),
            kind: AppKind::Browser,
            pinned: true,
        },
        AppEntry {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            subtitle: "Google AI Agent IDE".into(),
            command: "antigravity-app".into(),
            args: vec![],
            icon_badge: "AG".into(),
            kind: AppKind::Ide,
            pinned: true,
        },
        AppEntry {
            id: "ai-studio".into(),
            name: "AI Studio".into(),
            subtitle: "Vetra Local Agentic AI · Files, Shell & Servers".into(),
            command: "/usr/local/bin/vetra-ai-studio".into(),
            args: vec![],
            icon_badge: "VA".into(),
            kind: AppKind::AiAgent,
            pinned: true,
        },
        AppEntry {
            id: "claude-desktop".into(),
            name: "Claude".into(),
            subtitle: "Claude Desktop".into(),
            command: "claude-desktop".into(),
            args: vec![],
            icon_badge: "CL".into(),
            kind: AppKind::AiAgent,
            pinned: true,
        },
        AppEntry {
            id: "vscode".into(),
            name: "VS Code".into(),
            subtitle: "Code IDE + React/Java/Python/Rust".into(),
            command: "code".into(),
            args: vec![],
            icon_badge: "VS".into(),
            kind: AppKind::Ide,
            pinned: true,
        },
        AppEntry {
            id: "zed".into(),
            name: "Zed".into(),
            subtitle: "Rust GPU Code Editor".into(),
            command: "zed".into(),
            args: vec![],
            icon_badge: "ZD".into(),
            kind: AppKind::Ide,
            pinned: true,
        },
        AppEntry {
            id: "files".into(),
            name: "Files".into(),
            subtitle: "Vetra Native Rust File Explorer + Yazi".into(),
            command: "/usr/local/bin/vetra-files".into(),
            args: vec![],
            icon_badge: "FL".into(),
            kind: AppKind::System,
            pinned: true,
        },
        AppEntry {
            id: "terminal".into(),
            name: "Terminal".into(),
            subtitle: "Alacritty Rust GPU Terminal".into(),
            command: "alacritty".into(),
            args: vec![],
            icon_badge: ">_".into(),
            kind: AppKind::System,
            pinned: true,
        },
        AppEntry {
            id: "wizard".into(),
            name: "Vibe Wizard".into(),
            subtitle: "60-Second First-Boot Setup (Keys, GitHub, Ollama)".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "vibe-wizard".into()],
            icon_badge: "WZ".into(),
            kind: AppKind::System,
            pinned: false,
        },
        AppEntry {
            id: "opencode".into(),
            name: "OpenCode".into(),
            subtitle: "Open-Source Terminal Agent (Sandboxed)".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "vibe-box".into(), "opencode".into()],
            icon_badge: "OC".into(),
            kind: AppKind::AiAgent,
            pinned: false,
        },
        AppEntry {
            id: "claude-code".into(),
            name: "Claude Code".into(),
            subtitle: "Anthropic CLI Coding Agent (Sandboxed)".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "vibe-box".into(), "claude".into()],
            icon_badge: "CC".into(),
            kind: AppKind::AiAgent,
            pinned: false,
        },
        AppEntry {
            id: "aider".into(),
            name: "Aider".into(),
            subtitle: "Git-Native AI Pair Programmer".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "aider".into()],
            icon_badge: "AI".into(),
            kind: AppKind::AiAgent,
            pinned: false,
        },
        AppEntry {
            id: "goose".into(),
            name: "Goose".into(),
            subtitle: "Block Open-Source Agent".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "goose".into(), "session".into()],
            icon_badge: "GS".into(),
            kind: AppKind::AiAgent,
            pinned: false,
        },
        AppEntry {
            id: "yazi".into(),
            name: "Yazi".into(),
            subtitle: "Async Rust TUI Explorer".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "yazi".into()],
            icon_badge: "YZ".into(),
            kind: AppKind::System,
            pinned: false,
        },
        AppEntry {
            id: "monitor".into(),
            name: "Task Manager".into(),
            subtitle: "Rust System Monitor (bottom)".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "btm".into()],
            icon_badge: "TM".into(),
            kind: AppKind::System,
            pinned: false,
        },
        AppEntry {
            id: "recorder".into(),
            name: "Vibe Recorder".into(),
            subtitle: "Win+Shift+R · Instant Demo Clips".into(),
            command: "vibe-record".into(),
            args: vec![],
            icon_badge: "REC".into(),
            kind: AppKind::System,
            pinned: false,
        },
        AppEntry {
            id: "calculator".into(),
            name: "Calculator".into(),
            subtitle: "Scientific & Programmer Calculator".into(),
            command: "galculator".into(),
            args: vec![],
            icon_badge: "CAL".into(),
            kind: AppKind::System,
            pinned: false,
        },
        AppEntry {
            id: "notes".into(),
            name: "Notepad".into(),
            subtitle: "Instant Lightweight Text & Code Scratchpad".into(),
            command: "mousepad".into(),
            args: vec![],
            icon_badge: "TXT".into(),
            kind: AppKind::System,
            pinned: false,
        },
        AppEntry {
            id: "lazygit".into(),
            name: "LazyGit".into(),
            subtitle: "Visual Git TUI for AI Diffs & Branches".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "lazygit".into()],
            icon_badge: "GIT".into(),
            kind: AppKind::Ide,
            pinned: false,
        },
        AppEntry {
            id: "gpumon".into(),
            name: "GPU Monitor".into(),
            subtitle: "Live AMD Radeon + NVIDIA GTX 1650 Monitor (nvtop)".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "nvtop".into()],
            icon_badge: "GPU".into(),
            kind: AppKind::System,
            pinned: false,
        },
        AppEntry {
            id: "installer".into(),
            name: "Install VetraOS".into(),
            subtitle: "Permanent NVMe Dual-Boot Setup Wizard (Alongside Windows 11)".into(),
            command: "/usr/local/bin/vetra-install-gui".into(),
            args: vec![],
            icon_badge: "INS".into(),
            kind: AppKind::System,
            pinned: false,
        },
    ]
}

/// Scans standard VibeOS Windows app directories for `.exe` & `.msi` binaries.
pub fn discover_windows_exes() -> Vec<AppEntry> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));
    let search_dirs = [
        home.join("Downloads"),
        home.join("WindowsApps"),
        home.join("Applications"),
        home.join("Desktop"),
        home.join(".vibeos/wine/default/drive_c/Program Files"),
    ];

    let mut exes = Vec::new();
    for dir in search_dirs {
        if !dir.exists() {
            continue;
        }
        for entry in WalkDir::new(&dir)
            .max_depth(3)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase());
            if matches!(ext.as_deref(), Some("exe" | "msi")) {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("App")
                    .to_string();
                let lower = stem.to_lowercase();
                if lower.contains("unins") || lower.contains("crash") || lower.contains("helper") {
                    continue;
                }
                let badge = if ext.as_deref() == Some("msi") {
                    "MSI"
                } else {
                    "EXE"
                };
                exes.push(AppEntry {
                    id: format!("win-{}", lower),
                    name: stem,
                    subtitle: format!("Windows · {}", path.display()),
                    command: "vibe-exe".into(),
                    args: vec!["run".into(), path.to_string_lossy().to_string()],
                    icon_badge: badge.into(),
                    kind: AppKind::WindowsExe,
                    pinned: false,
                });
            }
        }
    }
    exes
}
