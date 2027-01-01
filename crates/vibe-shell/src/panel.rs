#[path = "panel_desktop.rs"]
mod desktop;
mod glyphs;
#[path = "panel_hub.rs"]
mod hub;
mod icons;
mod screens;
#[path = "panel_settings.rs"]
mod settings;
#[path = "panel_shell.rs"]
mod shell;
mod theme;
mod ui;

use iced::keyboard::{self, key::Named, Key};
use iced::widget::{
    button, container, horizontal_rule, horizontal_space, image, row, scrollable, slider,
    text, text_input, Space,
};
use iced::{Alignment, Element, Length, Padding, Subscription, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::{to_layer_message, Appearance, Application};
use icons::IconBank;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use shell::{step_line, Hit};
use theme::*;
use vibe_core::ai_monitor::{sample_ai_radar, AiRadarSnapshot};
use vibe_core::apps::{default_apps, discover_desktop_apps, discover_windows_exes, AppEntry, AppKind};
use vibe_core::blueprints::{builtin_blueprints, scaffold_blueprint, ProjectBlueprint};
use vibe_core::clipboard::{
    clear_clipboard_history, copy_clip, copy_to_clipboard, delete_clip, load_clipboard_history,
    pin_clip, ClipEntry,
};
use vibe_core::devtools::{
    base64_decode, base64_encode, decode_jwt, eval_math, format_json, generate_uuid_v4, minify_json,
    unix_now_summary,
};
use desktop::{Desk, DeskMsg};
use vibe_core::displays::{list_displays, DisplayOutput};
use vibe_core::diagnostics::{
    clear_error_log, load_telemetry_config, read_recent_errors, save_telemetry_config,
    preview_diagnostics_report, send_diagnostics_report, ErrorEvent, TelemetryConfig,
};
use vibe_core::runtime::runtime_path;
use vibe_core::ports::{kill_port, open_url, scan_dev_ports, share_port_tunnel, ActivePort};
use vibe_core::skills::{
    discover_skills, load_curated_manifest, load_state, save_state, SkillInfo, SkillRepoEntry,
};
use vibe_core::system_controls::{
    connect_wifi_with_password, has_saved_wifi_profile, media_action, quick_ai_ask,
    quick_ai_ask_with_model, read_system_controls, rescan_wifi, search_user_files,
    set_brightness, set_power_profile, set_volume,
    toggle_dnd, toggle_focus_mode, toggle_mute, toggle_night_light,
    SystemControlsState,
};
use vibe_core::telemetry::{SystemSnapshot, TelemetryMonitor};
use vibe_core::ui_vault::{drop_component_to_projects, load_ui_vault, UiComponentRef};
use vibe_core::updater::{
    check_for_updates, load_cached_update_status, load_updater_config, read_update_progress,
    save_updater_config, start_system_update, UpdateProgress, UpdateStatus, UpdaterConfig,
};
use vibe_core::vibe_home;

const SEARCH_ID: &str = "spotlight-search";
const RESULTS_ID: &str = "start-results";

/// Everything the launcher can start: the VetraOS set, installed programs, Windows programs.
fn load_all_apps() -> Vec<AppEntry> {
    let mut apps = default_apps();
    apps.extend(discover_desktop_apps());
    apps.extend(discover_windows_exes());
    apps
}

/// Starts a program and waits for it in the background, so it never stays behind as a zombie.
fn launch<S: AsRef<std::ffi::OsStr>>(cmd: &str, args: &[S]) -> Result<(), String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("{cmd} is not installed")
            } else {
                format!("{cmd} could not start: {e}")
            }
        })?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn run_ok(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Size of the compressed swap in memory, from `/proc/swaps`.
fn zram_label() -> String {
    let kb: u64 = fs::read_to_string("/proc/swaps")
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("/dev/zram"))
        .filter_map(|l| l.split_whitespace().nth(2)?.parse::<u64>().ok())
        .sum();
    if kb == 0 {
        "Without a compressed reserve.".into()
    } else {
        format!("{:.1} GB more as a compressed reserve.", kb as f64 / 1_048_576.0)
    }
}

/// VetraOS — Native Wayland wlr-layer-shell floating popovers, Unified Settings GUI,
/// Snip+OCR overlay, cursor-anchored right-click menus, and Hardware OSD HUD.
fn main() -> Result<(), iced_layershell::Error> {
    vibe_core::diagnostics::install_panic_hook("koda-panel");
    let mode_arg = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "start".to_string());

    let is_osd = mode_arg.starts_with("osd:");
    if !is_osd {
        let _ = fs::write(runtime_path("koda-panel.pid"), std::process::id().to_string());
        let _ = fs::write(runtime_path("koda-panel.mode"), &mode_arg);
    }
    // An unseen panel would still count as open, and the next press of its button only close it
    screens::wait_for_screen_and_watch(if is_osd { || exit_panel(true) } else { || exit_panel(false) });

    let anchor_x: Option<i32> = std::env::var("KODA_ANCHOR_X")
        .ok()
        .and_then(|s| s.parse::<i32>().ok());

    let (anchor, size, margin, kb) = if is_osd {
        (
            Anchor::Bottom,
            (300, 56),
            (0, 0, 18, 0),
            KeyboardInteractivity::None,
        )
    } else if mode_arg.starts_with("snip:") {
        (
            Anchor::Bottom,
            (520, 330),
            (0, 0, 8, 0),
            KeyboardInteractivity::OnDemand,
        )
    } else if mode_arg.starts_with("ctx:") {
        let mut parts = mode_arg.splitn(4, ':').skip(1);
        let known = parts.next().is_some_and(|id| default_apps().iter().any(|a| a.id == id));
        let open = parts.next().is_some_and(|win| win.parse::<u64>().is_ok_and(|id| id > 0));
        let w = 230u32;
        let h = 42 + 33 * (3 * open as u32 + known as u32);
        if let Some(cx) = anchor_x {
            let left = (cx - (w as i32 / 2)).max(14);
            (
                Anchor::Bottom | Anchor::Left,
                (w, h),
                (0, 0, 8, left),
                KeyboardInteractivity::OnDemand,
            )
        } else {
            (
                Anchor::Bottom,
                (w, h),
                (0, 0, 8, 0),
                KeyboardInteractivity::OnDemand,
            )
        }
    } else {
        match mode_arg.to_lowercase().as_str() {
            "start" => (
                Anchor::Bottom | Anchor::Left,
                (620, 600),
                (0, 0, 8, 14),
                // Typing must work at once, without a click into the search field first
                KeyboardInteractivity::Exclusive,
            ),
            "winx" => {
                if anchor_x.map(|cx| cx > 600).unwrap_or(false) {
                    (
                        Anchor::Bottom | Anchor::Right,
                        (260, 432),
                        (0, 14, 8, 0),
                        KeyboardInteractivity::OnDemand,
                    )
                } else {
                    (
                        Anchor::Bottom | Anchor::Left,
                        (260, 432),
                        (0, 0, 8, 14),
                        KeyboardInteractivity::OnDemand,
                    )
                }
            }
            m if m == "update" || m.starts_with("settings") => (
                Anchor::Bottom,
                (980, 620),
                (0, 0, 24, 0),
                KeyboardInteractivity::OnDemand,
            ),
            m if m.starts_with("hub") => (
                Anchor::Bottom,
                (1020, 620),
                (0, 0, 8, 0),
                KeyboardInteractivity::OnDemand,
            ),
            "ports" => {
                let w = 480u32;
                if let Some(cx) = anchor_x {
                    let left = (cx - (w as i32 / 2)).max(14);
                    (
                        Anchor::Bottom | Anchor::Left,
                        (w, 360),
                        (0, 0, 8, left),
                        KeyboardInteractivity::OnDemand,
                    )
                } else {
                    (
                        Anchor::Bottom,
                        (w, 360),
                        (0, 0, 8, 0),
                        KeyboardInteractivity::OnDemand,
                    )
                }
            }
            "ai" => {
                let w = 500u32;
                if let Some(cx) = anchor_x {
                    let left = (cx - (w as i32 / 2)).max(14);
                    (
                        Anchor::Bottom | Anchor::Left,
                        (w, 580),
                        (0, 0, 8, left),
                        KeyboardInteractivity::OnDemand,
                    )
                } else {
                    (
                        Anchor::Bottom,
                        (w, 580),
                        (0, 0, 8, 0),
                        KeyboardInteractivity::OnDemand,
                    )
                }
            }
            "clip" => {
                let w = 520u32;
                if let Some(cx) = anchor_x {
                    let left = (cx - (w as i32 / 2)).max(14);
                    (
                        Anchor::Bottom | Anchor::Left,
                        (w, 520),
                        (0, 0, 8, left),
                        KeyboardInteractivity::OnDemand,
                    )
                } else {
                    (
                        Anchor::Bottom,
                        (w, 520),
                        (0, 0, 8, 0),
                        KeyboardInteractivity::OnDemand,
                    )
                }
            }
            "notices" => (
                Anchor::Bottom | Anchor::Right,
                (392, 640),
                (0, 14, 8, 0),
                KeyboardInteractivity::OnDemand,
            ),
            "qs" => (
                Anchor::Bottom | Anchor::Right,
                (392, 640),
                (0, 14, 8, 0),
                KeyboardInteractivity::OnDemand,
            ),
            _ => (
                Anchor::Bottom | Anchor::Left,
                (620, 600),
                (0, 0, 8, 14),
                KeyboardInteractivity::OnDemand,
            ),
        }
    };

    KodaPanel::run(Settings {
        flags: mode_arg,
        layer_settings: LayerShellSettings {
            size: Some(size),
            exclusive_zone: 0,
            anchor,
            margin,
            layer: Layer::Overlay,
            keyboard_interactivity: kb,
            start_mode: StartMode::Active,
            events_transparent: is_osd,
        },
        fonts: fonts(),
        default_font: INTER,
        ..Default::default()
    })
}

