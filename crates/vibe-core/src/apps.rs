use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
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
            subtitle: "Live graphics card monitor (nvtop)".into(),
            command: "alacritty".into(),
            args: vec!["-e".into(), "nvtop".into()],
            icon_badge: "GPU".into(),
            kind: AppKind::System,
            pinned: false,
        },
        AppEntry {
            id: "installer".into(),
            name: "Install VetraOS".into(),
            subtitle: "Permanent installation next to Windows 11".into(),
            command: "/usr/local/bin/vetra-install-gui".into(),
            args: vec![],
            icon_badge: "INS".into(),
            kind: AppKind::System,
            pinned: false,
        },
    ]
}

/// Where `.desktop` files are, the person's own folder first.
pub fn desktop_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(data) = dirs::data_local_dir() {
        folders.push(data.join("applications"));
        folders.push(data.join("flatpak/exports/share/applications"));
    }
    for d in [
        "/usr/local/share/applications",
        "/var/lib/flatpak/exports/share/applications",
        "/usr/share/applications",
    ] {
        folders.push(PathBuf::from(d));
    }
    folders
}

/// Programs that are installed on this system (APT, Flatpak, or added by the user), read from
/// their `.desktop` files. Programs that `default_apps` already lists are left out.
pub fn discover_desktop_apps() -> Vec<AppEntry> {
    desktop_apps_in(&desktop_folders())
}

fn desktop_apps_in(dirs_list: &[PathBuf]) -> Vec<AppEntry> {
    let known: HashSet<String> = default_apps().iter().map(program_name).collect();
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for dir in dirs_list {
        for entry in WalkDir::new(dir)
            .max_depth(4)
            .follow_links(true)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let id = path
                .strip_prefix(dir)
                .unwrap_or(path)
                .to_string_lossy()
                .replace(['/', '\\'], "-");
            // The user's own folder comes first: a file there replaces or hides the system's one
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(path) else {
                continue;
            };
            if let Some(app) = parse_desktop_entry(&id, &raw) {
                if !known.contains(&program_name(&app)) {
                    apps.push(app);
                }
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// The program itself, also when it runs inside a terminal window (`alacritty -e btm`).
fn program_name(app: &AppEntry) -> String {
    let cmd = match app.args.get(1) {
        Some(inner) if app.command == "alacritty" => inner,
        _ => &app.command,
    };
    Path::new(cmd)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn parse_desktop_entry(id: &str, raw: &str) -> Option<AppEntry> {
    let (mut name, mut comment, mut exec) = (String::new(), String::new(), String::new());
    let mut terminal = false;
    let mut in_entry = false;
    for line in raw.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Type" if value != "Application" => return None,
            "NoDisplay" | "Hidden" if value == "true" => return None,
            // Meant for one particular desktop, such as GNOME's or KDE's settings pages
            "OnlyShowIn" if !value.is_empty() => return None,
            "Name" => name = unescape_desktop(value),
            "Comment" => comment = unescape_desktop(value),
            "Exec" => exec = unescape_desktop(value),
            "Terminal" => terminal = value == "true",
            _ => {}
        }
    }
    let mut words = split_exec(&exec)?;
    if name.is_empty() || words.is_empty() {
        return None;
    }
    let mut command = words.remove(0);
    if terminal {
        words.insert(0, command);
        words.insert(0, "-e".into());
        command = "alacritty".into();
    }
    let badge: String = name.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
    Some(AppEntry {
        id: format!("desktop-{}", id.trim_end_matches(".desktop")),
        name,
        subtitle: if comment.is_empty() { "Installed app".into() } else { comment },
        command,
        args: words,
        icon_badge: badge.to_uppercase(),
        kind: AppKind::System,
        pinned: false,
    })
}

fn unescape_desktop(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// Splits an `Exec=` line into words without a shell, and drops the `%f`-style placeholders.
/// `None` when a quote is not closed.
fn split_exec(exec: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut has_word = false;
    let mut quoted = false;
    let mut it = exec.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                quoted = !quoted;
                has_word = true;
            }
            '\\' => {
                if let Some(n) = it.next() {
                    word.push(n);
                    has_word = true;
                }
            }
            '%' if !quoted => {
                if it.next() == Some('%') {
                    word.push('%');
                    has_word = true;
                }
            }
            c if c.is_whitespace() && !quoted => {
                if has_word {
                    words.push(std::mem::take(&mut word));
                    has_word = false;
                }
            }
            c => {
                word.push(c);
                has_word = true;
            }
        }
    }
    if quoted {
        return None;
    }
    if has_word {
        words.push(word);
    }
    Some(words)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_lines_are_split_without_a_shell() {
        let w = |s: &str| split_exec(s);
        assert_eq!(w("gimp-3.0 %U").unwrap(), ["gimp-3.0"]);
        assert_eq!(
            w(r#""/opt/My App/run" --name "a b" 100%% %f"#).unwrap(),
            ["/opt/My App/run", "--name", "a b", "100%"]
        );
        assert_eq!(
            w("/usr/bin/flatpak run --command=vlc --file-forwarding org.videolan.VLC @@u %U @@").unwrap(),
            ["/usr/bin/flatpak", "run", "--command=vlc", "--file-forwarding", "org.videolan.VLC", "@@u", "@@"]
        );
        assert_eq!(w("sh -c \"echo $HOME; ls\"").unwrap(), ["sh", "-c", "echo $HOME; ls"]);
        assert!(w("\"open").is_none());
    }

    #[test]
    fn desktop_files_become_launcher_entries() {
        let dir = std::env::temp_dir().join(format!("vibe-desktop-test-{}", std::process::id()));
        let (user, system) = (dir.join("user"), dir.join("system"));
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        let put = |d: &Path, n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        put(&system, "vlc.desktop", "[Desktop Entry]\nType=Application\nName=VLC\nName[ar]=x\nComment=Plays video\nExec=vlc %U\n[Desktop Action New]\nName=Other\nExec=bad\n");
        put(&system, "htop.desktop", "[Desktop Entry]\nType=Application\nName=Htop\nExec=htop\nTerminal=true\n");
        put(&system, "hidden.desktop", "[Desktop Entry]\nType=Application\nName=H\nExec=h\nNoDisplay=true\n");
        put(&system, "gone.desktop", "[Desktop Entry]\nType=Application\nName=Gone\nExec=gone\n");
        put(&user, "gone.desktop", "[Desktop Entry]\nHidden=true\n");
        put(&system, "code.desktop", "[Desktop Entry]\nType=Application\nName=VS Code\nExec=/usr/share/code/code %F\n");
        let apps = desktop_apps_in(&[user, system]);
        std::fs::remove_dir_all(&dir).unwrap();
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Htop", "VLC"]);
        assert_eq!((apps[0].command.as_str(), &apps[0].args[..]), ("alacritty", &["-e".to_string(), "htop".to_string()][..]));
        assert_eq!((apps[1].command.as_str(), apps[1].subtitle.as_str(), apps[1].args.len()), ("vlc", "Plays video", 0));
    }
}
