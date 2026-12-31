use chrono::Local;
use iced::widget::{
    button, column, container, horizontal_space, image, row, scrollable, text, text_input, Space,
};
use iced::{
    window, Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Subscription,
    Theme, Vector,
};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use vibe_core::ai_monitor::{sample_ai_radar, AiRadarSnapshot};
use vibe_core::apps::{default_apps, discover_windows_exes, AppEntry, AppKind};
use vibe_core::blueprints::{builtin_blueprints, scaffold_blueprint, ProjectBlueprint};
use vibe_core::clipboard::{
    copy_to_clipboard, load_clipboard_history, ClipEntry, ClipRecorder,
};
use vibe_core::ports::{kill_port, open_url, scan_dev_ports, share_port_tunnel, ActivePort};
use vibe_core::skills::{
    discover_skills, load_curated_manifest, load_state, save_state, SkillInfo, SkillRepoEntry,
};
use vibe_core::system_controls::{
    adjust_brightness, adjust_volume, connect_wifi, read_system_controls, toggle_mute,
    SystemControlsState,
};
use vibe_core::telemetry::{SystemSnapshot, TelemetryMonitor};
use vibe_core::vibe_home;

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vibe-shell");
    let settings = window::Settings {
        size: iced::Size::new(1380.0, 820.0),
        position: window::Position::Centered,
        decorations: false,
        transparent: true,
        resizable: true,
        ..window::Settings::default()
    };

    iced::application("VetraOS Shell", KodaShell::update, KodaShell::view)
        .theme(|_| Theme::Dark)
        .subscription(KodaShell::subscription)
        .window(settings)
        .run_with(KodaShell::new)
}

#[derive(Debug, Clone, Deserialize)]
struct RewindItem {
    id: String,
    timestamp: String,
    project_dir: String,
    note: String,
}