fn remove_own_pid_files() {
    let my_pid = std::process::id().to_string();
    let owned = fs::read_to_string(runtime_path("koda-panel.pid"))
        .map(|s| s.trim() == my_pid)
        .unwrap_or(true);
    if owned {
        let _ = fs::remove_file(runtime_path("koda-panel.pid"));
        let _ = fs::remove_file(runtime_path("koda-panel.mode"));
    }
}

fn exit_panel(is_osd: bool) -> ! {
    if !is_osd {
        remove_own_pid_files();
    }
    std::process::exit(0);
}

fn spawn_bg<T, F>(f: F) -> Task<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            thread::spawn(move || {
                if let Ok(val) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
                    let _ = tx.send(val);
                }
            });
            rx.await.ok()
        },
        |opt| opt,
    )
    .then(|opt| match opt {
        Some(v) => Task::done(v),
        None => Task::none(),
    })
}

#[derive(Debug, Clone)]
struct OpenWinEntry {
    id: u64,
    app_id: String,
    title: String,
}

fn load_open_windows() -> Vec<OpenWinEntry> {
    let Ok(raw) = fs::read_to_string(runtime_path("koda-windows.json")) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let id = parts.next()?.parse::<u64>().ok()?;
            let app_id = parts.next().unwrap_or("").to_string();
            let title = parts.next().unwrap_or("").to_string();
            Some(OpenWinEntry { id, app_id, title })
        })
        .collect()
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

#[derive(Debug, Clone, PartialEq, Eq)]
enum PanelMode {
    Start,
    WinX,
    AppContext {
        app_id: String,
        win_id: u64,
        title: String,
    },
    Snip {
        img_path: String,
    },
    Osd {
        kind: String,
        value: u8,
    },
    Settings,
    Hub,
    Ports,
    Ai,
    Clip,
    QuickSettings,
    Notices,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HubTab {
    Skills,
    UiVault,
    Blueprints,
    Store,
    DevTools,
    WinBox,
    Rewind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Display,
    Sound,
    Input,
    Region,
    Network,
    Power,
    Shortcuts,
    WinBox,
    System,
    Update,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Dismiss,
    LoadedExes(Vec<AppEntry>),
    LoadedHubData {
        skills: Vec<SkillInfo>,
        curated: Vec<SkillRepoEntry>,
        exes: Vec<AppEntry>,
        rewinds: Vec<RewindItem>,
        ui_components: Vec<UiComponentRef>,
    },
    LoadedPorts(Vec<ActivePort>),
    LoadedAi(AiRadarSnapshot),
    LoadedClip(Vec<ClipEntry>),
    LoadedQs(SystemControlsState, SystemSnapshot),
    LoadedSettings(SystemControlsState, SystemSnapshot, Vec<DisplayOutput>),
    LoadedFiles(String, Vec<PathBuf>),
    LoadedQuickAi(String, String),
    Toast(String),
    /// First press of a button that cannot be undone: (what it is, what to tell the person)
    Arm(String, String),
    PortKilled(u16, Result<(), String>, Vec<ActivePort>),
    ClearClipboard,
    SwitchHubTab(HubTab),
    SwitchSettingsTab(SettingsTab),
    LoadedSavedStates(Vec<vibe_core::updater::SavedState>),
    RestoreState(String),
    DeleteState(String),
    StateRestored(Result<String, String>),
    SwitchPanelMode(String),
    SearchChanged(String),
    /// Arrow keys in the start menu
    MovePick(i32),
    RunSpotlightSubmit,
    ExePathChanged(String),
    LaunchApp(String, Vec<String>),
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
    AiPromptChanged(String),
    AiPromptSubmit,
    AiModelSelect(String),
    LoadedAiChat(String),
    CopyClip(String),
    CopyEntry(ClipEntry),
    PinClip(ClipEntry, bool),
    DeleteClip(ClipEntry),
    ClipChanged(Result<(), String>, Vec<ClipEntry>),
    Desk(DeskMsg),
    ScreenOff,
    ExplainClip(String),
    RewindSnapNow,
    RewindRestore(String),
    RewindDone(String, Vec<RewindItem>),
    VolumeSlide(u8),
    ToggleMute,
    BrightnessSlide(u8),
    SetPowerProfile(String),
    ToggleNightLight,
    ToggleDnd,
    ToggleFocus,
    LockScreen,
    MediaAction(String),
    RescanWifi,
    SelectWifi(String, String),
    WifiPassChanged(String),
    SubmitWifiConnect,
    WifiConnectFinished(String, Result<(), String>, SystemControlsState, SystemSnapshot),
    CancelWifiPass,
    SwitchWallpaper(String),
    SystemPower(String),
    WindowCommand(String),
    SnipAnnotate(String),
    SnipCopyImage(String),
    SnipAskAi,
    UiSearchChanged(String),
    UiCategorySelected(String),
    UiCopyCode(String, String),
    UiDropComponent(String),
    DevInputChanged(String),
    DevRunTool(String),
    // Software Update (OTA)
    CheckUpdatesNow,
    UpdateStatusLoaded(UpdateStatus),
    ApplyUpdatesNow,
    UpdatePollTick,
    ToggleUpdaterAutoCheck,
    ToggleUpdaterSnapshot,
    ToggleUpdaterApt,
    ToggleUpdaterFlatpak,
    ToggleUpdaterChannel,
    // Error reports: kept on this computer unless the person sends them
    ToggleTelemetryAutoSend,
    PreviewReport,
    ReportReady(Result<String, String>),
    CloseReport,
    SendDiagnosticsNow,
    DiagnosticsSent(Result<String, String>),
    ClearDiagnosticsLog,
}

struct KodaPanel {
    mode: PanelMode,
    hub_tab: HubTab,
    settings_tab: SettingsTab,
    icons: IconBank,
    loading: bool,
    active_wallpaper: String,
    zram: String,
    armed: Option<String>,
    saved_states: Vec<vibe_core::updater::SavedState>,
    restoring: bool,
    report: Option<String>,
    desk: Desk,
    apps: Vec<AppEntry>,
    open_windows: Vec<OpenWinEntry>,
    file_results: Vec<PathBuf>,
    quick_ai_answer: String,
    snip_ocr_text: String,
    skills: Vec<SkillInfo>,
    curated: Vec<SkillRepoEntry>,
    ui_components: Vec<UiComponentRef>,
    ui_search: String,
    ui_category: String,
    dev_input: String,
    dev_output: String,
    blueprints: Vec<ProjectBlueprint>,
    active_ports: Vec<ActivePort>,
    ai_radar: AiRadarSnapshot,
    ai_chat_input: String,
    ai_chat_answer: String,
    ai_chat_busy: bool,
    ai_selected_model: Option<String>,
    clipboard_history: Vec<ClipEntry>,
    rewind_items: Vec<RewindItem>,
    sys_controls: SystemControlsState,
    snapshot: SystemSnapshot,
    displays: Vec<DisplayOutput>,
    wifi_prompt_ssid: Option<String>,
    wifi_password: String,
    exe_gpu_turbo: bool,
    exe_isolated: bool,
    search_query: String,
    picked: usize,
    exe_path_input: String,
    skill_search: String,
    skill_category: String,
    new_project_name: String,
    toast: String,
    updater_cfg: UpdaterConfig,
    update_status: UpdateStatus,
    update_checking: bool,
    update_progress: UpdateProgress,
    telemetry_cfg: TelemetryConfig,
    recent_errors: Vec<ErrorEvent>,
    telemetry_sending: bool,
}

impl Application for KodaPanel {
    type Executor = iced::executor::Default;
    type Message = Message;
    type Theme = Theme;
    type Flags = String;

    fn new(mode_str: String) -> (Self, Task<Message>) {
        let mode = if let Some(rest) = mode_str.strip_prefix("osd:") {
            let mut parts = rest.splitn(2, ':');
            let kind = parts.next().unwrap_or("Volume").to_string();
            let value = parts.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(50);
            PanelMode::Osd { kind, value }
        } else if let Some(path) = mode_str.strip_prefix("snip:") {
            PanelMode::Snip {
                img_path: path.to_string(),
            }
        } else if let Some(rest) = mode_str.strip_prefix("ctx:") {
            let mut parts = rest.splitn(3, ':');
            let app_id = parts.next().unwrap_or("dyn").to_string();
            let win_id = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let title = parts.next().unwrap_or("").to_string();
            PanelMode::AppContext {
                app_id,
                win_id,
                title,
            }
        } else {
            match mode_str.to_lowercase().as_str() {
                "winx" => PanelMode::WinX,
                m if m == "update" || m.starts_with("settings") => PanelMode::Settings,
                m if m.starts_with("hub") => PanelMode::Hub,
                "ports" => PanelMode::Ports,
                "ai" => PanelMode::Ai,
                "clip" => PanelMode::Clip,
                "qs" => PanelMode::QuickSettings,
                "notices" => PanelMode::Notices,
                _ => PanelMode::Start,
            }
        };
        // "settings:sound" opens that page
        let initial_settings_tab = match mode_str.to_lowercase().trim_start_matches("settings:") {
            "update" => SettingsTab::Update,
            "sound" => SettingsTab::Sound,
            "input" => SettingsTab::Input,
            "region" => SettingsTab::Region,
            "network" => SettingsTab::Network,
            "power" => SettingsTab::Power,
            "shortcuts" => SettingsTab::Shortcuts,
            "system" => SettingsTab::System,
            "winbox" => SettingsTab::WinBox,
            _ => SettingsTab::Display,
        };

        let initial_hub_tab = if mode_str.eq_ignore_ascii_case("hub:winbox") { HubTab::WinBox } else { HubTab::Store };

        let open_windows = if matches!(mode, PanelMode::Start) {
            load_open_windows()
        } else {
            Vec::new()
        };
        let snip_ocr_text = if matches!(mode, PanelMode::Snip { .. }) {
            fs::read_to_string(runtime_path("koda-snip-ocr.txt"))
                .unwrap_or_default()
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let cached_update = load_cached_update_status().unwrap_or_default();
        let update_prog = read_update_progress();
        let auto_check_on_open = initial_settings_tab == SettingsTab::Update && !update_prog.running;

        let init_task = match &mode {
            PanelMode::Osd { .. } => spawn_bg(|| {
                thread::sleep(Duration::from_millis(1250));
                Message::Dismiss
            }),
            PanelMode::Start => Task::batch([
                iced::widget::text_input::focus(iced::widget::text_input::Id::new(SEARCH_ID)),
                spawn_bg(|| Message::LoadedExes(load_all_apps())),
            ]),
            PanelMode::WinX | PanelMode::AppContext { .. } | PanelMode::Snip { .. } => Task::none(),
            PanelMode::Settings => {
                let t1 = spawn_bg(|| {
                    let controls = read_system_controls();
                    let mut tel = TelemetryMonitor::new();
                    let snap = tel.sample();
                    let displays = list_displays();
                    Message::LoadedSettings(controls, snap, displays)
                });
                if auto_check_on_open {
                    Task::batch([
                        t1,
                        spawn_bg(|| Message::UpdateStatusLoaded(check_for_updates())),
                        spawn_bg(|| Message::LoadedSavedStates(vibe_core::updater::saved_states())),
                    ])
                } else {
                    Task::batch([t1, desktop::load_tab(initial_settings_tab)])
                }
            }
            PanelMode::Hub => spawn_bg(|| Message::LoadedHubData {
                skills: discover_skills(),
                curated: load_curated_manifest().repos,
                exes: load_all_apps(),
                rewinds: load_rewind_items(),
                ui_components: load_ui_vault(),
            }),
            PanelMode::Ports => spawn_bg(|| Message::LoadedPorts(scan_dev_ports())),
            PanelMode::Ai => spawn_bg(|| Message::LoadedAi(sample_ai_radar())),
            PanelMode::Clip => spawn_bg(|| Message::LoadedClip(load_clipboard_history())),
            PanelMode::Notices => Task::batch([
                desktop::load_notices(),
                // For the "Do not disturb" button
                spawn_bg(|| {
                    let mut tel = TelemetryMonitor::new();
                    Message::LoadedQs(read_system_controls(), tel.sample())
                }),
            ]),
            PanelMode::QuickSettings => spawn_bg(|| {
                let controls = read_system_controls();
                let mut tel = TelemetryMonitor::new();
                let snap = tel.sample();
                Message::LoadedQs(controls, snap)
            }),
        };

        let starts_ready = matches!(
            mode,
            PanelMode::Start
                | PanelMode::WinX
                | PanelMode::AppContext { .. }
                | PanelMode::Snip { .. }
                | PanelMode::Osd { .. }
        );

        (
            Self {
                mode,
                hub_tab: initial_hub_tab,
                settings_tab: initial_settings_tab,
                icons: IconBank::load(),
                loading: !starts_ready,
                active_wallpaper: fs::read_to_string(vibe_home().join("wallpaper"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|_| "obsidian".into()),
                zram: zram_label(),
                armed: None,
                saved_states: Vec::new(),
                restoring: false,
                report: None,
                desk: Desk::new(),
                apps: default_apps(),
                open_windows,
                file_results: Vec::new(),
                quick_ai_answer: String::new(),
                snip_ocr_text,
                skills: Vec::new(),
                curated: Vec::new(),
                ui_components: Vec::new(),
                ui_search: String::new(),
                ui_category: "All".into(),
                dev_input: String::new(),
                dev_output: String::new(),
                blueprints: builtin_blueprints(),
                active_ports: Vec::new(),
                ai_radar: AiRadarSnapshot::default(),
                ai_chat_input: String::new(),
                ai_chat_answer: String::new(),
                ai_chat_busy: false,
                ai_selected_model: None,
                clipboard_history: Vec::new(),
                rewind_items: Vec::new(),
                sys_controls: SystemControlsState::default(),
                snapshot: SystemSnapshot::default(),
                displays: Vec::new(),
                wifi_prompt_ssid: None,
                wifi_password: String::new(),
                exe_gpu_turbo: true,
                exe_isolated: false,
                search_query: String::new(),
                picked: 0,
                exe_path_input: String::new(),
                skill_search: String::new(),
                skill_category: "All".into(),
                new_project_name: "my-vetra-app".into(),
                toast: String::new(),
                updater_cfg: load_updater_config(),
                update_status: cached_update,
                update_checking: auto_check_on_open,
                update_progress: update_prog,
                telemetry_cfg: load_telemetry_config(),
                recent_errors: read_recent_errors(8),
                telemetry_sending: false,
            },
            init_task,
        )
    }

    fn namespace(&self) -> String {
        String::from("koda-panel")
    }

    fn theme(&self) -> Theme {
        Theme::Dark
    }

    fn style(&self, theme: &Theme) -> Appearance {
        transparent_app_style(theme)
    }

    fn subscription(&self) -> Subscription<Message> {
        // Not `on_key_press`: that one misses Escape while a text field has the focus
        let esc = iced::event::listen_with(|event, _status, _window| match event {
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) => Some(Message::Dismiss),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::ArrowDown), .. }) => {
                Some(Message::MovePick(1))
            }
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::ArrowUp), .. }) => {
                Some(Message::MovePick(-1))
            }
            _ => None,
        });
        let desk = self.desk_ticks();
        if self.update_progress.running {
            let poll = iced::time::every(Duration::from_millis(650)).map(|_| Message::UpdatePollTick);
            Subscription::batch([esc, desk, poll])
        } else {
            Subscription::batch([esc, desk])
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let is_osd = matches!(self.mode, PanelMode::Osd { .. });
        if !matches!(message, Message::UpdatePollTick | Message::Desk(DeskMsg::DisplayTick)) {
            self.armed = None;
        }
        match message {
            Message::Dismiss => exit_panel(is_osd),
            Message::Arm(what, note) => {
                self.armed = Some(what);
                self.toast = note;
            }
            Message::Toast(t) => self.toast = t,
            Message::SwitchPanelMode(next_mode) => {
                // Remove our own PID file BEFORE spawning the replacement panel so we never delete the new PID!
                if !is_osd {
                    remove_own_pid_files();
                }
                let _ = Command::new("/usr/local/bin/koda-toggle-panel")
                    .arg(&next_mode)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                std::process::exit(0);
            }
            Message::LoadedExes(apps) => {
                self.apps = apps;
                self.loading = false;
            }
            Message::LoadedHubData {
                skills,
                curated,
                exes,
                rewinds,
                ui_components,
            } => {
                self.skills = skills;
                self.curated = curated;
                self.ui_components = ui_components;
                self.apps = exes;
                self.rewind_items = rewinds;
                self.loading = false;
            }
            Message::LoadedPorts(ports) => {
                self.active_ports = ports;
                self.loading = false;
            }
            Message::LoadedAi(ai) => {
                if self.ai_selected_model.is_none() {
                    self.ai_selected_model = ai
                        .active_local_model
                        .clone()
                        .or_else(|| {
                            ai.ollama_models
                                .iter()
                                .find(|m| m.name.to_ascii_lowercase().contains("qwen"))
                                .map(|m| m.name.clone())
                        })
                        .or_else(|| ai.ollama_models.first().map(|m| m.name.clone()));
                }
                self.ai_radar = ai;
                self.loading = false;
            }
            Message::LoadedClip(clips) => {
                self.clipboard_history = clips;
                self.loading = false;
            }
            Message::LoadedQs(controls, snap) => {
                self.sys_controls = controls;
                self.snapshot = snap;
                self.loading = false;
                if self.toast.starts_with("Scanning") || self.toast.starts_with("Connecting") {
                    self.toast.clear();
                }
            }
            Message::LoadedSettings(controls, snap, displays) => {
                self.sys_controls = controls;
                self.snapshot = snap;
                self.displays = displays;
                self.loading = false;
            }
            Message::LoadedFiles(needle, files) => {
                // An answer to what was typed earlier must not replace a newer one
                let now = self.search_query.trim().strip_prefix('/').unwrap_or("").trim();
                if now == needle {
                    self.file_results = files;
                }
            }
            Message::LoadedQuickAi(question, ans) => {
                let now = self.search_query.trim().strip_prefix('?').unwrap_or("").trim();
                if now == question {
                    self.quick_ai_answer = ans;
                }
            }
            Message::SwitchHubTab(tab) => {
                if tab == HubTab::Rewind {
                    self.rewind_items = load_rewind_items();
                }
                self.hub_tab = tab;
            }
            Message::SwitchSettingsTab(tab) => {
                self.settings_tab = tab;
                if tab == SettingsTab::Update {
                    return spawn_bg(|| Message::LoadedSavedStates(vibe_core::updater::saved_states()));
                }
                return desktop::load_tab(tab);
            }
            Message::LoadedSavedStates(states) => self.saved_states = states,
            Message::RestoreState(name) => {
                if !self.restoring && !self.update_progress.running {
                    self.restoring = true;
                    self.toast = "Going back...".into();
                    return spawn_bg(move || Message::StateRestored(vibe_core::updater::restore_saved_state(&name)));
                }
            }
            Message::DeleteState(name) => {
                if !self.restoring && !self.update_progress.running {
                    self.restoring = true;
                    self.toast = "Deleting the saved state...".into();
                    return spawn_bg(move || Message::StateRestored(vibe_core::updater::delete_saved_state(&name)));
                }
            }
            Message::StateRestored(res) => {
                self.restoring = false;
                self.toast = match res {
                    Ok(said) => said,
                    Err(e) => format!("Nothing was changed: {e}"),
                };
                return spawn_bg(|| Message::LoadedSavedStates(vibe_core::updater::saved_states()));
            }
            Message::Desk(m) => return self.update_desk(m),
            Message::SearchChanged(q) => {
                self.search_query = q.clone();
                self.picked = 0;
                self.quick_ai_answer.clear();
                if let Some(fq) = q.trim().strip_prefix('/') {
                    let needle = fq.trim().to_string();
                    if needle.len() >= 2 {
                        return spawn_bg(move || {
                            let files = search_user_files(&needle);
                            Message::LoadedFiles(needle, files)
                        });
                    }
                    self.file_results.clear();
                } else {
                    self.file_results.clear();
                }
            }
            Message::MovePick(by) => {
                self.picked = step_line(self.picked, by, self.hits().len());
                // Two lines above the chosen one stay in sight
                let y = (self.picked as f32 - 2.0).max(0.0) * 50.0;
                return scrollable::scroll_to(
                    scrollable::Id::new(RESULTS_ID),
                    scrollable::AbsoluteOffset { x: 0.0, y },
                );
            }
            Message::RunSpotlightSubmit => {
                let raw = self.search_query.trim().to_string();
                if let Some(expr) = raw.strip_prefix('=') {
                    self.toast = match eval_math(expr) {
                        Some(val) => match copy_to_clipboard(&val) {
                            Ok(_) => format!("Copied: {val}"),
                            Err(e) => format!("{val} (not copied: {e})"),
                        },
                        None => "That is not a calculation.".into(),
                    };
                } else if let Some(question) = raw.strip_prefix('?') {
                    let q = question.trim().to_string();
                    if !q.is_empty() {
                        self.quick_ai_answer = "Thinking...".into();
                        return spawn_bg(move || {
                            let ans = quick_ai_ask(&q);
                            Message::LoadedQuickAi(q, ans)
                        });
                    }
                } else if let Some(cmd) = raw.strip_prefix('>') {
                    let lower = cmd.trim().to_lowercase();
                    if lower == "aurora" || lower == "wallpaper aurora" {
                        let _ = Command::new("koda-wallpaper").arg("aurora").spawn();
                    } else if lower == "obsidian" || lower == "wallpaper obsidian" {
                        let _ = Command::new("koda-wallpaper").arg("obsidian").spawn();
                    } else if lower == "color" || lower == "colorpick" {
                        let _ = Command::new("/usr/local/bin/koda-colorpick").spawn();
                    } else if lower == "lock" {
                        let _ = Command::new("/usr/local/bin/koda-lock").spawn();
                    } else if lower == "snip" {
                        let _ = Command::new("/usr/local/bin/koda-snip").spawn();
                    } else if let Some(p) = lower.strip_prefix("kill ") {
                        if let Ok(port) = p.trim().parse::<u16>() {
                            let _ = kill_port(port);
                        }
                    } else {
                        let _ = Command::new("alacritty")
                            .args([
                                "-e",
                                "bash",
                                "-c",
                                &format!("{}; read -p 'Press Enter...'", cmd.trim()),
                            ])
                            .spawn();
                    }
                    exit_panel(is_osd);
                } else if !raw.is_empty() {
                    // Enter opens the line that is marked
                    let picked = self.picked.min(self.hits().len().saturating_sub(1));
                    let act = match self.hits().into_iter().nth(picked) {
                        Some(Hit::Exe(path)) => {
                            self.exe_path_input = path;
                            Message::LaunchCustomExe
                        }
                        Some(Hit::Window(w)) => Message::WindowCommand(format!("focus:{}", w.id)),
                        Some(Hit::App(a)) => Message::LaunchApp(a.command.clone(), a.args.clone()),
                        Some(Hit::File(p)) => open_file_message(p),
                        None => {
                            self.toast = format!("Nothing found for \"{raw}\".");
                            return Task::none();
                        }
                    };
                    return self.update(act);
                }
            }
            Message::ExePathChanged(p) => self.exe_path_input = p,
            Message::LaunchApp(cmd, args) => match launch(&cmd, &args) {
                Ok(()) => exit_panel(is_osd),
                Err(e) => self.toast = e,
            },
            Message::LaunchCustomExe => {
                let path = self.exe_path_input.trim().to_string();
                if !path.is_empty() {
                    let mut args = Vec::new();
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
                    args.push(path);
                    match launch(bin, &args) {
                        Ok(()) => exit_panel(is_osd),
                        Err(e) => self.toast = e,
                    }
                }
            }
            Message::ToggleExeGpuTurbo => self.exe_gpu_turbo = !self.exe_gpu_turbo,
            Message::ToggleExeIsolated => self.exe_isolated = !self.exe_isolated,
            Message::RunExeRuntimeSetup => {
                let _ = Command::new("alacritty")
                    .args(["-e", "vibe-exe", "runtime-setup"])
                    .spawn();
                exit_panel(is_osd);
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
                match launch("/usr/local/bin/vetra-files-launch", &[&target]) {
                    Ok(()) => exit_panel(is_osd),
                    Err(e) => self.toast = e,
                }
            }
            Message::PinExe(path) => {
                return spawn_bg(move || {
                    Message::Toast(if run_ok("vibe-exe", &["pin", &path]) {
                        "Added to the start menu.".into()
                    } else {
                        "The app could not be pinned.".into()
                    })
                });
            }
            Message::SkillSearchChanged(q) => self.skill_search = q,
            Message::SkillCategorySelected(cat) => self.skill_category = cat,
            Message::ToggleSkill(id) => {
                let mut state = load_state();
                if state.disabled.contains(&id) {
                    state.disabled.retain(|x| x != &id);
                } else {
                    state.disabled.push(id.clone());
                }
                if let Err(e) = save_state(&state) {
                    self.toast = format!("The change could not be saved: {e}");
                    return Task::none();
                }
                for s in &mut self.skills {
                    if s.id == id {
                        s.enabled = !state.disabled.contains(&s.id);
                    }
                }
                return sync_skills();
            }
            Message::SyncSkillsNow => {
                self.toast = "Giving the skills to all helpers...".into();
                return sync_skills();
            }
            Message::PullCuratedSkills => {
                let _ = Command::new("alacritty")
                    .args(["-e", "vibe-skills", "pull-curated"])
                    .spawn();
                exit_panel(is_osd);
            }
            Message::RefreshVault => {
                self.loading = true;
                return spawn_bg(|| Message::LoadedHubData {
                    skills: discover_skills(),
                    curated: load_curated_manifest().repos,
                    exes: load_all_apps(),
                    rewinds: load_rewind_items(),
                    ui_components: load_ui_vault(),
                });
            }
            Message::ProjectNameChanged(name) => self.new_project_name = name,
            Message::CreateBlueprint(bp_id, ide_cmd) => {
                match scaffold_blueprint(&bp_id, &self.new_project_name) {
                    Ok(dir) => match launch(&ide_cmd, &[&dir]) {
                        Ok(()) => exit_panel(is_osd),
                        Err(e) => self.toast = format!("Created {}, but {e}", dir.display()),
                    },
                    Err(e) => self.toast = format!("The project could not be created: {e}"),
                }
            }
            Message::OpenPort(url) => {
                match open_url(&url) {
                    Ok(()) => exit_panel(is_osd),
                    Err(e) => self.toast = e,
                }
            }
            Message::SharePort(port) => {
                match share_port_tunnel(port) {
                    Ok(()) => exit_panel(is_osd),
                    Err(e) => self.toast = e,
                }
            }
            Message::KillPort(port) => {
                self.toast = format!("Ending the server on port {port}...");
                return spawn_bg(move || {
                    let res = kill_port(port);
                    Message::PortKilled(port, res, scan_dev_ports())
                });
            }
            Message::PortKilled(port, res, ports) => {
                self.toast = match res {
                    Ok(()) => format!("The server on port {port} ended."),
                    Err(e) => e,
                };
                self.active_ports = ports;
            }
            Message::ClearClipboard => match clear_clipboard_history() {
                Ok(()) => {
                    self.clipboard_history = load_clipboard_history();
                    self.toast = if self.clipboard_history.is_empty() {
                        "Clipboard history cleared.".into()
                    } else {
                        "Cleared. Pinned entries were kept.".into()
                    };
                }
                Err(e) => self.toast = format!("The history could not be cleared: {e}"),
            },
            Message::PullOllamaModel(model) => {
                let _ = Command::new("alacritty")
                    .args(["-e", "/usr/local/bin/vetra-ollama-chat", "pull", &model])
                    .spawn();
                exit_panel(is_osd);
            }
            Message::RunOllamaModel(model) => {
                let _ = Command::new("alacritty")
                    .args(["-e", "/usr/local/bin/vetra-ollama-chat", "chat", &model])
                    .spawn();
                exit_panel(is_osd);
            }
            Message::AiModelSelect(model) => {
                self.ai_selected_model = Some(model.clone());
                self.toast = format!("{model} answers from now on.");
            }
            Message::AiPromptChanged(txt) => {
                self.ai_chat_input = txt;
            }
            Message::AiPromptSubmit => {
                let prompt = self.ai_chat_input.trim().to_string();
                if !prompt.is_empty() && !self.ai_chat_busy {
                    let target_model = self.ai_selected_model.clone();
                    let label = target_model
                        .clone()
                        .unwrap_or_else(|| "local Ollama".to_string());
                    self.ai_chat_busy = true;
                    self.ai_chat_answer = format!("Thinking with {label}...");
                    self.ai_chat_input.clear();
                    return spawn_bg(move || {
                        let ans = quick_ai_ask_with_model(target_model.as_deref(), &prompt);
                        Message::LoadedAiChat(ans)
                    });
                }
            }
            Message::LoadedAiChat(ans) => {
                self.ai_chat_busy = false;
                self.ai_chat_answer = ans;
            }
            Message::CopyEntry(entry) => match copy_clip(&entry) {
                Ok(()) => exit_panel(is_osd),
                Err(e) => self.toast = format!("Not copied: {e}"),
            },
            Message::PinClip(entry, pinned) => {
                return spawn_bg(move || {
                    let res = pin_clip(&entry, pinned);
                    Message::ClipChanged(res, load_clipboard_history())
                });
            }
            Message::DeleteClip(entry) => {
                return spawn_bg(move || {
                    let res = delete_clip(&entry);
                    Message::ClipChanged(res, load_clipboard_history())
                });
            }
            Message::ClipChanged(res, now) => {
                self.clipboard_history = now;
                self.toast = res.err().unwrap_or_default();
            }
            Message::CopyClip(txt) => {
                if txt.trim().is_empty() {
                    self.toast = "Nothing to copy yet.".into();
                } else {
                    let keep_open = !matches!(self.mode, PanelMode::Clip);
                    let res = copy_to_clipboard(&txt);
                    match res {
                        Ok(_) if keep_open => self.toast = "Copied.".into(),
                        Ok(_) => exit_panel(is_osd),
                        Err(e) => self.toast = format!("Not copied: {e}"),
                    }
                }
            }
            Message::ExplainClip(txt) => {
                let _ = copy_to_clipboard(&txt);
                let _ = Command::new("alacritty").args(["-e", "vibe-explain"]).spawn();
                exit_panel(is_osd);
            }
            Message::RewindSnapNow => {
                self.toast = "Saving the projects...".into();
                return spawn_bg(|| {
                    let projects = dirs::home_dir()
                        .unwrap_or_else(|| PathBuf::from("/home/vibe"))
                        .join("Projects");
                    let _ = fs::create_dir_all(&projects);
                    let ok = Command::new("koda-rewind")
                        .args([
                            "snap",
                            "--dir",
                            &projects.to_string_lossy(),
                            "--note",
                            "manual checkpoint",
                        ])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    let msg = if ok {
                        "Checkpoint saved cleanly!".to_string()
                    } else {
                        "Checkpoint failed (see logs).".to_string()
                    };
                    Message::RewindDone(msg, load_rewind_items())
                });
            }
            Message::RewindRestore(id) => {
                self.toast = format!("Going back...");
                return spawn_bg(move || {
                    let ok = Command::new("koda-rewind")
                        .args(["restore", &id])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    let msg = if ok {
                        format!("Restored {id}")
                    } else {
                        format!("Failed to restore {id}")
                    };
                    Message::RewindDone(msg, load_rewind_items())
                });
            }
            Message::RewindDone(msg, items) => {
                self.rewind_items = items;
                self.toast = msg;
            }
            Message::VolumeSlide(val) => {
                self.sys_controls.volume_percent = val;
                self.sys_controls.muted = val == 0;
                thread::spawn(move || set_volume(val));
            }
            Message::ToggleMute => {
                self.sys_controls.muted = !self.sys_controls.muted;
                thread::spawn(toggle_mute);
            }
            Message::BrightnessSlide(val) => {
                self.sys_controls.brightness_percent = val;
                thread::spawn(move || set_brightness(val));
            }
            Message::SetPowerProfile(p) => {
                self.sys_controls.power_profile = p.clone();
                thread::spawn(move || set_power_profile(&p));
                self.toast = "Power mode changed.".into();
            }
            Message::ToggleNightLight => {
                self.sys_controls.night_light = !self.sys_controls.night_light;
                thread::spawn(toggle_night_light);
            }
            Message::ToggleDnd => {
                self.sys_controls.dnd = !self.sys_controls.dnd;
                thread::spawn(toggle_dnd);
            }
            Message::ToggleFocus => {
                let turning_on = self.sys_controls.focus_remaining.is_none();
                self.sys_controls.focus_remaining = if turning_on {
                    Some("25:00".into())
                } else {
                    None
                };
                self.sys_controls.dnd = turning_on;
                self.sys_controls.night_light = turning_on;
                thread::spawn(toggle_focus_mode);
            }
            Message::LockScreen => {
                let _ = Command::new("/usr/local/bin/koda-lock").spawn();
                exit_panel(is_osd);
            }
            Message::MediaAction(act) => {
                if act == "play-pause" {
                    if let Some(np) = self.sys_controls.now_playing.as_mut() {
                        np.playing = !np.playing;
                    }
                }
                thread::spawn(move || media_action(&act));
            }
            Message::RescanWifi => {
                self.toast = "Scanning for networks...".into();
                return spawn_bg(|| {
                    rescan_wifi();
                    let controls = read_system_controls();
                    let mut tel = TelemetryMonitor::new();
                    Message::LoadedQs(controls, tel.sample())
                });
            }
            Message::SelectWifi(ssid, security) => {
                let is_open = security.trim().is_empty() || security.trim() == "--";
                self.toast = format!("Connecting to {ssid}...");
                let s = ssid.clone();
                if is_open {
                    return spawn_bg(move || {
                        let res = connect_wifi_with_password(&s, None);
                        let controls = read_system_controls();
                        let mut tel = TelemetryMonitor::new();
                        Message::WifiConnectFinished(s, res, controls, tel.sample())
                    });
                }
                return spawn_bg(move || {
                    if has_saved_wifi_profile(&s) {
                        let res = connect_wifi_with_password(&s, None);
                        let controls = read_system_controls();
                        let mut tel = TelemetryMonitor::new();
                        Message::WifiConnectFinished(s, res, controls, tel.sample())
                    } else {
                        let controls = read_system_controls();
                        let mut tel = TelemetryMonitor::new();
                        Message::WifiConnectFinished(
                            s,
                            Err("NEED_PASSWORD".into()),
                            controls,
                            tel.sample(),
                        )
                    }
                });
            }
            Message::WifiPassChanged(p) => self.wifi_password = p,
            Message::CancelWifiPass => {
                self.wifi_prompt_ssid = None;
                self.wifi_password.clear();
            }
            Message::SubmitWifiConnect => {
                if let Some(ssid) = self.wifi_prompt_ssid.take() {
                    let pw = self.wifi_password.clone();
                    self.wifi_password.clear();
                    self.toast = format!("Connecting to {ssid}...");
                    return spawn_bg(move || {
                        let opt = if pw.is_empty() { None } else { Some(pw.as_str()) };
                        let res = connect_wifi_with_password(&ssid, opt);
                        let controls = read_system_controls();
                        let mut tel = TelemetryMonitor::new();
                        Message::WifiConnectFinished(ssid, res, controls, tel.sample())
                    });
                }
            }
            Message::WifiConnectFinished(ssid, res, controls, snap) => {
                self.sys_controls = controls;
                self.snapshot = snap;
                match res {
                    Ok(()) => {
                        self.wifi_prompt_ssid = None;
                        self.toast = format!("Connected to {ssid}.");
                    }
                    Err(e) if e == "NEED_PASSWORD" => {
                        self.wifi_prompt_ssid = Some(ssid.clone());
                        self.wifi_password.clear();
                        self.toast = format!("{ssid} needs its password.");
                    }
                    Err(e) => {
                        // Re-open password prompt so changed/mistyped passwords are always recoverable!
                        self.wifi_prompt_ssid = Some(ssid.clone());
                        self.wifi_password.clear();
                        self.toast = format!("No connection to {ssid}: {e}");
                    }
                }
            }
            Message::SwitchWallpaper(name) => {
                match launch("/usr/local/bin/koda-wallpaper", &[&name]) {
                    Ok(()) => self.active_wallpaper = name,
                    Err(e) => self.toast = e,
                }
            }
            Message::ScreenOff => {
                return spawn_bg(|| match Command::new("/usr/local/bin/vetra-power").arg("screen-off").output() {
                    Ok(o) if o.status.success() => Message::Dismiss,
                    Ok(o) => Message::Toast(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                    Err(e) => Message::Toast(e.to_string()),
                });
            }
            Message::SystemPower(action) => {
                self.toast = "Please wait...".into();
                return spawn_bg(move || {
                    // On success the computer goes down; an answer means that it did not
                    let program = match action.as_str() {
                        // Locks first; `logout` leaves a note for the login shell
                        "suspend" | "logout" => "/usr/local/bin/vetra-power",
                        _ => "systemctl",
                    };
                    let out = Command::new(program).arg(&action).output();
                    match out {
                        Ok(o) if o.status.success() => Message::Dismiss,
                        Ok(o) => Message::Toast(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                        Err(e) => Message::Toast(e.to_string()),
                    }
                });
            }
            Message::WindowCommand(cmd) => {
                match fs::write(runtime_path("koda-win.cmd"), cmd) {
                    Ok(()) => exit_panel(is_osd),
                    Err(e) => self.toast = format!("The dock could not be reached: {e}"),
                }
            }
            Message::SnipAnnotate(img) => {
                let _ = Command::new("swappy").args(["-f", &img]).spawn();
                exit_panel(is_osd);
            }
            Message::SnipCopyImage(img) => {
                if let Ok(file) = fs::File::open(&img) {
                    let _ = Command::new("wl-copy")
                        .args(["--type", "image/png"])
                        .stdin(Stdio::from(file))
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                }
                exit_panel(is_osd);
            }
            Message::SnipAskAi => {
                let txt = if self.snip_ocr_text.is_empty() {
                    "Explain this screenshot".to_string()
                } else {
                    self.snip_ocr_text.clone()
                };
                let _ = copy_to_clipboard(&txt);
                let _ = Command::new("alacritty").args(["-e", "vibe-explain"]).spawn();
                exit_panel(is_osd);
            }
            Message::UiSearchChanged(q) => self.ui_search = q,
            Message::UiCategorySelected(c) => self.ui_category = c,
            Message::UiCopyCode(name, code) => {
                self.toast = match copy_to_clipboard(&code) {
                    Ok(_) => format!("Copied {name}."),
                    Err(e) => format!("Not copied: {e}"),
                };
            }
            Message::UiDropComponent(id) => {
                if let Some(comp) = self.ui_components.iter().find(|c| c.id == id) {
                    match drop_component_to_projects(comp) {
                        Ok(path) => {
                            self.toast = format!("Saved {}", path.display());
                        }
                        Err(e) => self.toast = format!("Not saved: {e}"),
                    }
                }
            }
            Message::DevInputChanged(s) => self.dev_input = s,
            Message::DevRunTool(tool) => {
                self.dev_output = match tool.as_str() {
                    "json_pretty" => format_json(&self.dev_input),
                    "json_min" => minify_json(&self.dev_input),
                    "b64_enc" => base64_encode(&self.dev_input),
                    "b64_dec" => base64_decode(&self.dev_input).unwrap_or_else(|e| format!("Error: {e}")),
                    "jwt" => decode_jwt(&self.dev_input),
                    "uuid" => generate_uuid_v4(),
                    "time" => unix_now_summary(),
                    _ => String::new(),
                };
                if !self.dev_output.is_empty() {
                    self.toast = String::new();
                }
            }
            Message::CheckUpdatesNow => {
                if !self.update_checking && !self.update_progress.running {
                    self.update_checking = true;
                    self.toast = "Looking for updates...".into();
                    return spawn_bg(|| Message::UpdateStatusLoaded(check_for_updates()));
                }
            }
            Message::UpdateStatusLoaded(st) => {
                self.update_checking = false;
                self.toast.clear(); // the card on the page says how it went
                self.update_status = st;
            }
            Message::ApplyUpdatesNow => {
                if !self.update_progress.running {
                    match start_system_update(&self.updater_cfg) {
                        Ok(_) => {
                            self.update_progress = read_update_progress();
                            self.toast = "The update runs in the background. You can go on working.".into();
                        }
                        Err(e) => self.toast = e,
                    }
                }
            }
            Message::UpdatePollTick => {
                if let Some(prog) = vibe_core::updater::read_update_progress_opt() {
                    let just_finished = self.update_progress.running && !prog.running;
                    self.update_progress = prog;
                    if just_finished {
                        if let Some(st) = load_cached_update_status() {
                            self.update_status = st;
                        }
                        self.toast = self.update_progress.label.clone();
                    }
                }
            }
            Message::ToggleUpdaterAutoCheck => {
                self.updater_cfg.auto_check = !self.updater_cfg.auto_check;
                let _ = save_updater_config(&self.updater_cfg);
            }
            Message::ToggleUpdaterSnapshot => {
                self.updater_cfg.btrfs_snapshot = !self.updater_cfg.btrfs_snapshot;
                let _ = save_updater_config(&self.updater_cfg);
            }
            Message::ToggleUpdaterApt => {
                self.updater_cfg.include_apt = !self.updater_cfg.include_apt;
                let _ = save_updater_config(&self.updater_cfg);
            }
            Message::ToggleUpdaterChannel => {
                let edge = self.updater_cfg.channel == "edge";
                self.updater_cfg.channel = if edge { "stable" } else { "edge" }.into();
                self.toast = match save_updater_config(&self.updater_cfg) {
                    Ok(()) => "Saved. Press Check now to look for updates there.".into(),
                    Err(e) => e,
                };
            }
            Message::ToggleUpdaterFlatpak => {
                self.updater_cfg.include_flatpak = !self.updater_cfg.include_flatpak;
                let _ = save_updater_config(&self.updater_cfg);
            }
            Message::ToggleTelemetryAutoSend => {
                self.telemetry_cfg.auto_send = !self.telemetry_cfg.auto_send;
                let _ = save_telemetry_config(&self.telemetry_cfg);
                self.toast = if self.telemetry_cfg.auto_send {
                    "VetraOS prepares reports and tells you. You read each one before it is sent.".into()
                } else {
                    "No reports are prepared.".into()
                };
            }
            Message::PreviewReport => {
                if !self.telemetry_sending {
                    self.telemetry_sending = true;
                    return spawn_bg(|| Message::ReportReady(preview_diagnostics_report()));
                }
            }
            Message::ReportReady(res) => {
                self.telemetry_sending = false;
                match res {
                    // Without errors there is no report, only a sentence
                    Ok(t) if !t.starts_with("Goes to:") => self.toast = t,
                    Ok(t) => self.report = Some(t),
                    Err(e) => self.toast = format!("No report: {e}"),
                }
            }
            Message::CloseReport => self.report = None,
            Message::SendDiagnosticsNow => {
                if !self.telemetry_sending {
                    self.telemetry_sending = true;
                    self.toast = "Sending the report...".into();
                    return spawn_bg(|| Message::DiagnosticsSent(send_diagnostics_report()));
                }
            }
            Message::DiagnosticsSent(res) => {
                self.telemetry_sending = false;
                self.report = None;
                self.recent_errors = read_recent_errors(8);
                self.toast = match res {
                    Ok(msg) => msg,
                    Err(e) => format!("Not sent: {e}"),
                };
            }
            Message::ClearDiagnosticsLog => {
                clear_error_log();
                self.recent_errors.clear();
                self.toast = "The errors were cleared.".into();
            }
            _ => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        if let PanelMode::Osd { kind, value } = &self.mode {
            return self.view_osd(kind, *value);
        }

        let inner = match &self.mode {
            PanelMode::Start => self.view_start(),
            PanelMode::WinX => self.view_winx(),
            PanelMode::AppContext {
                app_id,
                win_id,
                title,
            } => self.view_app_context(app_id, *win_id, title),
            PanelMode::Snip { img_path } => self.view_snip(img_path),
            PanelMode::Settings => self.view_settings(),
            PanelMode::Hub => self.view_hub(),
            PanelMode::Ports => self.view_ports(),
            PanelMode::Ai => self.view_ai(),
            PanelMode::Clip => self.view_clip(),
            PanelMode::QuickSettings => self.view_quick_settings(),
            PanelMode::Notices => self.view_notices(),
            PanelMode::Osd { .. } => unreachable!(),
        };

        let padding = if matches!(self.mode, PanelMode::WinX | PanelMode::AppContext { .. }) {
            Padding::new(6.0)
        } else {
            // On the right the scrollbars have their own strip: see ui::gutter
            Padding { right: 16.0 - ui::GUTTER, ..Padding::new(16.0) }
        };
        container(inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(padding)
            .style(panel_style)
            .into()
    }
}

fn sync_skills() -> Task<Message> {
    spawn_bg(|| {
        Message::Toast(if run_ok("vibe-skills", &["sync"]) {
            "All AI helpers have the skills now.".into()
        } else {
            "The skills could not be synced. Run `vibe-skills sync` to see why.".into()
        })
    })
}

fn open_file_message(p: &std::path::Path) -> Message {
    let cmd = if p.is_dir() { "/usr/local/bin/vetra-files-launch" } else { "xdg-open" };
    Message::LaunchApp(cmd.into(), vec![p.to_string_lossy().to_string()])
}

impl KodaPanel {
    fn matching_windows(&self, q: &str) -> Vec<&OpenWinEntry> {
        self.open_windows
            .iter()
            .filter(|w| w.title.to_lowercase().contains(q) || w.app_id.to_lowercase().contains(q))
            .collect()
    }

    /// Names that start with the text come first, then names that contain it, then descriptions.
    fn matching_apps(&self, q: &str) -> Vec<&AppEntry> {
        let rank = |a: &AppEntry| {
            let name = a.name.to_lowercase();
            if name.starts_with(q) {
                Some(0)
            } else if name.contains(q) {
                Some(1)
            } else if a.subtitle.to_lowercase().contains(q) {
                Some(2)
            } else {
                None
            }
        };
        let mut found: Vec<(u8, &AppEntry)> =
            self.apps.iter().filter_map(|a| rank(a).map(|r| (r, a))).collect();
        found.sort_by_key(|(r, _)| *r);
        found.into_iter().map(|(_, a)| a).collect()
    }

    /// For buttons that cannot be undone: the first press asks, the second one acts.
    fn guarded(&self, what: &str, label: &'static str, note: &str, act: Message) -> (&'static str, Message) {
        if self.armed.as_deref() == Some(what) {
            ("Press again", act)
        } else {
            (label, Message::Arm(what.into(), note.into()))
        }
    }

    fn app_icon<'a>(&self, app: &'a AppEntry, px: f32) -> Element<'a, Message> {
        if let Some(handle) = self.icons.for_app(app) {
            image(handle)
                .width(Length::Fixed(px))
                .height(Length::Fixed(px))
                .into()
        } else {
            let glyph = match app.kind {
                AppKind::Browser => ui::glyphs::GLOBE,
                AppKind::Ide => ui::glyphs::CODE,
                AppKind::AiAgent => ui::glyphs::SPARKLES,
                AppKind::System => ui::glyphs::PACKAGE,
                AppKind::WindowsExe => ui::glyphs::WINDOWS,
            };
            container(ui::icon(glyph, px * 0.55).color(TEXT_SECONDARY)).center(px).style(badge_chip_style).into()
        }
    }

    /// What to say under the name of a panel: the latest message, else the usual words.
    fn state(&self, usual: String) -> String {
        if self.toast.is_empty() { usual } else { self.toast.clone() }
    }
}

/// "1920x1080@144.003006" as people say it: "1920x1080 · 144 Hz".
fn short_mode(mode: &str) -> String {
    match mode.split_once('@').and_then(|(size, hz)| Some((size, hz.parse::<f32>().ok()?))) {
        Some((size, hz)) => format!("{size} · {hz:.0} Hz"),
        None => mode.to_string(),
    }
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