fn load_rewind_items() -> Vec<RewindItem> {
    let path = vibe_home().join("rewind").join("index.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivePanel {
    None,
    Start,
    KodaHub,
    PortRadar,
    AiRadar,
    Clipboard,
    QuickSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HubTab {
    Skills,
    Blueprints,
    WinBox,
    Rewind,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    TogglePanel(ActivePanel),
    SwitchHubTab(HubTab),
    SearchChanged(String),
    RunSpotlightSubmit,
    ExePathChanged(String),
    LaunchApp(String, Vec<String>, String),
    LaunchCustomExe,
    ToggleExeGpuTurbo,
    ToggleExeIsolated,
    RunExeRuntimeSetup,
    OpenCDrive,
    PinExe(String),
    SkillSearchChanged(String),
    SkillCategorySelected(String),
    ToggleSkill(String),
    SyncSkillsNow,
    PullCuratedSkills,
    RefreshVault,
    ProjectNameChanged(String),
    CreateBlueprint(String, String),
    OpenPort(String),
    SharePort(u16),
    KillPort(u16),
    PullOllamaModel(String),
    RunOllamaModel(String),
    CopyClip(String),
    ExplainClip(String),
    RewindSnapNow,
    RewindRestore(String),
    VolumeDelta(i8),
    ToggleMute,
    BrightnessDelta(i8),
    ConnectWifi(String),
    SwitchWallpaper(String),
    CloseShell,
}

struct KodaShell {
    panel: ActivePanel,
    hub_tab: HubTab,
    logo_handle: Option<image::Handle>,
    active_wallpaper: String,
    apps: Vec<AppEntry>,
    skills: Vec<SkillInfo>,
    curated: Vec<SkillRepoEntry>,
    blueprints: Vec<ProjectBlueprint>,
    active_ports: Vec<ActivePort>,
    ai_radar: AiRadarSnapshot,
    clipboard_history: Vec<ClipEntry>,
    clipboard: ClipRecorder,
    rewind_items: Vec<RewindItem>,
    sys_controls: SystemControlsState,
    exe_gpu_turbo: bool,
    exe_isolated: bool,
    search_query: String,
    exe_path_input: String,
    skill_search: String,
    skill_category: String,
    new_project_name: String,
    telemetry: TelemetryMonitor,
    snapshot: SystemSnapshot,
    clock_str: String,
    date_str: String,
    status_toast: String,
    tick_count: u32,
}

fn find_brand_logo() -> Option<image::Handle> {
    let candidates = [
        PathBuf::from("/usr/share/kodaos/assets/koda-logo.png"),
        PathBuf::from("brand/koda-logo.png"),
        PathBuf::from("os/mkosi.extra/usr/share/kodaos/assets/koda-logo.png"),
    ];
    for p in candidates {
        if p.exists() {
            return Some(image::Handle::from_path(p));
        }
    }
    None
}

impl KodaShell {
    fn new() -> (Self, iced::Task<Message>) {
        let mut telemetry = TelemetryMonitor::new();
        let snapshot = telemetry.sample();
        let mut apps = default_apps();
        apps.extend(discover_windows_exes());
        let skills = discover_skills();
        let curated = load_curated_manifest().repos;
        let blueprints = builtin_blueprints();
        let active_ports = scan_dev_ports();
        let ai_radar = sample_ai_radar();
        let clipboard_history = load_clipboard_history();
        let rewind_items = load_rewind_items();
        let sys_controls = read_system_controls();
        let now = Local::now();

        let enabled_skills = skills.iter().filter(|s| s.enabled).count();
        let shell = Self {
            panel: ActivePanel::KodaHub,
            hub_tab: HubTab::Skills,
            logo_handle: find_brand_logo(),
            active_wallpaper: "obsidian".into(),
            apps,
            skills,
            curated,
            blueprints,
            active_ports,
            ai_radar,
            clipboard_history,
            clipboard: ClipRecorder::default(),
            rewind_items,
            sys_controls,
            exe_gpu_turbo: true,
            exe_isolated: false,
            search_query: String::new(),
            exe_path_input: String::new(),
            skill_search: String::new(),
            skill_category: "All".into(),
            new_project_name: "my-koda-app".into(),
            telemetry,
            snapshot,
            clock_str: now.format("%H:%M").to_string(),
            date_str: now.format("%a, %b %d").to_string(),
            status_toast: format!(
                "VetraOS · {} skills · Time-Machine",
                enabled_skills
            ),
            tick_count: 0,
        };
        (shell, iced::Task::none())
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick)
    }

    fn is_app_running(&self, app: &AppEntry) -> bool {
        let needle = match app.id.as_str() {
            "chromium" => "chrom",
            "antigravity" => "antigravity",
            "claude-desktop" => "claude",
            "vscode" => "code",
            "zed" => "zed",
            "files" => "thunar",
            "terminal" => "alacritty",
            _ => return false,
        };
        self.snapshot
            .running_procs
            .iter()
            .any(|p| p.contains(needle) || (app.id == "files" && p.contains("/usr/local/bin/vetra-files-launch")))
    }

    fn update(&mut self, message: Message) -> iced::Task<Message> {
        match message {
            Message::Tick => {
                self.tick_count = self.tick_count.wrapping_add(1);
                self.snapshot = self.telemetry.sample();
                self.active_ports = scan_dev_ports();
                self.clipboard.poll();
                self.clipboard_history = load_clipboard_history();
                if self.tick_count % 3 == 0 {
                    self.ai_radar = sample_ai_radar();
                }
                let now = Local::now();
                self.clock_str = now.format("%H:%M").to_string();
                self.date_str = now.format("%a, %b %d").to_string();
            }
            Message::TogglePanel(target) => {
                match target {
                    ActivePanel::QuickSettings => self.sys_controls = read_system_controls(),
                    ActivePanel::PortRadar => self.active_ports = scan_dev_ports(),
                    ActivePanel::AiRadar => self.ai_radar = sample_ai_radar(),
                    ActivePanel::KodaHub => self.rewind_items = load_rewind_items(),
                    _ => {}
                }
                self.panel = if self.panel == target {
                    ActivePanel::None
                } else {
                    target
                };
            }
            Message::SwitchHubTab(tab) => {
                if tab == HubTab::Rewind {
                    self.rewind_items = load_rewind_items();
                } else if tab == HubTab::WinBox {
                    let mut apps = default_apps();
                    apps.extend(discover_windows_exes());
                    self.apps = apps;
                }
                self.hub_tab = tab;
            }
            Message::SearchChanged(q) => self.search_query = q,
            Message::RunSpotlightSubmit => {
                let raw = self.search_query.trim().to_string();
                if let Some(expr) = raw.strip_prefix('=') {
                    if let Some(val) = eval_simple_math(expr) {
                        let _ = copy_to_clipboard(&val);
                        self.status_toast = format!("Calculated & copied: {val}");
                    } else {
                        self.status_toast = "Try e.g. = 1024 * 16 or = 512 / 8".into();
                    }
                } else if let Some(cmd) = raw.strip_prefix('>') {
                    self.execute_spotlight_command(cmd.trim());
                }
            }
            Message::ExePathChanged(p) => self.exe_path_input = p,
            Message::LaunchApp(cmd, args, label) => match Command::new(&cmd).args(&args).spawn() {
                Ok(_) => {
                    self.status_toast = format!("Launched {label}");
                    self.panel = ActivePanel::None;
                }
                Err(e) => self.status_toast = format!("Could not launch {label} ({cmd}): {e}"),
            },
            Message::LaunchCustomExe => {
                let path = self.exe_path_input.trim().to_string();
                if path.is_empty() {
                    self.status_toast = "Enter a path to a Windows .exe or .msi first.".into();
                } else {
                    self.launch_exe_with_options(&path);
                    self.exe_path_input.clear();
                }
            }
            Message::ToggleExeGpuTurbo => {
                self.exe_gpu_turbo = !self.exe_gpu_turbo;
                self.status_toast = format!(
                    "GTX 1650 Turbo Offload for .exe: {}",
                    if self.exe_gpu_turbo { "ON" } else { "OFF" }
                );
            }
            Message::ToggleExeIsolated => {
                self.exe_isolated = !self.exe_isolated;
                self.status_toast = format!(
                    "Per-App Isolated Wine Bottles: {}",
                    if self.exe_isolated { "ON" } else { "OFF" }
                );
            }
            Message::RunExeRuntimeSetup => {
                let _ = Command::new("alacritty")
                    .args(["-e", "vibe-exe", "runtime-setup"])
                    .spawn();
                self.status_toast =
                    "Installing VC++ 2022 + DXVK + CoreFonts into Wine prefix...".into();
            }
            Message::OpenCDrive => {
                let c_drive = dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("/home/vibe"))
                    .join("C-Drive");
                let target = if c_drive.exists() {
                    c_drive
                } else {
                    vibe_home().join("wine/default/drive_c")
                };
                let _ = Command::new("/usr/local/bin/vetra-files-launch").arg(&target).spawn();
                self.status_toast = format!("Opened Windows C:\\ Drive ({})", target.display());
            }
            Message::PinExe(path) => {
                let _ = Command::new("vibe-exe").args(["pin", &path]).spawn();
                self.status_toast = format!("Pinned Windows app to Start: {path}");
            }
            Message::SkillSearchChanged(q) => self.skill_search = q,
            Message::SkillCategorySelected(cat) => self.skill_category = cat,
            Message::ToggleSkill(id) => {
                let mut state = load_state();
                if state.disabled.contains(&id) {
                    state.disabled.retain(|x| x != &id);
                    self.status_toast = format!("Enabled skill: {id}");
                } else {
                    state.disabled.push(id.clone());
                    self.status_toast = format!("Disabled skill: {id}");
                }
                let _ = save_state(&state);
                self.skills = discover_skills();
                let _ = Command::new("vibe-skills").arg("sync").spawn();
            }
            Message::SyncSkillsNow => match Command::new("vibe-skills").arg("sync").spawn() {
                Ok(_) => {
                    self.status_toast =
                        "Synced skills to Claude, Antigravity, OpenCode, Codex & Cursor".into();
                }
                Err(e) => self.status_toast = format!("Sync failed: {e}"),
            },
            Message::PullCuratedSkills => {
                let _ = Command::new("alacritty")
                    .args(["-e", "vibe-skills", "pull-curated"])
                    .spawn();
                self.status_toast = "Pulling top-starred GitHub skill packs in Alacritty...".into();
            }
            Message::RefreshVault => {
                self.skills = discover_skills();
                let mut apps = default_apps();
                apps.extend(discover_windows_exes());
                self.apps = apps;
                self.active_ports = scan_dev_ports();
                self.rewind_items = load_rewind_items();
                self.ai_radar = sample_ai_radar();
                self.status_toast = format!("Refreshed {} skills & apps", self.skills.len());
            }
            Message::ProjectNameChanged(name) => self.new_project_name = name,
            Message::CreateBlueprint(blueprint_id, ide_cmd) => {
                match scaffold_blueprint(&blueprint_id, &self.new_project_name) {
                    Ok(dir) => {
                        let dir_str = dir.to_string_lossy().to_string();
                        let _ = Command::new(&ide_cmd).arg(&dir_str).spawn();
                        self.status_toast = format!("Created {} & opened in {ide_cmd}", dir_str);
                        self.panel = ActivePanel::None;
                    }
                    Err(e) => self.status_toast = format!("Blueprint failed: {e}"),
                }
            }
            Message::OpenPort(url) => match open_url(&url) {
                Ok(_) => self.status_toast = format!("Opened {url}"),
                Err(e) => self.status_toast = format!("Failed to open {url}: {e}"),
            },
            Message::SharePort(port) => match share_port_tunnel(port) {
                Ok(_) => {
                    self.status_toast =
                        format!("Opening instant public HTTPS tunnel for :{port}...");
                    self.panel = ActivePanel::None;
                }
                Err(e) => self.status_toast = format!("Tunnel failed: {e}"),
            },
            Message::KillPort(port) => match kill_port(port) {
                Ok(_) => {
                    self.active_ports = scan_dev_ports();
                    self.status_toast = format!("Stopped server on port :{port}");
                }
                Err(e) => self.status_toast = format!("Could not kill :{port}: {e}"),
            },
            Message::PullOllamaModel(model) => {
                let cmd_str = format!("ollama pull {model}; read -p 'Done! Press Enter...'");
                let _ = Command::new("alacritty")
                    .args(["-e", "bash", "-c", &cmd_str])
                    .spawn();
                self.status_toast = format!("Pulling local model {model} in Ollama...");
            }
            Message::RunOllamaModel(model) => {
                let _ = Command::new("alacritty")
                    .args(["-e", "ollama", "run", &model])
                    .spawn();
                self.status_toast = format!("Started local chat session: {model}");
                self.panel = ActivePanel::None;
            }
            Message::CopyClip(txt) => match copy_to_clipboard(&txt) {
                Ok(_) => {
                    self.status_toast = "Copied snippet back to Wayland clipboard".into();
                    self.panel = ActivePanel::None;
                }
                Err(e) => self.status_toast = format!("Copy failed: {e}"),
            },
            Message::ExplainClip(txt) => {
                let _ = copy_to_clipboard(&txt);
                let _ = Command::new("alacritty").args(["-e", "vibe-explain"]).spawn();
                self.status_toast = "Diagnosing copied error with Koda Explain...".into();
                self.panel = ActivePanel::None;
            }
            Message::RewindSnapNow => {
                let projects_dir = dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("/home/vibe"))
                    .join("Projects");
                let target = if projects_dir.exists() {
                    projects_dir
                } else {
                    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"))
                };
                let _ = Command::new("koda-rewind")
                    .args([
                        "snap",
                        "--dir",
                        &target.to_string_lossy(),
                        "--note",
                        "manual shell snap",
                    ])
                    .status();
                self.rewind_items = load_rewind_items();
                self.status_toast = "Saved Time-Machine checkpoint!".into();
            }
            Message::RewindRestore(id) => {
                match Command::new("koda-rewind").args(["restore", &id]).status() {
                    Ok(s) if s.success() => {
                        self.status_toast = format!("✓ Restored Time-Machine checkpoint: {id}");
                    }
                    _ => self.status_toast = format!("Failed restoring checkpoint {id}"),
                }
            }
            Message::VolumeDelta(delta) => {
                adjust_volume(delta);
                self.sys_controls = read_system_controls();
            }
            Message::ToggleMute => {
                toggle_mute();
                self.sys_controls = read_system_controls();
            }
            Message::BrightnessDelta(delta) => {
                adjust_brightness(delta);
                self.sys_controls = read_system_controls();
            }
            Message::ConnectWifi(ssid) => match connect_wifi(&ssid) {
                Ok(_) => {
                    self.status_toast = format!("Connected to Wi-Fi: {ssid}");
                    self.sys_controls = read_system_controls();
                }
                Err(e) => self.status_toast = e,
            },
            Message::SwitchWallpaper(theme_name) => {
                self.active_wallpaper = theme_name.clone();
                let _ = Command::new("koda-wallpaper").arg(&theme_name).spawn();
                self.status_toast = format!("Switched wallpaper to {theme_name}");
            }
            Message::CloseShell => return iced::exit(),
        }
        iced::Task::none()
    }

    fn launch_exe_with_options(&mut self, path: &str) {
        let mut args: Vec<String> = Vec::new();
        let bin = if self.exe_gpu_turbo {
            args.push("vibe-exe".into());
            "vibe-gpu"
        } else {
            "vibe-exe"
        };
        args.push("run".into());
        if self.exe_isolated {
            args.push("--isolated".into());
        }
        args.push(path.to_string());

        match Command::new(bin).args(&args).spawn() {
            Ok(_) => {
                self.status_toast = format!(
                    "Running {path} (Wine 12 ntsync{}{})",
                    if self.exe_gpu_turbo { " + GTX 1650" } else { "" },
                    if self.exe_isolated { " + Isolated" } else { "" }
                );
                self.panel = ActivePanel::None;
            }
            Err(e) => self.status_toast = format!("Failed launching {path}: {e}"),
        }
    }

    fn execute_spotlight_command(&mut self, cmd: &str) {
        let lower = cmd.to_lowercase();
        if lower == "wallpaper aurora" || lower == "aurora" {
            self.active_wallpaper = "aurora".into();
            let _ = Command::new("koda-wallpaper").arg("aurora").spawn();
            self.status_toast = "Switched wallpaper to Aurora Prism".into();
        } else if lower == "wallpaper obsidian" || lower == "obsidian" {
            self.active_wallpaper = "obsidian".into();
            let _ = Command::new("koda-wallpaper").arg("obsidian").spawn();
            self.status_toast = "Switched wallpaper to Obsidian Flow".into();
        } else if lower == "doctor" {
            let _ = Command::new("alacritty")
                .args(["-e", "bash", "-c", "vibe-doctor; read -p 'Press Enter...'"])
                .spawn();
            self.panel = ActivePanel::None;
        } else if lower == "rewind" {
            self.panel = ActivePanel::KodaHub;
            self.hub_tab = HubTab::Rewind;
            self.rewind_items = load_rewind_items();
        } else if let Some(port_s) = lower.strip_prefix("kill ") {
            if let Ok(p) = port_s.trim().parse::<u16>() {
                let _ = kill_port(p);
                self.status_toast = format!("Killed port :{p}");
            }
        } else {
            let _ = Command::new("alacritty")
                .args(["-e", "bash", "-c", &format!("{cmd}; read -p 'Press Enter...'")])
                .spawn();
            self.panel = ActivePanel::None;
        }
        self.search_query.clear();
    }

    fn view(&self) -> Element<'_, Message> {
        let overlay: Element<'_, Message> = match self.panel {
            ActivePanel::None => self.view_idle_backdrop(),
            ActivePanel::Start => self.view_start_overlay(),
            ActivePanel::KodaHub => self.view_koda_hub_overlay(),
            ActivePanel::PortRadar => self.view_port_radar_overlay(),
            ActivePanel::AiRadar => self.view_ai_radar_overlay(),
            ActivePanel::Clipboard => self.view_clipboard_overlay(),
            ActivePanel::QuickSettings => self.view_quick_settings_overlay(),
        };

        let taskbar = self.view_smooth_taskbar();

        let root = column![
            container(overlay)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding::from([16, 20])),
            container(taskbar)
                .width(Length::Fill)
                .padding(Padding {
                    top: 0.0,
                    right: 14.0,
                    bottom: 12.0,
                    left: 14.0,
                }),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        container(root)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(desktop_backdrop_style)
            .into()
    }

    fn view_idle_backdrop(&self) -> Element<'_, Message> {
        let mut hero = column![].spacing(10).align_x(Alignment::Center);
        if let Some(handle) = &self.logo_handle {
            hero = hero.push(
                image(handle.clone())
                    .width(Length::Fixed(72.0))
                    .height(Length::Fixed(72.0)),
            );
        }
        hero = hero
            .push(text("VetraOS").size(26).color(Color::from_rgba(1.0, 1.0, 1.0, 0.92)))
            .push(
                text(&self.status_toast)
                    .size(12)
                    .color(Color::from_rgb(0.42, 0.82, 1.0)),
            )
            .push(
                text("Win+E Files · Win+T Terminal · Win+Shift+R Record Clip · Win+Shift+E Explain Error · Alt+Tab Switch")
                    .size(11)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.50)),
            );

        container(hero)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    }

    /// Smooth-inspired floating glass taskbar islands.
    fn view_smooth_taskbar(&self) -> Element<'_, Message> {
        // 1. Left Island — VetraOS Emblem + Start/Spotlight Pill
        let start_active = self.panel == ActivePanel::Start;
        let mut start_row = row![].spacing(7).align_y(Alignment::Center);
        if let Some(handle) = &self.logo_handle {
            start_row = start_row.push(
                image(handle.clone())
                    .width(Length::Fixed(19.0))
                    .height(Length::Fixed(19.0)),
            );
        } else {
            start_row = start_row.push(text("❖").size(15).color(Color::from_rgb(0.35, 0.78, 1.0)));
        }
        start_row = start_row.push(text("VetraOS").size(12));

        let left_island = container(
            button(start_row)
                .padding([7, 12])
                .style(move |t, s| pill_button_style(t, s, start_active))
                .on_press(Message::TogglePanel(ActivePanel::Start)),
        )
        .padding(4)
        .style(glass_island_style);

        // 2. Center Island — Pinned Apps Dock with Live Running Underlines
        let mut dock_row = row![].spacing(4).align_y(Alignment::Center);
        for app in self.apps.iter().filter(|a| a.pinned) {
            let running = self.is_app_running(app);
            let badge_color = match app.kind {
                AppKind::Browser => Color::from_rgb(0.35, 0.82, 1.0),
                AppKind::Ide => Color::from_rgb(0.48, 0.62, 1.0),
                AppKind::AiAgent => Color::from_rgb(0.86, 0.56, 1.0),
                AppKind::System => Color::from_rgb(0.35, 0.92, 0.72),
                AppKind::WindowsExe => Color::from_rgb(0.98, 0.72, 0.30),
            };
            let dot_color = if running {
                Color::from_rgb(0.22, 0.85, 1.0)
            } else {
                Color::TRANSPARENT
            };
            let btn = button(
                column![
                    row![
                        container(text(&app.icon_badge).size(9).color(badge_color))
                            .padding([2, 5])
                            .style(badge_chip_style),
                        text(&app.name).size(11),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                    text("━━").size(5).color(dot_color),
                ]
                .align_x(Alignment::Center)
                .spacing(1),
            )
            .padding([5, 8])
            .style(move |t, s| pill_button_style(t, s, running))
            .on_press(Message::LaunchApp(
                app.command.clone(),
                app.args.clone(),
                app.name.clone(),
            ));
            dock_row = dock_row.push(btn);
        }
        let center_island = container(dock_row)
            .padding([4, 6])
            .style(glass_island_style);

        // 3. Superpower Island — Koda Hub + Port Radar + AI Radar + Clipboard Vault
        let enabled_skills = self.skills.iter().filter(|s| s.enabled).count();
        let hub_active = self.panel == ActivePanel::KodaHub;
        let port_active = self.panel == ActivePanel::PortRadar;
        let ai_active = self.panel == ActivePanel::AiRadar;
        let clip_active = self.panel == ActivePanel::Clipboard;

        let port_label = if let Some(first) = self.active_ports.first() {
            if self.active_ports.len() == 1 {
                format!("● :{}", first.port)
            } else {
                format!("● :{} +{}", first.port, self.active_ports.len() - 1)
            }
        } else {
            "Ports".into()
        };

        let ai_label = if let Some(m) = &self.ai_radar.active_local_model {
            format!("AI · {}", shorten(m, 12))
        } else if self.ai_radar.ollama_online {
            "AI · Local".into()
        } else {
            "AI".into()
        };

        let koda_island = container(
            row![
                button(
                    row![
                        text("⚡").size(12).color(Color::from_rgb(0.96, 0.76, 0.25)),
                        text(format!("Hub · {enabled_skills}")).size(11),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([7, 9])
                .style(move |t, s| pill_button_style(t, s, hub_active))
                .on_press(Message::TogglePanel(ActivePanel::KodaHub)),
                button(
                    text(port_label).size(11).color(if self.active_ports.is_empty() {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.65)
                    } else {
                        Color::from_rgb(0.30, 0.95, 0.62)
                    }),
                )
                .padding([7, 8])
                .style(move |t, s| pill_button_style(t, s, port_active))
                .on_press(Message::TogglePanel(ActivePanel::PortRadar)),
                button(
                    text(ai_label).size(11).color(if self.ai_radar.ollama_online {
                        Color::from_rgb(0.75, 0.62, 1.0)
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.72)
                    }),
                )
                .padding([7, 8])
                .style(move |t, s| pill_button_style(t, s, ai_active))
                .on_press(Message::TogglePanel(ActivePanel::AiRadar)),
                button(
                    text(format!("Clip · {}", self.clipboard_history.len())).size(11),
                )
                .padding([7, 8])
                .style(move |t, s| pill_button_style(t, s, clip_active))
                .on_press(Message::TogglePanel(ActivePanel::Clipboard)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding(4)
        .style(glass_island_style);

        // 4. Right Island — Live Telemetry (CPU / RAM / GTX 1650 °C) + Clock + Quick Settings
        let qs_active = self.panel == ActivePanel::QuickSettings;
        let ntsync_dot = if self.snapshot.ntsync_ready {
            Color::from_rgb(0.30, 0.94, 0.58)
        } else {
            Color::from_rgb(0.98, 0.75, 0.32)
        };
        let telemetry_text = if let Some(gpu) = &self.snapshot.gpu {
            format!(
                "{:.0}% · {} MB · {}°C",
                self.snapshot.cpu_percent, self.snapshot.used_ram_mb, gpu.temp_c
            )
        } else {
            format!(
                "{:.0}% · {} MB",
                self.snapshot.cpu_percent, self.snapshot.used_ram_mb
            )
        };

        let right_island = container(
            button(
                row![
                    text("●").size(9).color(ntsync_dot),
                    text(telemetry_text)
                        .size(11)
                        .color(Color::from_rgba(0.82, 0.90, 1.0, 0.90)),
                    Space::with_width(5),
                    column![
                        text(&self.clock_str).size(12),
                        text(&self.date_str)
                            .size(9)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.58)),
                    ]
                    .align_x(Alignment::End),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(move |t, s| pill_button_style(t, s, qs_active))
            .on_press(Message::TogglePanel(ActivePanel::QuickSettings)),
        )
        .padding(4)
        .style(glass_island_style);

        row![
            left_island,
            horizontal_space(),
            center_island,
            Space::with_width(6),
            koda_island,
            horizontal_space(),
            right_island,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    }

    /// Windows-style Start Menu + Spotlight Math (`= 16*1024`) + Quick Commands (`> doctor`).
    fn view_start_overlay(&self) -> Element<'_, Message> {
        let q = self.search_query.to_lowercase();
        let filtered: Vec<&AppEntry> = self
            .apps
            .iter()
            .filter(|a| {
                q.is_empty()
                    || q.starts_with('=')
                    || q.starts_with('>')
                    || a.name.to_lowercase().contains(&q)
                    || a.subtitle.to_lowercase().contains(&q)
            })
            .collect();

        let search_input = text_input(
            "Search apps/.exe  |  '= 1024*16' math  |  '> wallpaper aurora', '> doctor', '> kill 3000'",
            &self.search_query,
        )
        .on_input(Message::SearchChanged)
        .on_submit(Message::RunSpotlightSubmit)
        .padding(10)
        .size(13);

        let mut app_list = column![].spacing(7);

        // Live Spotlight calculator preview
        if let Some(expr) = self.search_query.trim().strip_prefix('=') {
            if let Some(ans) = eval_simple_math(expr) {
                app_list = app_list.push(
                    button(
                        row![
                            text("= ").size(16).color(Color::from_rgb(0.35, 0.85, 1.0)),
                            text(format!("{ans}   (Press Enter or Click to Copy)")).size(15),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(12)
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::CopyClip(ans)),
                );
            }
        } else if let Some(cmd) = self.search_query.trim().strip_prefix('>') {
            app_list = app_list.push(
                button(text(format!("Run OS Command: > {cmd}  (Press Enter)")).size(14))
                    .width(Length::Fill)
                    .padding(12)
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::RunSpotlightSubmit),
            );
        }

        for app in filtered {
            let kind_tag = match app.kind {
                AppKind::Browser => "BROWSER",
                AppKind::Ide => "IDE",
                AppKind::AiAgent => "AI AGENT",
                AppKind::System => "RUST CORE",
                AppKind::WindowsExe => "WINDOWS .EXE",
            };
            let item = button(
                row![
                    container(text(&app.icon_badge).size(11))
                        .padding([6, 9])
                        .style(badge_chip_style),
                    column![
                        text(&app.name).size(14),
                        text(&app.subtitle)
                            .size(11)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.58)),
                    ]
                    .spacing(2),
                    horizontal_space(),
                    container(text(kind_tag).size(10).color(Color::from_rgb(0.65, 0.85, 1.0)))
                        .padding([3, 7])
                        .style(badge_chip_style),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(|t, s| pill_button_style(t, s, false))
            .on_press(Message::LaunchApp(
                app.command.clone(),
                app.args.clone(),
                app.name.clone(),
            ));
            app_list = app_list.push(item);
        }

        let exe_runner_bar = row![
            text_input(
                "Run any Windows .exe or .msi path via Wine 12 + ntsync...",
                &self.exe_path_input
            )
            .on_input(Message::ExePathChanged)
            .on_submit(Message::LaunchCustomExe)
            .padding(9)
            .size(13),
            button(text("Run .exe").size(13))
                .padding([9, 14])
                .style(|t, s| pill_button_style(t, s, true))
                .on_press(Message::LaunchCustomExe),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let card = container(
            column![
                row![
                    text("VetraOS · Spotlight & Start").size(18),
                    horizontal_space(),
                    text("Rust + Wine 12 ntsync")
                        .size(12)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.50)),
                ]
                .align_y(Alignment::Center),
                search_input,
                scrollable(app_list).height(Length::Fixed(345.0)),
                exe_runner_bar,
            ]
            .spacing(14),
        )
        .width(Length::Fixed(680.0))
        .padding(20)
        .style(glass_panel_style);

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Start)
            .align_y(Alignment::End)
            .into()
    }

    /// Koda Hub: 4 Tabs — Skills Vault | New Project | WinBox (.exe) | Time-Machine Rewind.
    fn view_koda_hub_overlay(&self) -> Element<'_, Message> {
        let is_skills = self.hub_tab == HubTab::Skills;
        let is_bp = self.hub_tab == HubTab::Blueprints;
        let is_win = self.hub_tab == HubTab::WinBox;
        let is_rewind = self.hub_tab == HubTab::Rewind;

        let header = row![
            column![
                text("Koda Hub · Command Center").size(18),
                text(format!(
                    "{} skills · {} Time-Machine checkpoints · Wine 12 ntsync",
                    self.skills.len(),
                    self.rewind_items.len()
                ))
                .size(12)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.58)),
            ]
            .spacing(2),
            horizontal_space(),
            button(text("Skills Vault").size(12))
                .padding([7, 11])
                .style(move |t, s| pill_button_style(t, s, is_skills))
                .on_press(Message::SwitchHubTab(HubTab::Skills)),
            button(text("New Project").size(12))
                .padding([7, 11])
                .style(move |t, s| pill_button_style(t, s, is_bp))
                .on_press(Message::SwitchHubTab(HubTab::Blueprints)),
            button(text("WinBox (.exe)").size(12))
                .padding([7, 11])
                .style(move |t, s| pill_button_style(t, s, is_win))
                .on_press(Message::SwitchHubTab(HubTab::WinBox)),
            button(text("Time-Machine").size(12))
                .padding([7, 11])
                .style(move |t, s| pill_button_style(t, s, is_rewind))
                .on_press(Message::SwitchHubTab(HubTab::Rewind)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let agent_bar = row![
            quick_agent_btn("Antigravity", "antigravity-app", vec![]),
            quick_agent_btn("Claude Desktop", "claude-desktop", vec![]),
            quick_agent_btn("VS Code", "code", vec![]),
            quick_agent_btn(
                "OpenCode (Safe Box)",
                "alacritty",
                vec!["-e".into(), "vibe-box".into(), "opencode".into()]
            ),
            quick_agent_btn(
                "Claude Code (Safe Box)",
                "alacritty",
                vec!["-e".into(), "vibe-box".into(), "claude".into()]
            ),
            quick_agent_btn("Koda Wizard", "alacritty", vec!["-e".into(), "vibe-wizard".into()]),
        ]
        .spacing(7);

        let body: Element<'_, Message> = match self.hub_tab {
            HubTab::Skills => self.view_skills_tab(),
            HubTab::Blueprints => self.view_blueprints_tab(),
            HubTab::WinBox => self.view_winbox_tab(),
            HubTab::Rewind => self.view_rewind_tab(),
        };

        let card = container(column![header, agent_bar, body].spacing(14))
            .width(Length::Fixed(1100.0))
            .padding(20)
            .style(glass_panel_style);

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .into()
    }

    fn view_skills_tab(&self) -> Element<'_, Message> {
        let categories = [
            "All",
            "Engineering",
            "Design & UI",
            "Agents & AI",
            "Growth & Content",
            "Utilities",
        ];

        let mut cat_row = row![].spacing(6);
        for cat in categories {
            let active = self.skill_category == cat;
            cat_row = cat_row.push(
                button(text(cat).size(12))
                    .padding([5, 10])
                    .style(move |t, s| pill_button_style(t, s, active))
                    .on_press(Message::SkillCategorySelected(cat.to_string())),
            );
        }

        let sq = self.skill_search.to_lowercase();
        let filtered_skills: Vec<&SkillInfo> = self
            .skills
            .iter()
            .filter(|s| {
                (self.skill_category == "All" || s.category == self.skill_category)
                    && (sq.is_empty()
                        || s.id.to_lowercase().contains(&sq)
                        || s.name.to_lowercase().contains(&sq)
                        || s.source.to_lowercase().contains(&sq)
                        || s.description.to_lowercase().contains(&sq))
            })
            .collect();

        let mut skills_col = column![].spacing(6);
        for skill in filtered_skills.iter().take(80) {
            let enabled = skill.enabled;
            let toggle_label = if enabled { "ON" } else { "OFF" };
            let skill_row = container(
                row![
                    column![
                        row![
                            text(&skill.name).size(13),
                            container(
                                text(&skill.source)
                                    .size(10)
                                    .color(Color::from_rgb(0.96, 0.82, 0.38))
                            )
                            .padding([2, 6])
                            .style(badge_chip_style),
                            container(
                                text(&skill.category)
                                    .size(10)
                                    .color(Color::from_rgb(0.68, 0.86, 1.0))
                            )
                            .padding([2, 6])
                            .style(badge_chip_style),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center),
                        text(shorten(&skill.description, 105))
                            .size(11)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.64)),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    button(text(toggle_label).size(11))
                        .padding([5, 12])
                        .style(move |t, s| pill_button_style(t, s, enabled))
                        .on_press(Message::ToggleSkill(skill.id.clone())),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .style(subtle_card_style);

            skills_col = skills_col.push(skill_row);
        }

        let mut curated_col = column![
            row![
                text("Top-Starred Packs")
                    .size(13)
                    .color(Color::from_rgb(0.95, 0.80, 0.35)),
                horizontal_space(),
                button(text("Sync All").size(11))
                    .padding([4, 9])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::SyncSkillsNow),
                button(text("Pull").size(11))
                    .padding([4, 9])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::PullCuratedSkills),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        for repo in &self.curated {
            curated_col = curated_col.push(
                container(
                    column![
                        row![
                            text(&repo.name).size(12),
                            horizontal_space(),
                            text(&repo.stars_hint)
                                .size(10)
                                .color(Color::from_rgb(0.96, 0.82, 0.38)),
                        ],
                        text(&repo.repo)
                            .size(10)
                            .color(Color::from_rgb(0.55, 0.80, 1.0)),
                    ]
                    .spacing(2),
                )
                .padding([6, 10])
                .width(Length::Fill)
                .style(subtle_card_style),
            );
        }

        row![
            column![
                row![
                    text_input(
                        "Filter skills by name or pack (ponytail, ecc, superpowers, design...)",
                        &self.skill_search
                    )
                    .on_input(Message::SkillSearchChanged)
                    .padding(9)
                    .size(13),
                    button(text("Refresh").size(12))
                        .padding([9, 12])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::RefreshVault),
                ]
                .spacing(8),
                cat_row,
                scrollable(skills_col).height(Length::Fixed(345.0)),
            ]
            .spacing(10)
            .width(Length::FillPortion(7)),
            container(scrollable(curated_col).height(Length::Fixed(420.0)))
                .width(Length::FillPortion(4))
                .padding([4, 4]),
        ]
        .spacing(16)
        .into()
    }

    fn view_blueprints_tab(&self) -> Element<'_, Message> {
        let mut cards = column![].spacing(10);
        for bp in &self.blueprints {
            let id = bp.id.to_string();
            cards = cards.push(
                container(
                    row![
                        column![
                            text(bp.name).size(14),
                            text(bp.stack)
                                .size(11)
                                .color(Color::from_rgb(0.56, 0.82, 1.0)),
                            text(bp.description)
                                .size(12)
                                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.65)),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        row![
                            button(text("Antigravity").size(12))
                                .padding([7, 11])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::CreateBlueprint(
                                    id.clone(),
                                    "antigravity-app".into()
                                )),
                            button(text("VS Code").size(12))
                                .padding([7, 11])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::CreateBlueprint(id.clone(), "code".into())),
                            button(text("Zed").size(12))
                                .padding([7, 11])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::CreateBlueprint(id, "zed".into())),
                        ]
                        .spacing(6),
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center),
                )
                .padding(14)
                .style(subtle_card_style),
            );
        }

        column![
            row![
                text("Project Name (created in ~/Projects/):").size(13),
                text_input("my-koda-app", &self.new_project_name)
                    .on_input(Message::ProjectNameChanged)
                    .padding(8)
                    .size(13)
                    .width(Length::Fixed(280.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            scrollable(cards).height(Length::Fixed(375.0)),
        ]
        .spacing(12)
        .into()
    }

    /// WinBox (.exe) Manager Tab: 1-Click Windows .exe/.msi runner with GTX 1650 Turbo & Isolated Bottles.
    fn view_winbox_tab(&self) -> Element<'_, Message> {
        let gpu_on = self.exe_gpu_turbo;
        let iso_on = self.exe_isolated;

        let controls = container(
            row![
                button(
                    text(if gpu_on {
                        "GTX 1650 Turbo: ON"
                    } else {
                        "GTX 1650 Turbo: OFF"
                    })
                    .size(12)
                )
                .padding([7, 12])
                .style(move |t, s| pill_button_style(t, s, gpu_on))
                .on_press(Message::ToggleExeGpuTurbo),
                button(
                    text(if iso_on {
                        "Isolated Bottle: ON"
                    } else {
                        "Isolated Bottle: OFF"
                    })
                    .size(12)
                )
                .padding([7, 12])
                .style(move |t, s| pill_button_style(t, s, iso_on))
                .on_press(Message::ToggleExeIsolated),
                horizontal_space(),
                button(text("Open C:\\ Drive").size(12))
                    .padding([7, 12])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::OpenCDrive),
                button(text("Install VC++ / DXVK").size(12))
                    .padding([7, 12])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::RunExeRuntimeSetup),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(12)
        .style(subtle_card_style);

        let exe_input = row![
            text_input(
                "Paste path to any Windows .exe or .msi (e.g. ~/Downloads/Setup.exe)",
                &self.exe_path_input
            )
            .on_input(Message::ExePathChanged)
            .on_submit(Message::LaunchCustomExe)
            .padding(9)
            .size(13),
            button(text("Launch with Wine 12").size(12))
                .padding([9, 14])
                .style(|t, s| pill_button_style(t, s, true))
                .on_press(Message::LaunchCustomExe),
        ]
        .spacing(8);

        let win_apps: Vec<&AppEntry> = self
            .apps
            .iter()
            .filter(|a| a.kind == AppKind::WindowsExe)
            .collect();

        let mut list = column![].spacing(7);
        if win_apps.is_empty() {
            list = list.push(
                container(
                    text("Drop any .exe or .msi into ~/Downloads, ~/Desktop, or ~/WindowsApps and click Refresh — or double-click it directly in Files!")
                        .size(12)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.62)),
                )
                .padding(16)
                .width(Length::Fill)
                .style(subtle_card_style),
            );
        } else {
            for app in win_apps {
                let raw_path = app.args.get(1).cloned().unwrap_or_default();
                list = list.push(
                    container(
                        row![
                            container(text(&app.icon_badge).size(10).color(Color::from_rgb(0.98, 0.72, 0.30)))
                                .padding([4, 7])
                                .style(badge_chip_style),
                            column![
                                text(&app.name).size(13),
                                text(&app.subtitle)
                                    .size(11)
                                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.56)),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text("Launch").size(12))
                                .padding([6, 12])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::LaunchApp(
                                    app.command.clone(),
                                    app.args.clone(),
                                    app.name.clone(),
                                )),
                            button(text("Pin").size(12))
                                .padding([6, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::PinExe(raw_path)),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 12])
                    .style(subtle_card_style),
                );
            }
        }

        column![controls, exe_input, scrollable(list).height(Length::Fixed(295.0))]
            .spacing(12)
            .into()
    }

    /// Time-Machine Rewind Tab: Instant workspace checkpoints saved automatically before AI agents!
    fn view_rewind_tab(&self) -> Element<'_, Message> {
        let top_bar = container(
            row![
                column![
                    text("VetraOS Time-Machine (Undo Anything)").size(14),
                    text("Every AI agent launched via Safe Box automatically saves a checkpoint here first.")
                        .size(11)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.62)),
                ]
                .spacing(2),
                horizontal_space(),
                button(text("+ Save Checkpoint Now").size(12))
                    .padding([8, 13])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::RewindSnapNow),
            ]
            .align_y(Alignment::Center),
        )
        .padding(12)
        .style(subtle_card_style);

        let mut list = column![].spacing(7);
        if self.rewind_items.is_empty() {
            list = list.push(
                container(
                    text("No checkpoints saved yet. Click '+ Save Checkpoint Now' or launch OpenCode / Claude Code via Safe Box.")
                        .size(12)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.62)),
                )
                .padding(16)
                .width(Length::Fill)
                .style(subtle_card_style),
            );
        } else {
            for item in &self.rewind_items {
                list = list.push(
                    container(
                        row![
                            column![
                                row![
                                    text(&item.note).size(13),
                                    text(&item.timestamp)
                                        .size(11)
                                        .color(Color::from_rgb(0.45, 0.85, 1.0)),
                                ]
                                .spacing(10),
                                text(&item.project_dir)
                                    .size(11)
                                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.56)),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text("Rewind Restore").size(12))
                                .padding([6, 12])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::RewindRestore(item.id.clone())),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 12])
                    .style(subtle_card_style),
                );
            }
        }

        column![top_bar, scrollable(list).height(Length::Fixed(340.0))]
            .spacing(12)
            .into()
    }

    /// Live Localhost Port Radar with 1-Click Open, Public HTTPS Share Tunnel, and Kill.
    fn view_port_radar_overlay(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(8);
        if self.active_ports.is_empty() {
            list = list.push(
                container(
                    text("No dev servers detected right now (watching :3000, :5173, :8000, :8080, :11434...).")
                        .size(12)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.62)),
                )
                .padding(14)
                .width(Length::Fill)
                .style(subtle_card_style),
            );
        } else {
            for p in &self.active_ports {
                list = list.push(
                    container(
                        row![
                            column![
                                text(format!(":{} · {}", p.port, p.label)).size(13),
                                text(&p.url)
                                    .size(11)
                                    .color(Color::from_rgb(0.55, 0.85, 1.0)),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text("Open").size(11))
                                .padding([6, 10])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::OpenPort(p.url.clone())),
                            button(text("Share URL").size(11))
                                .padding([6, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::SharePort(p.port)),
                            button(text("Kill").size(11))
                                .padding([6, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::KillPort(p.port)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 12])
                    .style(subtle_card_style),
                );
            }
        }

        let card = container(
            column![
                row![
                    text("Localhost Port Radar").size(17),
                    horizontal_space(),
                    text(format!("{} live", self.active_ports.len()))
                        .size(12)
                        .color(Color::from_rgb(0.35, 0.96, 0.62)),
                ]
                .align_y(Alignment::Center),
                scrollable(list).height(Length::Fixed(250.0)),
            ]
            .spacing(12),
        )
        .width(Length::Fixed(480.0))
        .padding(18)
        .style(glass_panel_style);

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .into()
    }

    /// AI Radar Popover: Cloud API Keys, Claude Sessions, Live Local Ollama Models & 1-Click Pulls.
    fn view_ai_radar_overlay(&self) -> Element<'_, Message> {
        let key_badge = |name: &str, active: bool| {
            container(
                text(format!("{name}: {}", if active { "READY" } else { "unset" }))
                    .size(11)
                    .color(if active {
                        Color::from_rgb(0.35, 0.95, 0.62)
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.48)
                    }),
            )
            .padding([5, 9])
            .style(badge_chip_style)
        };

        let mut models_col = column![].spacing(6);
        if self.ai_radar.ollama_models.is_empty() {
            models_col = models_col.push(
                text("No local Ollama models pulled yet — click a GTX 1650 model below to download:")
                    .size(11)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.60)),
            );
        } else {
            for m in &self.ai_radar.ollama_models {
                let loaded = m.loaded;
                models_col = models_col.push(
                    container(
                        row![
                            column![
                                text(format!(
                                    "{} {}",
                                    if loaded { "●" } else { "○" },
                                    m.name
                                ))
                                .size(12),
                                text(format!(
                                    "{:.1} GB · {}",
                                    m.size_gb,
                                    if loaded { "LOADED IN VRAM" } else { "On disk" }
                                ))
                                .size(10)
                                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.58)),
                            ]
                            .width(Length::Fill),
                            button(text("Chat").size(11))
                                .padding([5, 10])
                                .style(move |t, s| pill_button_style(t, s, loaded))
                                .on_press(Message::RunOllamaModel(m.name.clone())),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding([7, 10])
                    .style(subtle_card_style),
                );
            }
        }

        let quick_pulls = row![
            button(text("Pull Qwen-Coder 3B (GTX 1650)").size(11))
                .padding([6, 10])
                .style(|t, s| pill_button_style(t, s, true))
                .on_press(Message::PullOllamaModel("qwen2.5-coder:3b".into())),
            button(text("Pull Qwen-Coder 7B").size(11))
                .padding([6, 10])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::PullOllamaModel("qwen2.5-coder:7b".into())),
        ]
        .spacing(8);

        let card = container(
            column![
                row![
                    text("AI Radar · Cloud & Local Ollama").size(17),
                    horizontal_space(),
                    text(if self.ai_radar.ollama_online {
                        "Ollama: ONLINE"
                    } else {
                        "Ollama: standby"
                    })
                    .size(11)
                    .color(Color::from_rgb(0.75, 0.62, 1.0)),
                ]
                .align_y(Alignment::Center),
                row![
                    key_badge("Anthropic", self.ai_radar.anthropic_key),
                    key_badge("Gemini", self.ai_radar.gemini_key),
                    key_badge("OpenAI", self.ai_radar.openai_key),
                ]
                .spacing(8),
                text(format!(
                    "Local Claude Code transcripts tracked: {}",
                    self.ai_radar.claude_sessions_found
                ))
                .size(11)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.55)),
                scrollable(models_col).height(Length::Fixed(150.0)),
                quick_pulls,
            ]
            .spacing(10),
        )
        .width(Length::Fixed(470.0))
        .padding(18)
        .style(glass_panel_style);

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .into()
    }

    /// Smooth Clipboard Vault Popover (`Win+V` vibe) with 1-Click Re-Copy & AI Error Diagnosis.
    fn view_clipboard_overlay(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(7);
        if self.clipboard_history.is_empty() {
            list = list.push(
                container(
                    text("Copy any code snippet, command, or terminal error — it appears here automatically.")
                        .size(12)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.60)),
                )
                .padding(14)
                .width(Length::Fill)
                .style(subtle_card_style),
            );
        } else {
            for item in &self.clipboard_history {
                let mut actions = row![
                    button(text("Copy").size(11))
                        .padding([5, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::CopyClip(item.text.clone())),
                ]
                .spacing(6);

                if item.looks_like_error {
                    actions = actions.push(
                        button(text("Explain Error").size(11))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::ExplainClip(item.text.clone())),
                    );
                }

                list = list.push(
                    container(
                        row![
                            text(&item.preview).size(12).width(Length::Fill),
                            actions,
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 11])
                    .style(subtle_card_style),
                );
            }
        }

        let card = container(
            column![
                row![
                    text("Clipboard Vault").size(17),
                    horizontal_space(),
                    text(format!("{} saved", self.clipboard_history.len()))
                        .size(12)
                        .color(Color::from_rgb(0.45, 0.85, 1.0)),
                ]
                .align_y(Alignment::Center),
                scrollable(list).height(Length::Fixed(290.0)),
            ]
            .spacing(12),
        )
        .width(Length::Fixed(520.0))
        .padding(18)
        .style(glass_panel_style);

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .into()
    }

    /// Quick Settings with Real Audio, Brightness, Wi-Fi, Wallpaper Switcher, & NVIDIA GPU Telemetry.
    fn view_quick_settings_overlay(&self) -> Element<'_, Message> {
        let mut wifi_col = column![].spacing(5);
        if self.sys_controls.networks.is_empty() {
            wifi_col = wifi_col.push(
                text("No Wi-Fi scan results (or wired/VM connection)")
                    .size(11)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.55)),
            );
        } else {
            for net in &self.sys_controls.networks {
                let active = net.active;
                wifi_col = wifi_col.push(
                    button(
                        row![
                            text(if active { "●" } else { "○" }).size(11),
                            text(&net.ssid).size(12),
                            horizontal_space(),
                            text(&net.signal)
                                .size(11)
                                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.65)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([6, 10])
                    .style(move |t, s| pill_button_style(t, s, active))
                    .on_press(Message::ConnectWifi(net.ssid.clone())),
                );
            }
        }

        let mute_txt = if self.sys_controls.muted {
            "Unmute"
        } else {
            "Mute"
        };
        let is_obsidian = self.active_wallpaper == "obsidian";
        let is_aurora = self.active_wallpaper == "aurora";

        let gpu_line = if let Some(gpu) = &self.snapshot.gpu {
            format!(
                "dGPU: {} · {}°C · {}/{} MB VRAM",
                gpu.name, gpu.temp_c, gpu.vram_used_mb, gpu.vram_total_mb
            )
        } else {
            format!("GPU: {}", vibe_core::telemetry::graphics_maker())
        };

        let card = container(
            column![
                text("Quick Settings · VetraOS").size(17),
                container(
                    column![
                        row![
                            text(format!(
                                "Volume: {}%{}",
                                self.sys_controls.volume_percent,
                                if self.sys_controls.muted { " (Muted)" } else { "" }
                            ))
                            .size(12),
                            horizontal_space(),
                            button(text("-").size(12))
                                .padding([4, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::VolumeDelta(-5)),
                            button(text("+").size(12))
                                .padding([4, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::VolumeDelta(5)),
                            button(text(mute_txt).size(11))
                                .padding([4, 9])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::ToggleMute),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        row![
                            text(format!("Brightness: {}%", self.sys_controls.brightness_percent))
                                .size(12),
                            horizontal_space(),
                            button(text("-").size(12))
                                .padding([4, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::BrightnessDelta(-10)),
                            button(text("+").size(12))
                                .padding([4, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::BrightnessDelta(10)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        row![
                            text("Wallpaper:").size(12),
                            horizontal_space(),
                            button(text("Obsidian").size(11))
                                .padding([4, 10])
                                .style(move |t, s| pill_button_style(t, s, is_obsidian))
                                .on_press(Message::SwitchWallpaper("obsidian".into())),
                            button(text("Aurora").size(11))
                                .padding([4, 10])
                                .style(move |t, s| pill_button_style(t, s, is_aurora))
                                .on_press(Message::SwitchWallpaper("aurora".into())),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(8),
                )
                .padding(12)
                .width(Length::Fill)
                .style(subtle_card_style),
                container(
                    column![
                        text(format!(
                            "Wi-Fi · {}",
                            self.sys_controls
                                .active_wifi
                                .as_deref()
                                .unwrap_or("Disconnected / Wired")
                        ))
                        .size(12)
                        .color(Color::from_rgb(0.65, 0.85, 1.0)),
                        scrollable(wifi_col).height(Length::Fixed(95.0)),
                    ]
                    .spacing(6),
                )
                .padding(12)
                .width(Length::Fill)
                .style(subtle_card_style),
                container(
                    column![
                        text(format!(
                            "RAM: {} MB / {} MB · CPU: {:.1}%",
                            self.snapshot.used_ram_mb,
                            self.snapshot.total_ram_mb,
                            self.snapshot.cpu_percent
                        ))
                        .size(12),
                        text(gpu_line)
                            .size(11)
                            .color(Color::from_rgb(0.45, 0.90, 0.72)),
                        text(format!(
                            "Linux ntsync: {} · Wine 12: {}",
                            if self.snapshot.ntsync_ready {
                                "ACTIVE"
                            } else {
                                "Fallback"
                            },
                            if self.snapshot.wine_available {
                                "Ready"
                            } else {
                                "ISO Only"
                            }
                        ))
                        .size(11),
                    ]
                    .spacing(4),
                )
                .padding(11)
                .width(Length::Fill)
                .style(subtle_card_style),
                row![
                    button(text("Bluetooth").size(12))
                        .padding([7, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp(
                            "blueman-manager".into(),
                            vec![],
                            "Bluetooth Manager".into()
                        )),
                    button(text("Task Mgr").size(12))
                        .padding([7, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp(
                            "alacritty".into(),
                            vec!["-e".into(), "btm".into()],
                            "Task Manager".into()
                        )),
                    button(text("Wizard").size(12))
                        .padding([7, 10])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::LaunchApp(
                            "alacritty".into(),
                            vec!["-e".into(), "vibe-wizard".into()],
                            "Koda Wizard".into()
                        )),
                    horizontal_space(),
                    button(text("Exit").size(12))
                        .padding([7, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::CloseShell),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        )
        .width(Length::Fixed(420.0))
        .padding(18)
        .style(glass_panel_style);

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .into()
    }
}

/// Evaluates simple binary math expressions (`= 1024 * 16`, `= 500 + 250`, etc.) in Spotlight.
fn eval_simple_math(expr: &str) -> Option<String> {
    let clean = expr.trim();
    for (op, ch) in [('+', '+'), ('-', '-'), ('*', '*'), ('/', '/')] {
        if let Some((l, r)) = clean.split_once(ch) {
            let a: f64 = l.trim().parse().ok()?;
            let b: f64 = r.trim().parse().ok()?;
            let res = match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                '/' if b != 0.0 => a / b,
                _ => return None,
            };
            if (res - res.round()).abs() < 1e-9 {
                return Some(format!("{}", res.round() as i64));
            }
            return Some(format!("{res:.4}"));
        }
    }
    None
}

fn quick_agent_btn(label: &str, cmd: &str, args: Vec<String>) -> Element<'static, Message> {
    button(text(label.to_string()).size(12))
        .padding([6, 11])
        .style(|t, s| pill_button_style(t, s, false))
        .on_press(Message::LaunchApp(cmd.to_string(), args, label.to_string()))
        .into()
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

fn desktop_backdrop_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.03, 0.05, 0.09, 0.65))),
        text_color: Some(Color::from_rgb(0.95, 0.97, 1.0)),
        ..container::Style::default()
    }
}

fn glass_island_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.07, 0.10, 0.16, 0.88))),
        border: Border {
            color: Color::from_rgba(0.55, 0.78, 1.0, 0.18),
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 20.0,
        },
        ..container::Style::default()
    }
}

fn glass_panel_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.06, 0.08, 0.14, 0.94))),
        border: Border {
            color: Color::from_rgba(0.55, 0.78, 1.0, 0.20),
            width: 1.0,
            radius: 18.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.62),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 30.0,
        },
        ..container::Style::default()
    }
}

fn subtle_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.045))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    }
}

fn badge_chip_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..container::Style::default()
    }
}

fn pill_button_style(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let base_bg = if active {
        Color::from_rgba(0.20, 0.52, 0.96, 0.85)
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.04)
    };
    let bg = match status {
        button::Status::Hovered => {
            if active {
                Color::from_rgba(0.28, 0.60, 1.0, 0.95)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.12)
            }
        }
        button::Status::Pressed => Color::from_rgba(0.18, 0.45, 0.88, 0.95),
        _ => base_bg,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::from_rgb(0.96, 0.98, 1.0),
        border: Border {
            color: if active {
                Color::from_rgba(0.45, 0.78, 1.0, 0.60)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.09)
            },
            width: 1.0,
            radius: 11.0.into(),
        },
        shadow: Shadow::default(),
    }
}
