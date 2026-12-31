#[path = "panel_desktop.rs"]
mod desktop;
mod icons;
mod theme;

use iced::keyboard::{self, key::Named, Key};
use iced::widget::{
    button, column, container, horizontal_space, image, progress_bar, row, scrollable, slider,
    text, text_input, Space,
};
use iced::{Alignment, Color, Element, Length, Subscription, Task, Theme};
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
use theme::{
    app_tile_style, badge_chip_style, bento_card_style, danger_close_style, glass_input_style,
    glass_island_style, glass_panel_inner_style, glass_panel_outer_style, glass_slider_style,
    pill_button_style, segmented_item_style, segmented_tray_style, sidebar_row_style,
    slim_scroll_style, transparent_app_style, ACCENT_AMBER, ACCENT_EMERALD, ACCENT_SKY,
    ACCENT_VIOLET, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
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
        "zRAM off".into()
    } else {
        format!("{:.1} GB zRAM", kb as f64 / 1_048_576.0)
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

    let anchor_x: Option<i32> = std::env::var("KODA_ANCHOR_X")
        .ok()
        .and_then(|s| s.parse::<i32>().ok());

    let (anchor, size, margin, kb) = if is_osd {
        (
            Anchor::Bottom,
            (260, 56),
            (0, 0, 18, 0),
            KeyboardInteractivity::None,
        )
    } else if mode_arg.starts_with("snip:") {
        (
            Anchor::Bottom,
            (430, 260),
            (0, 0, 8, 0),
            KeyboardInteractivity::OnDemand,
        )
    } else if mode_arg.starts_with("ctx:") {
        let w = 240u32;
        let h = 240u32;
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
                (520, 505),
                (0, 0, 8, 14),
                // Typing must work at once, without a click into the search field first
                KeyboardInteractivity::Exclusive,
            ),
            "winx" => {
                if anchor_x.map(|cx| cx > 600).unwrap_or(false) {
                    (
                        Anchor::Bottom | Anchor::Right,
                        (250, 352),
                        (0, 14, 8, 0),
                        KeyboardInteractivity::OnDemand,
                    )
                } else {
                    (
                        Anchor::Bottom | Anchor::Left,
                        (250, 352),
                        (0, 0, 8, 14),
                        KeyboardInteractivity::OnDemand,
                    )
                }
            }
            m if m == "update" || m.starts_with("settings") => (
                Anchor::Bottom,
                (860, 520),
                (0, 0, 24, 0),
                KeyboardInteractivity::OnDemand,
            ),
            "hub" => (
                Anchor::Bottom,
                (950, 520),
                (0, 0, 8, 0),
                KeyboardInteractivity::OnDemand,
            ),
            "ports" => {
                let w = 420u32;
                if let Some(cx) = anchor_x {
                    let left = (cx - (w as i32 / 2)).max(14);
                    (
                        Anchor::Bottom | Anchor::Left,
                        (w, 300),
                        (0, 0, 8, left),
                        KeyboardInteractivity::OnDemand,
                    )
                } else {
                    (
                        Anchor::Bottom,
                        (w, 300),
                        (0, 0, 8, 0),
                        KeyboardInteractivity::OnDemand,
                    )
                }
            }
            "ai" => {
                let w = 450u32;
                if let Some(cx) = anchor_x {
                    let left = (cx - (w as i32 / 2)).max(14);
                    (
                        Anchor::Bottom | Anchor::Left,
                        (w, 450),
                        (0, 0, 8, left),
                        KeyboardInteractivity::OnDemand,
                    )
                } else {
                    (
                        Anchor::Bottom,
                        (w, 450),
                        (0, 0, 8, 0),
                        KeyboardInteractivity::OnDemand,
                    )
                }
            }
            "clip" => {
                let w = 460u32;
                if let Some(cx) = anchor_x {
                    let left = (cx - (w as i32 / 2)).max(14);
                    (
                        Anchor::Bottom | Anchor::Left,
                        (w, 380),
                        (0, 0, 8, left),
                        KeyboardInteractivity::OnDemand,
                    )
                } else {
                    (
                        Anchor::Bottom,
                        (w, 380),
                        (0, 0, 8, 0),
                        KeyboardInteractivity::OnDemand,
                    )
                }
            }
            "notices" => (
                Anchor::Bottom | Anchor::Right,
                (372, 600),
                (0, 14, 8, 0),
                KeyboardInteractivity::OnDemand,
            ),
            "qs" => (
                Anchor::Bottom | Anchor::Right,
                (372, 495),
                (0, 14, 8, 0),
                KeyboardInteractivity::OnDemand,
            ),
            _ => (
                Anchor::Bottom | Anchor::Left,
                (520, 505),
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

fn slim_scrollable<'a>(
    content: impl Into<Element<'a, Message>>,
) -> scrollable::Scrollable<'a, Message> {
    scrollable(content)
        .style(slim_scroll_style)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4)
                .margin(2),
        ))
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
                "hub" => PanelMode::Hub,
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
            _ => SettingsTab::Display,
        };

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
                hub_tab: HubTab::Skills,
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
            Message::RunSpotlightSubmit => {
                let raw = self.search_query.trim().to_string();
                if let Some(expr) = raw.strip_prefix('=') {
                    self.toast = match eval_math(expr) {
                        Some(val) => match copy_to_clipboard(&val) {
                            Ok(_) => format!("Copied result: {val}"),
                            Err(e) => format!("{val} (not copied: {e})"),
                        },
                        None => "That is not a calculation.".into(),
                    };
                } else if let Some(question) = raw.strip_prefix('?') {
                    let q = question.trim().to_string();
                    if !q.is_empty() {
                        self.quick_ai_answer = "Asking local Ollama...".into();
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
                } else if raw.starts_with('/') {
                    if let Some(first) = self.file_results.first() {
                        return self.update(open_file_message(first));
                    }
                } else if !raw.is_empty() {
                    // Enter opens the first line of the list
                    let q = raw.to_lowercase();
                    let window = self.matching_windows(&q).first().map(|w| w.id);
                    if let Some(id) = window {
                        return self.update(Message::WindowCommand(format!("focus:{id}")));
                    }
                    let first = self.matching_apps(&q).first().map(|a| (a.command.clone(), a.args.clone()));
                    match first {
                        Some((cmd, args)) => return self.update(Message::LaunchApp(cmd, args)),
                        None => self.toast = format!("Nothing found for \"{raw}\"."),
                    }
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
                        "Pinned Windows app to Start".into()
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
                self.toast = "Syncing skills...".into();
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
                self.toast = format!("Stopping the server on :{port}...");
                return spawn_bg(move || {
                    let res = kill_port(port);
                    Message::PortKilled(port, res, scan_dev_ports())
                });
            }
            Message::PortKilled(port, res, ports) => {
                self.toast = match res {
                    Ok(()) => format!("Stopped the server on :{port}"),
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
                self.toast = format!("Selected {model}");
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
                Err(e) => self.toast = format!("Clipboard error: {e}"),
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
                        Ok(_) if keep_open => self.toast = "Copied to clipboard!".into(),
                        Ok(_) => exit_panel(is_osd),
                        Err(e) => self.toast = format!("Clipboard error: {e}"),
                    }
                }
            }
            Message::ExplainClip(txt) => {
                let _ = copy_to_clipboard(&txt);
                let _ = Command::new("alacritty").args(["-e", "vibe-explain"]).spawn();
                exit_panel(is_osd);
            }
            Message::RewindSnapNow => {
                self.toast = "Creating workspace checkpoint...".into();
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
                self.toast = format!("Restoring checkpoint {id}...");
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
                self.toast = format!("Power: {}", self.sys_controls.power_profile);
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
                self.toast = "Scanning Wi-Fi...".into();
                return spawn_bg(|| {
                    rescan_wifi();
                    let controls = read_system_controls();
                    let mut tel = TelemetryMonitor::new();
                    Message::LoadedQs(controls, tel.sample())
                });
            }
            Message::SelectWifi(ssid, security) => {
                let is_open = security.trim().is_empty() || security.trim() == "--";
                self.toast = format!("Checking saved Wi-Fi profile for {ssid}...");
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
                        self.toast = format!("Connected & saved Wi-Fi: {ssid}");
                    }
                    Err(e) if e == "NEED_PASSWORD" => {
                        self.wifi_prompt_ssid = Some(ssid.clone());
                        self.wifi_password.clear();
                        self.toast = format!("Enter Wi-Fi password for {ssid}");
                    }
                    Err(e) => {
                        // Re-open password prompt so changed/mistyped passwords are always recoverable!
                        self.wifi_prompt_ssid = Some(ssid.clone());
                        self.wifi_password.clear();
                        self.toast = format!("Wi-Fi error ({ssid}): {e}");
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
                    Ok(_) => format!("Copied {name} TSX to clipboard!"),
                    Err(e) => format!("Clipboard error: {e}"),
                };
            }
            Message::UiDropComponent(id) => {
                if let Some(comp) = self.ui_components.iter().find(|c| c.id == id) {
                    match drop_component_to_projects(comp) {
                        Ok(path) => {
                            self.toast = format!("Saved {}", path.display());
                        }
                        Err(e) => self.toast = format!("Save error: {e}"),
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
                    self.toast = format!("Ran {tool}");
                }
            }
            Message::CheckUpdatesNow => {
                if !self.update_checking && !self.update_progress.running {
                    self.update_checking = true;
                    self.toast = "Checking GitHub, APT & Flatpak for VetraOS updates...".into();
                    return spawn_bg(|| Message::UpdateStatusLoaded(check_for_updates()));
                }
            }
            Message::UpdateStatusLoaded(st) => {
                self.update_checking = false;
                self.toast = if let Some(err) = &st.error {
                    format!("Update check: {err}")
                } else if st.has_any_update() {
                    format!(
                        "Update available! {} OS commit(s), {} APT, {} Flatpak",
                        st.commits_behind, st.apt_updates, st.flatpak_updates
                    )
                } else {
                    format!("VetraOS {} is up to date.", st.current_version)
                };
                self.update_status = st;
            }
            Message::ApplyUpdatesNow => {
                if !self.update_progress.running {
                    match start_system_update(&self.updater_cfg) {
                        Ok(_) => {
                            self.update_progress = read_update_progress();
                            self.toast = "Installing VetraOS updates in the background...".into();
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
                    Ok(()) => "Saved. Press Check Now to look for updates there.".into(),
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
                self.toast = "Cleared local error log.".into();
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

        container(
            container(inner)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(14)
                .style(glass_panel_inner_style),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(5)
        .style(glass_panel_outer_style)
        .into()
    }
}

fn sync_skills() -> Task<Message> {
    spawn_bg(|| {
        Message::Toast(if run_ok("vibe-skills", &["sync"]) {
            "Skills are synced for all agents".into()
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
            ("Sure?", act)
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
            container(text(&app.icon_badge).size(10).color(ACCENT_SKY))
                .width(Length::Fixed(px))
                .height(Length::Fixed(px))
                .center_x(Length::Fixed(px))
                .center_y(Length::Fixed(px))
                .style(badge_chip_style)
                .into()
        }
    }

    fn header_bar<'a>(&'a self, title: &'a str, subtitle: String) -> Element<'a, Message> {
        row![
            column![
                text(title).size(15),
                text(if self.toast.is_empty() {
                    subtitle
                } else {
                    self.toast.clone()
                })
                .size(11)
                .color(Color::from_rgba(0.58, 0.84, 1.0, 0.72)),
            ]
            .spacing(1),
            horizontal_space(),
            button(text("×").size(13))
                .padding([3, 9])
                .style(danger_close_style)
                .on_press(Message::Dismiss),
        ]
        .align_y(Alignment::Center)
        .into()
    }

    fn view_osd<'a>(&'a self, kind: &'a str, value: u8) -> Element<'a, Message> {
        let accent = match kind {
            "Brightness" => ACCENT_AMBER,
            "Muted" => Color::from_rgb(0.96, 0.36, 0.38),
            _ => ACCENT_SKY,
        };
        let pct_label = if kind == "Muted" {
            "Muted".into()
        } else {
            format!("{value}%")
        };
        let clamped = (value as f32).clamp(0.0, 100.0);

        container(
            row![
                container(Space::with_width(8))
                    .width(Length::Fixed(8.0))
                    .height(Length::Fixed(8.0))
                    .style(move |_| container::Style {
                        background: Some(iced::Background::Color(accent)),
                        border: iced::Border {
                            radius: 999.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                text(kind).size(12).color(TEXT_PRIMARY),
                progress_bar(0.0..=100.0, clamped).height(Length::Fixed(6.0)),
                text(pct_label).size(11).color(accent),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([10, 16])
        .center_y(Length::Fill)
        .style(glass_island_style)
        .into()
    }

    fn view_snip<'a>(&'a self, img_path: &'a str) -> Element<'a, Message> {
        let ocr_preview = if self.snip_ocr_text.is_empty() {
            "No text detected in selection (image already copied to clipboard).".to_string()
        } else {
            shorten(&self.snip_ocr_text.replace('\n', " "), 180)
        };

        column![
            self.header_bar("Vetra Snip & Vision OCR", "Screenshot copied to clipboard".into()),
            container(
                column![
                    text("Extracted Text (OCR)").size(10).color(ACCENT_SKY),
                    text(ocr_preview).size(11).color(TEXT_SECONDARY),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(10)
            .style(bento_card_style),
            row![
                button(container(text("Copy Image").size(11)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([7, 8])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::SnipCopyImage(img_path.to_string())),
                button(container(text("Copy OCR").size(11)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([7, 8])
                    .style(|t, s| pill_button_style(t, s, !self.snip_ocr_text.is_empty()))
                    .on_press(Message::CopyClip(self.snip_ocr_text.clone())),
                button(container(text("Annotate").size(11)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([7, 8])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::SnipAnnotate(img_path.to_string())),
                button(container(text("Ask AI").size(11)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([7, 8])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::SnipAskAi),
            ]
            .spacing(6),
        ]
        .spacing(10)
        .into()
    }

    fn view_start(&self) -> Element<'_, Message> {
        let q = self.search_query.trim().to_lowercase();

        let search = text_input(
            "Apps, windows, /files, =math, ?ai, >cmd...",
            &self.search_query,
        )
        .id(iced::widget::text_input::Id::new(SEARCH_ID))
        .on_input(Message::SearchChanged)
        .on_submit(Message::RunSpotlightSubmit)
        .style(glass_input_style)
        .padding([9, 12])
        .size(12);

        let quick_tools = row![
            button(text("Jarvis HUD").size(10))
                .padding([5, 10])
                .style(|t, s| pill_button_style(t, s, true))
                .on_press(Message::LaunchApp(
                    "/usr/local/bin/vetra-jarvis-hud".into(),
                    vec![],
                )),
            button(text("Snip + OCR").size(10))
                .padding([5, 9])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::LaunchApp("/usr/local/bin/koda-snip".into(), vec![])),
            button(text("Updates").size(10))
                .padding([5, 9])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::SwitchPanelMode("update".into())),
            button(text("Settings").size(10))
                .padding([5, 9])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::SwitchPanelMode("settings".into())),
            button(text("Win C:").size(10))
                .padding([5, 9])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::LaunchApp(
                    "/usr/local/bin/koda-winbridge".into(),
                    vec!["open".into()],
                )),
            horizontal_space(),
            button(text("Lock").size(10))
                .padding([4, 9])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::LockScreen),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = if q.is_empty() {
            let mut grid = column![].spacing(8);
            for chunk in self.apps.chunks(4) {
                let mut r = row![].spacing(8);
                for app in chunk {
                    r = r.push(
                        button(
                            column![
                                self.app_icon(app, 32.0),
                                text(shorten(&app.name, 13))
                                    .size(11)
                                    .color(TEXT_SECONDARY),
                            ]
                            .spacing(6)
                            .align_x(Alignment::Center)
                            .width(Length::Fill),
                        )
                        .width(Length::FillPortion(1))
                        .padding([9, 6])
                        .style(app_tile_style)
                        .on_press(Message::LaunchApp(app.command.clone(), app.args.clone())),
                    );
                }
                for _ in chunk.len()..4 {
                    r = r.push(Space::with_width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
            slim_scrollable(grid).height(Length::Fill).into()
        } else {
            let mut list = column![].spacing(6);

            // 1. Inline Math
            if let Some(expr) = q.strip_prefix('=') {
                if let Some(ans) = eval_math(expr) {
                    list = list.push(
                        button(text(format!("= {ans}   (Enter to Copy)")).size(13))
                            .width(Length::Fill)
                            .padding([9, 12])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::CopyClip(ans)),
                    );
                }
            }
            // 2. Inline Local AI Ask (`? <question>`)
            else if let Some(question) = q.strip_prefix('?') {
                list = list.push(
                    button(text(format!("Ask Local Ollama: {question}  (Press Enter)")).size(12))
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::RunSpotlightSubmit),
                );
                if !self.quick_ai_answer.is_empty() {
                    list = list.push(
                        container(
                            column![
                                text(&self.quick_ai_answer).size(12).color(TEXT_PRIMARY),
                                button(text("Copy Answer").size(10))
                                    .padding([4, 9])
                                    .style(|t, s| pill_button_style(t, s, false))
                                    .on_press(Message::CopyClip(self.quick_ai_answer.clone())),
                            ]
                            .spacing(6),
                        )
                        .width(Length::Fill)
                        .padding(10)
                        .style(bento_card_style),
                    );
                }
            }
            // 3. Instant File Search (`/ <query>`)
            else if q.starts_with('/') {
                if self.file_results.is_empty() {
                    list = list.push(
                        text("Type 2+ chars after / to search ~/Projects, ~/Documents, ~/Downloads...")
                            .size(11)
                            .color(TEXT_MUTED),
                    );
                } else {
                    for p in &self.file_results {
                        let name = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file")
                            .to_string();
                        let full = p.to_string_lossy().to_string();
                        list = list.push(
                            button(
                                row![
                                    column![
                                        text(name).size(12),
                                        text(shorten(&full, 55)).size(10).color(TEXT_MUTED),
                                    ]
                                    .width(Length::Fill),
                                    container(text("FILE").size(9).color(ACCENT_EMERALD))
                                        .padding([2, 7])
                                        .style(badge_chip_style),
                                ]
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([7, 10])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(open_file_message(p)),
                        );
                    }
                }
            }
            // 4. Direct Command (`> <cmd>`)
            else if let Some(cmd) = q.strip_prefix('>') {
                list = list.push(
                    button(text(format!("Run: {cmd}")).size(13))
                        .width(Length::Fill)
                        .padding([9, 12])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::RunSpotlightSubmit),
                );
            }
            // 5. Open Window Jump + App Search
            else {
                for w in self.matching_windows(&q) {
                    list = list.push(
                        button(
                            row![
                                column![
                                    text(shorten(&w.title, 44)).size(12),
                                    text(&w.app_id).size(10).color(ACCENT_AMBER),
                                ]
                                .width(Length::Fill),
                                container(text("SWITCH").size(9).color(ACCENT_AMBER))
                                    .padding([2, 7])
                                    .style(badge_chip_style),
                            ]
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::WindowCommand(format!("focus:{}", w.id))),
                    );
                }

                for app in self.matching_apps(&q) {
                    let tag = match app.kind {
                        AppKind::Browser => "WEB",
                        AppKind::Ide => "IDE",
                        AppKind::AiAgent => "AI",
                        AppKind::System => "CORE",
                        AppKind::WindowsExe => ".EXE",
                    };
                    list = list.push(
                        button(
                            row![
                                self.app_icon(app, 26.0),
                                column![
                                    text(&app.name).size(13),
                                    text(&app.subtitle).size(10).color(TEXT_MUTED),
                                ]
                                .spacing(1),
                                horizontal_space(),
                                container(text(tag).size(9).color(ACCENT_SKY))
                                    .padding([2, 7])
                                    .style(badge_chip_style),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp(app.command.clone(), app.args.clone())),
                    );
                }
            }
            slim_scrollable(list).height(Length::Fill).into()
        };

        let exe_bar = row![
            text_input("Launch Windows .exe / .msi path...", &self.exe_path_input)
                .on_input(Message::ExePathChanged)
                .on_submit(Message::LaunchCustomExe)
                .style(glass_input_style)
                .padding([7, 10])
                .size(11),
            button(text("Run .exe").size(11))
                .padding([7, 12])
                .style(|t, s| pill_button_style(t, s, true))
                .on_press(Message::LaunchCustomExe),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        column![
            self.header_bar("Spotlight", "Win+Space · /files · ?ai · =math".into()),
            search,
            quick_tools,
            body,
            exe_bar,
        ]
        .spacing(9)
        .into()
    }

    fn view_winx(&self) -> Element<'_, Message> {
        let (reboot_label, reboot_msg) = self.guarded(
            "reboot",
            "Reboot",
            "Unsaved work will be lost. Press again to reboot.",
            Message::SystemPower("reboot".into()),
        );
        let (off_label, off_msg) = self.guarded(
            "poweroff",
            "Power",
            "Unsaved work will be lost. Press again to power off.",
            Message::SystemPower("poweroff".into()),
        );
        let (out_label, out_msg) = self.guarded(
            "logout",
            "Log out",
            if vibe_core::prefs::signs_in_automatically() {
                "All programs close and the desktop starts again. Press again."
            } else {
                "All programs close. Press again to log out."
            },
            Message::SystemPower("logout".into()),
        );
        let small = |label: &'static str, act: Message| {
            button(container(text(label).size(10)).center_x(Length::Fill))
                .width(Length::FillPortion(1))
                .padding([6, 6])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(act)
        };
        let item = |label: &'static str, cmd: &'static str, args: Vec<String>| {
            button(text(label).size(12))
                .width(Length::Fill)
                .padding([6, 11])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::LaunchApp(cmd.into(), args))
        };

        column![
            self.header_bar("Quick Menu", vibe_core::os_label()),
            button(text("VetraOS Settings (Win+I)").size(12))
                .width(Length::Fill)
                .padding([6, 11])
                .style(|t, s| pill_button_style(t, s, true))
                .on_press(Message::SwitchPanelMode("settings".into())),
            item("Terminal", "alacritty", vec![]),
            item("Files", "/usr/local/bin/vetra-files-launch", vec![]),
            item("Task Manager", "alacritty", vec!["-e".into(), "btm".into()]),
            item(
                "Windows C:\\ Bridge",
                "/usr/local/bin/koda-winbridge",
                vec!["open".into()],
            ),
                item(
                    "Vetra Doctor",
                "alacritty",
                vec![
                    "-e".into(),
                    "bash".into(),
                    "-c".into(),
                    "vibe-doctor; read -p 'Press Enter...'".into(),
                ],
            ),
            row![
                small("Lock", Message::LockScreen),
                small("Sleep", Message::SystemPower("suspend".into())),
                small(out_label, out_msg),
            ]
            .spacing(5),
            row![
                button(container(text(reboot_label).size(10)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([6, 6])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(reboot_msg),
                button(container(text(off_label).size(10)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([6, 6])
                    .style(danger_close_style)
                    .on_press(off_msg),
            ]
            .spacing(5),
        ]
        .spacing(6)
        .into()
    }

    fn view_app_context<'a>(
        &'a self,
        app_id: &'a str,
        win_id: u64,
        title: &'a str,
    ) -> Element<'a, Message> {
        let app_entry = self.apps.iter().find(|a| a.id == app_id);
        let heading = if let Some(a) = app_entry {
            a.name.as_str()
        } else if !title.is_empty() {
            title
        } else {
            "Window"
        };

        let mut actions = column![].spacing(6);
        if let Some(app) = app_entry {
            actions = actions.push(
                button(text("Open New Window").size(12))
                    .width(Length::Fill)
                    .padding([7, 11])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::LaunchApp(app.command.clone(), app.args.clone())),
            );
        }
        if win_id > 0 {
            actions = actions.push(
                button(text("Focus / Restore").size(12))
                    .width(Length::Fill)
                    .padding([7, 11])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::WindowCommand(format!("focus:{win_id}"))),
            );
            actions = actions.push(
                button(text("Minimize / Toggle").size(12))
                    .width(Length::Fill)
                    .padding([7, 11])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::WindowCommand(format!("toggle:{win_id}"))),
            );
            actions = actions.push(
                button(text("Close Window").size(12))
                    .width(Length::Fill)
                    .padding([7, 11])
                    .style(danger_close_style)
                    .on_press(Message::WindowCommand(format!("close:{win_id}"))),
            );
        }

        column![
            self.header_bar(heading, "Right-click actions".into()),
            actions,
        ]
        .spacing(10)
        .into()
    }

    fn view_settings(&self) -> Element<'_, Message> {
        let nav_btn = |label: &'static str, tab: SettingsTab| {
            let active = self.settings_tab == tab;
            button(text(label).size(12))
                .width(Length::Fill)
                .padding([7, 12])
                .style(move |t, s| sidebar_row_style(t, s, active))
                .on_press(Message::SwitchSettingsTab(tab))
        };

        let upd_label = if self.update_status.has_any_update() {
            "Software Update  ●"
        } else {
            "Software Update"
        };

        let sidebar = container(
            column![
                nav_btn("Display & Theme", SettingsTab::Display),
                nav_btn("Sound", SettingsTab::Sound),
                nav_btn("Keyboard & Mouse", SettingsTab::Input),
                nav_btn("Time & Programs", SettingsTab::Region),
                nav_btn("Network & Security", SettingsTab::Network),
                nav_btn("Power & Battery", SettingsTab::Power),
                nav_btn("Shortcuts", SettingsTab::Shortcuts),
                nav_btn("WinBox & Windows C:", SettingsTab::WinBox),
                nav_btn("System & Install", SettingsTab::System),
                nav_btn(upd_label, SettingsTab::Update),
                Space::with_height(Length::Fill),
                container(
                    column![
                        text(format!("VetraOS {}", vibe_core::OS_VERSION)).size(11).color(ACCENT_SKY),
                        text("Obsidian · Rust + Wine")
                            .size(9)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2),
                )
                .padding([8, 10])
                .width(Length::Fill)
                .style(bento_card_style),
            ]
            .spacing(5),
        )
        .width(Length::Fixed(185.0))
        .height(Length::Fill)
        .padding(8)
        .style(segmented_tray_style);

        let content: Element<'_, Message> = match self.settings_tab {
            SettingsTab::Display => self.view_settings_display(),
            SettingsTab::Sound => self.view_settings_sound(),
            SettingsTab::Input => self.view_settings_input(),
            SettingsTab::Region => self.view_settings_region(),
            SettingsTab::Network => self.view_settings_network(),
            SettingsTab::Power => self.view_settings_power(),
            SettingsTab::Shortcuts => self.view_settings_shortcuts(),
            SettingsTab::WinBox => self.view_settings_winbox(),
            SettingsTab::System => self.view_settings_system(),
            SettingsTab::Update => self.view_settings_update(),
        };

        column![
            self.header_bar("VetraOS Settings", "Win+I · Esc to close".into()),
            row![sidebar, slim_scrollable(content).width(Length::Fill).height(Length::Fill)]
                .spacing(14)
                .height(Length::Fill),
        ]
        .spacing(12)
        .into()
    }

    fn view_settings_display(&self) -> Element<'_, Message> {
        let mut col = column![].spacing(10).push_maybe(self.view_display_question());

        if self.displays.is_empty() {
            col = col.push(
                container(
                    text("No display information is available.")
                        .size(11)
                        .color(TEXT_MUTED),
                )
                .width(Length::Fill)
                .padding(12)
                .style(bento_card_style),
            );
        } else {
            for d in &self.displays {
                let mut mode_row = row![].spacing(6);
                for m in &d.modes {
                    let active = m == &d.current_mode;
                    mode_row = mode_row.push(
                        button(text(short_mode(m)).size(10))
                            .padding([4, 8])
                            .style(move |t, s| pill_button_style(t, s, active))
                            .on_press(Message::Desk(DeskMsg::TryDisplay {
                                output: d.name.clone(),
                                what: "mode",
                                new: m.clone(),
                                old: d.current_mode.clone(),
                            })),
                    );
                }
                let mut scale_row = row![text("Scale:").size(11).color(TEXT_SECONDARY)]
                    .spacing(6)
                    .align_y(Alignment::Center);
                for sc in ["1.0", "1.25", "1.5", "2.0"] {
                    let active = d.scale.parse::<f32>().ok() == sc.parse::<f32>().ok();
                    scale_row = scale_row.push(
                        button(text(format!("{sc}x")).size(10))
                            .padding([4, 9])
                            .style(move |t, s| pill_button_style(t, s, active))
                            .on_press(Message::Desk(DeskMsg::TryDisplay {
                                output: d.name.clone(),
                                what: "scale",
                                new: sc.into(),
                                old: d.scale.clone(),
                            })),
                    );
                }
                col = col.push(
                    container(
                        column![
                            row![
                                text(format!("Display · {}", d.name)).size(13),
                                horizontal_space(),
                                text(short_mode(&d.current_mode)).size(11).color(ACCENT_SKY),
                            ],
                            mode_row.wrap(),
                            scale_row,
                        ]
                        .spacing(8),
                    )
                    .width(Length::Fill)
                    .padding(12)
                    .style(bento_card_style),
                );
            }
        }

        let is_obs = self.active_wallpaper == "obsidian";
        let is_aur = self.active_wallpaper == "aurora";
        let nl = self.sys_controls.night_light;

        col = col.push(
            container(
                column![
                    row![
                        text("Wallpaper & Night Light").size(13),
                        horizontal_space(),
                        button(text(if nl { "Night Light: ON" } else { "Night Light: OFF" }).size(11))
                            .padding([5, 10])
                            .style(move |t, s| pill_button_style(t, s, nl))
                            .on_press(Message::ToggleNightLight),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        button(container(text("Obsidian Flow").size(11)).center_x(Length::Fill))
                            .width(Length::FillPortion(1))
                            .padding([7, 10])
                            .style(move |t, s| pill_button_style(t, s, is_obs))
                            .on_press(Message::SwitchWallpaper("obsidian".into())),
                        button(container(text("Aurora Prism").size(11)).center_x(Length::Fill))
                            .width(Length::FillPortion(1))
                            .padding([7, 10])
                            .style(move |t, s| pill_button_style(t, s, is_aur))
                            .on_press(Message::SwitchWallpaper("aurora".into())),
                    ]
                    .spacing(8),
                ]
                .spacing(10),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
        );

        col.into()
    }

    fn view_settings_network(&self) -> Element<'_, Message> {
        let ts_label = if self.sys_controls.tailscale_ready {
            "Tailscale Ready — click to sign in"
        } else {
            "Install Tailscale in terminal"
        };
        column![
            container(
                column![
                    row![
                        text(format!(
                            "Wi-Fi · {}",
                            self.sys_controls
                                .active_wifi
                                .as_deref()
                                .unwrap_or("Disconnected")
                        ))
                        .size(13),
                        horizontal_space(),
                        button(text("Advanced Wi-Fi & VPN").size(11))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::LaunchApp("nm-connection-editor".into(), vec![])),
                    ]
                    .align_y(Alignment::Center),
                    text("Tip: Click any secured Wi-Fi in Control Center to enter its password inline.")
                        .size(11)
                        .color(TEXT_MUTED),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            container(
                row![
                    column![
                        text("UFW Firewall Protection").size(13),
                        text("Blocks unsolicited incoming connections to dev ports on public Wi-Fi")
                            .size(11)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    container(
                        text(if self.sys_controls.firewall_active {
                            "ACTIVE"
                        } else {
                            "INACTIVE"
                        })
                        .size(10)
                        .color(if self.sys_controls.firewall_active {
                            ACCENT_EMERALD
                        } else {
                            ACCENT_AMBER
                        }),
                    )
                    .padding([4, 9])
                    .style(badge_chip_style),
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            container(
                row![
                    column![
                        text("Tailscale Mesh VPN & LAN Drop").size(13),
                        text(ts_label).size(11).color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text(if self.sys_controls.tailscale_ready {
                        "Tailscale Up"
                    } else {
                        "Install Tailscale"
                    }).size(11))
                        .padding([5, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp(
                            "alacritty".into(),
                            vec![
                                "-e".into(),
                                "bash".into(),
                                "-c".into(),
                                if self.sys_controls.tailscale_ready {
                                    "sudo tailscale up; read -r -p 'Press Enter...'".into()
                                } else {
                                    "curl -fsSL https://tailscale.com/install.sh | sh && sudo tailscale up; read -r -p 'Press Enter...'".into()
                                },
                            ],
                        )),
                    button(text("LAN Drop").size(11))
                        .padding([5, 10])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::LaunchApp(
                            "alacritty".into(),
                            vec!["-e".into(), "/usr/local/bin/koda-drop".into()],
                        )),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
        ]
        .spacing(10)
        .into()
    }

    fn view_settings_power(&self) -> Element<'_, Message> {
        let bat_str = if let Some(b) = &self.sys_controls.battery {
            format!(
                "{}% ({})",
                b.percent,
                if b.charging { "Charging" } else { "On Battery" }
            )
        } else {
            "AC Power / No battery telemetry".into()
        };
        let prof = self.sys_controls.power_profile.as_str();

        column![
            container(
                column![
                    row![
                        text("Battery & Thermal Profile").size(13),
                        horizontal_space(),
                        text(bat_str).size(12).color(ACCENT_EMERALD),
                    ],
                    container(
                        row![
                            button(container(text("Power Saver").size(11)).center_x(Length::Fill))
                                .width(Length::FillPortion(1))
                                .padding([6, 8])
                                .style(move |t, s| segmented_item_style(
                                    t,
                                    s,
                                    prof == "power-saver"
                                ))
                                .on_press(Message::SetPowerProfile("power-saver".into())),
                            button(container(text("Balanced").size(11)).center_x(Length::Fill))
                                .width(Length::FillPortion(1))
                                .padding([6, 8])
                                .style(move |t, s| segmented_item_style(t, s, prof == "balanced"))
                                .on_press(Message::SetPowerProfile("balanced".into())),
                            button(container(text("Performance").size(11)).center_x(Length::Fill))
                                .width(Length::FillPortion(1))
                                .padding([6, 8])
                                .style(move |t, s| segmented_item_style(
                                    t,
                                    s,
                                    prof == "performance"
                                ))
                                .on_press(Message::SetPowerProfile("performance".into())),
                        ]
                        .spacing(4),
                    )
                    .width(Length::Fill)
                    .padding(4)
                    .style(segmented_tray_style),
                ]
                .spacing(10),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            container(
                row![
                    column![
                        text("Screen Lock & Auto-Sleep (swayidle)").size(13),
                        text("Dims after 15 minutes without use, locks after 20 and then switches the screen off. Always locks before sleep.")
                            .size(11)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text("Screen off").size(11))
                        .padding([6, 11])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::ScreenOff),
                    button(text("Lock Now (Win+L)").size(11))
                        .padding([6, 11])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::LockScreen),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
        ]
        .spacing(10)
        .into()
    }

    fn view_settings_shortcuts(&self) -> Element<'_, Message> {
        let rows = [
            ("Alt + Shift", "Switch Keyboard Language (change it under Keyboard & Mouse)"),
            ("Win + Space", "Spotlight (Apps, Windows, /files, ?ai, =math)"),
            ("Win + K", "Vetra Hub (200+ Skills, Blueprints, App Store, WinBox, Rewind)"),
            ("Win + Shift + A", "Vetra AI Studio (Two-Sided Local Agentic Chat & Servers)"),
            ("Win + A / Win + I", "Control Center / VetraOS Settings"),
            ("Win + J / Win + Shift + J", "Jarvis / Jarvis Hands-Free"),
            ("Win + E / Win + T", "Files / Terminal"),
            ("Win + Shift + R", "Record the Screen"),
            ("Win + Shift + E", "Explain the Error in the Clipboard"),
            ("Win + N", "Notifications & Calendar"),
            ("Win + D", "Show / Restore Desktop"),
            ("Win + Shift + S", "Vetra Snip & Vision OCR (Screenshot + Text + AI)"),
            ("Win + Shift + C", "Screen Color Picker (Copies #HEX)"),
            ("Win + V", "Clipboard Vault & AI Stack-Trace Explainer"),
            ("Win + 1..4", "Switch Virtual Workspace (Code / Web / AI / WinBox)"),
            ("Win + Left / Right / Up", "Snap Window Left / Right / Maximize"),
            ("Win + L / Win + F12", "Lock Screen / Deep Vibe Focus Mode (25m)"),
        ];

        let mut list = column![].spacing(6);
        for (k, d) in rows {
            list = list.push(
                container(
                    row![
                        container(text(k).size(11).color(ACCENT_SKY))
                            .padding([3, 8])
                            .style(badge_chip_style),
                        text(d).size(11).color(TEXT_SECONDARY),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(bento_card_style),
            );
        }
        list.into()
    }

    fn view_settings_winbox(&self) -> Element<'_, Message> {
        column![
            container(
                row![
                    column![
                        text("Windows 11 C:\\ Safe Dual-Boot Bridge").size(13),
                        text("Auto-mounts your Windows NTFS drive safely at ~/Windows-C (read-only if Fast Startup is on).")
                            .size(11)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text("Mount & Open C:").size(11))
                        .padding([6, 11])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::LaunchApp(
                            "/usr/local/bin/koda-winbridge".into(),
                            vec!["open".into()],
                        )),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            container(
                row![
                    column![
                        text("Wine + DXVK").size(13),
                        text("Runs Windows .exe and .msi programs, on the NVIDIA card when there is one.")
                            .size(11)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text("Open Wine C:\\").size(11))
                        .padding([6, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::OpenCDrive),
                    button(text("Install VC++ / DXVK").size(11))
                        .padding([6, 10])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::RunExeRuntimeSetup),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
        ]
        .spacing(10)
        .into()
    }

    fn view_settings_system(&self) -> Element<'_, Message> {
        let podman_txt = if self.sys_controls.podman_ready {
            "Rootless Podman + docker CLI shim READY (0 MB idle RAM)"
        } else {
            "Not installed"
        };

        let mut err_list = column![].spacing(4);
        if self.recent_errors.is_empty() {
            err_list = err_list.push(
                text("No errors recorded.")
                    .size(10)
                    .color(ACCENT_EMERALD),
            );
        } else {
            for ev in self.recent_errors.iter().take(5) {
                err_list = err_list.push(
                    text(format!(
                        "• [{}] {}: {}",
                        ev.component,
                        ev.code,
                        shorten(&ev.message, 84)
                    ))
                    .size(10)
                    .color(ACCENT_AMBER),
                );
            }
        }

        let (send_label, send_msg) = self.guarded(
            "send-report",
            "Send This Text",
            "The report will be public on GitHub. Press again to send it.",
            Message::SendDiagnosticsNow,
        );
        let (label, msg) = match (self.telemetry_sending, &self.report) {
            (true, _) => ("Please wait...", None),
            (_, Some(_)) => (send_label, Some(send_msg)),
            _ => ("Read a Report", Some(Message::PreviewReport)),
        };
        let mut main_button = row![button(text(label).size(10))
            .padding([6, 12])
            .style(|t, s| pill_button_style(t, s, !self.telemetry_sending))
            .on_press_maybe(msg)]
        .spacing(6);
        let mut report_view = column![].spacing(4);
        if let Some(report) = &self.report {
            main_button = main_button.push(
                button(text("Do Not Send").size(10))
                    .padding([6, 12])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::CloseReport),
            );
            report_view = report_view
                .push(text("This is the whole report. Keys, addresses and your home folder were removed. Read it before you send it.").size(10).color(ACCENT_SKY))
                .push(
                    scrollable(text(report.as_str()).size(10).color(TEXT_SECONDARY).width(Length::Fill))
                        .style(slim_scroll_style)
                        .height(Length::Fixed(220.0)),
                );
        }
        let telemetry_card = container(
            column![
                row![
                    column![
                        text(format!(
                            "Error Log & Reports ({} recent)",
                            self.recent_errors.len()
                        ))
                        .size(13),
                        text("Errors are kept on this computer. Nothing is sent on its own. A report is a PUBLIC issue on github.com/Astra321/vetraos, and you read every word of it first.")
                            .size(10)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(
                        text(if self.telemetry_cfg.auto_send {
                            "Prepare reports for me: ON"
                        } else {
                            "Prepare reports for me: OFF"
                        })
                        .size(10)
                    )
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, self.telemetry_cfg.auto_send))
                    .on_press(Message::ToggleTelemetryAutoSend),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                err_list,
                report_view,
                row![
                    main_button,
                    button(text("Clear Log").size(10))
                        .padding([6, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::ClearDiagnosticsLog),
                ]
                .spacing(6),
            ]
            .spacing(7),
        )
        .width(Length::Fill)
        .padding(12)
        .style(bento_card_style);

        column![
            container(
                column![
                    text(format!("{} — System Health", vibe_core::os_label())).size(13),
                    text(format!(
                        "Memory: {:.1}/{:.1} GB · {}",
                        self.snapshot.used_ram_mb as f32 / 1024.0,
                        self.snapshot.total_ram_mb as f32 / 1024.0,
                        self.zram
                    ))
                    .size(11)
                    .color(ACCENT_EMERALD),
                    text(format!("Containers: {podman_txt}"))
                        .size(11)
                        .color(ACCENT_SKY),
                    text("Keyring: gnome-keyring · Polkit: lxpolkit · Notifications: mako · USB/Trash: gvfs + udisks2")
                        .size(10)
                        .color(TEXT_MUTED),
                ]
                .spacing(5),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            telemetry_card,
            container(
                row![
                    column![
                        text("Install on This Computer").size(13),
                        text("Installs VetraOS permanently on its own partition, next to Windows.")
                            .size(11)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text("GParted").size(11))
                        .padding([6, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp("/usr/local/bin/vetra-gparted".into(), vec![])),
                    button(text("Install VetraOS").size(11))
                        .padding([6, 11])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::LaunchApp(
                            "/usr/local/bin/vetra-install-gui".into(),
                            vec![],
                        )),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            row![
                button(text("Software Update").size(11))
                    .padding([6, 12])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::SwitchSettingsTab(SettingsTab::Update)),
                button(text("Run vetra-doctor").size(11))
                    .padding([6, 12])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::LaunchApp(
                        "alacritty".into(),
                        vec![
                            "-e".into(),
                            "bash".into(),
                            "-c".into(),
                            "vibe-doctor; read -p 'Press Enter...'".into(),
                        ],
                    )),
                button(text("First-Boot Setup Wizard").size(11))
                    .padding([6, 12])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::LaunchApp(
                        "alacritty".into(),
                        vec!["-e".into(), "vibe-wizard".into()],
                    )),
            ]
            .spacing(8),
        ]
        .spacing(10)
        .into()
    }

    fn view_settings_update(&self) -> Element<'_, Message> {
        let st = &self.update_status;
        let prog = &self.update_progress;

        let (headline, subline, accent) = if prog.running {
            (
                format!("Installing Update (Step {}/{})", prog.step, prog.total_steps.max(7)),
                prog.label.clone(),
                ACCENT_SKY,
            )
        } else if self.update_checking {
            (
                "Checking for VetraOS updates...".into(),
                "Querying GitHub (Astra321/vetraos), APT & Flatpak...".into(),
                ACCENT_SKY,
            )
        } else if st.has_any_update() {
            (
                "VetraOS Software Update Available".into(),
                format!(
                    "Installed: {}  ->  Latest: {} ({}) · {} OS commit(s), {} APT, {} Flatpak",
                    st.current_commit,
                    st.latest_commit,
                    if st.latest_date.is_empty() { "GitHub" } else { &st.latest_date },
                    st.commits_behind,
                    st.apt_updates,
                    st.flatpak_updates
                ),
                ACCENT_AMBER,
            )
        } else if st.error.is_some() {
            (
                "Could Not Check for Updates".into(),
                "See the note below, then try again.".into(),
                ACCENT_AMBER,
            )
        } else if st.checked {
            (
                "VetraOS is Up to Date".into(),
                format!(
                    "Version {} ({}) · Last checked {}",
                    if st.current_version.is_empty() { vibe_core::OS_VERSION } else { &st.current_version },
                    if st.current_commit.is_empty() { "latest" } else { &st.current_commit },
                    st.checked_at
                ),
                ACCENT_EMERALD,
            )
        } else {
            (
                "VetraOS Over-The-Air Software Update".into(),
                "Check for OS shell, Jarvis, AI Studio, driver, APT & Flatpak updates in 1 click.".into(),
                ACCENT_SKY,
            )
        };

        let mut hero = column![
            row![
                column![
                    text(headline).size(15).color(accent),
                    text(subline).size(11).color(TEXT_SECONDARY),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(text(if self.update_checking { "Checking..." } else { "Check Now" }).size(11))
                    .padding([7, 12])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::CheckUpdatesNow),
                button(
                    text(if prog.running {
                        "Updating..."
                    } else if st.has_any_update() {
                        "Update & Install Now"
                    } else {
                        "Re-Sync & Update All"
                    })
                    .size(11)
                )
                .padding([7, 14])
                .style(|t, s| pill_button_style(t, s, !prog.running))
                .on_press(Message::ApplyUpdatesNow),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        if prog.running || prog.done {
            hero = hero.push(progress_bar(0.0..=100.0, prog.percent).height(Length::Fixed(7.0)));
            if !prog.log_tail.is_empty() {
                hero = hero.push(
                    container(
                        text(&prog.log_tail)
                            .size(10)
                            .color(TEXT_SECONDARY),
                    )
                    .width(Length::Fill)
                    .padding(9)
                    .style(segmented_tray_style),
                );
            }
        }

        if let Some(err) = &st.error {
            hero = hero.push(text(format!("Note: {err}")).size(10).color(ACCENT_AMBER));
        }

        let mut col = column![
            container(hero)
                .width(Length::Fill)
                .padding(14)
                .style(bento_card_style),
        ]
        .spacing(10);

        // Live Changelog Card from GitHub
        if !st.changelog.is_empty() {
            let mut changes = column![
                text("What's New in This Update (github.com/Astra321/vetraos)")
                    .size(12)
                    .color(ACCENT_SKY),
            ]
            .spacing(5);
            for line in &st.changelog {
                changes = changes.push(text(format!("• {line}")).size(11).color(TEXT_PRIMARY));
            }
            col = col.push(
                container(changes)
                    .width(Length::Fill)
                    .padding(12)
                    .style(bento_card_style),
            );
        }

        // Update Preferences Card
        let pref_btn = |label: &'static str, on: bool, msg: Message| {
            button(
                row![
                    text(label).size(11).width(Length::Fill),
                    text(if on { "ON" } else { "OFF" })
                        .size(10)
                        .color(if on { ACCENT_EMERALD } else { TEXT_MUTED }),
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::FillPortion(1))
            .padding([8, 10])
            .style(move |t, s| pill_button_style(t, s, on))
            .on_press(msg)
        };

        let prefs_card = container(
            column![
                text("Automatic Update Settings").size(12).color(TEXT_SECONDARY),
                row![
                    pref_btn("Auto-Check Every 6 Hours", self.updater_cfg.auto_check, Message::ToggleUpdaterAutoCheck),
                    pref_btn("Checkpoint of ~/Projects", self.updater_cfg.btrfs_snapshot, Message::ToggleUpdaterSnapshot),
                ]
                .spacing(8),
                row![
                    pref_btn("Include APT System Packages", self.updater_cfg.include_apt, Message::ToggleUpdaterApt),
                    pref_btn("Include Flatpak Apps", self.updater_cfg.include_flatpak, Message::ToggleUpdaterFlatpak),
                ]
                .spacing(8),
                row![pref_btn(
                    "Development versions: newer, less tested, not signed",
                    self.updater_cfg.channel == "edge",
                    Message::ToggleUpdaterChannel,
                )],
                row![
                    text("The replaced VetraOS files are kept: `vetra-update --rollback` puts them back. A checkpoint of ~/Projects is saved as well.")
                        .size(10)
                        .color(TEXT_MUTED)
                        .width(Length::Fill),
                    button(text("Update in a Terminal").size(10))
                        .padding([5, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp(
                            "alacritty".into(),
                            vec!["-e".into(), "/usr/local/bin/vetra-update".into()],
                        )),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding(12)
        .style(bento_card_style);

        col = col.push(prefs_card);

        if !self.saved_states.is_empty() {
            let mut list = column![
                text("Go Back to Before an Update").size(12).color(TEXT_SECONDARY),
                text("Undoes changes to the system and its packages, also databases and Docker data. Your own files in the home folder stay as they are now.")
                    .size(10)
                    .color(TEXT_MUTED),
            ]
            .spacing(6);
            for state in &self.saved_states {
                let (label, msg) = self.guarded(
                    &format!("restore-{}", state.name),
                    "Go Back",
                    "The next start uses this state. Press again to do it.",
                    Message::RestoreState(state.name.clone()),
                );
                let (delete_label, delete) = self.guarded(
                    &format!("delete-{}", state.name),
                    "Delete",
                    "This way back will be gone. Press again to free its space.",
                    Message::DeleteState(state.name.clone()),
                );
                let idle = !self.restoring && !self.update_progress.running;
                list = list.push(
                    row![
                        text(if state.running { format!("{} (running now)", state.title) } else { state.title.clone() })
                            .size(11)
                            .color(TEXT_PRIMARY)
                            .width(Length::Fill),
                        button(text(label).size(10))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press_maybe(idle.then_some(msg)),
                        button(text(delete_label).size(10))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press_maybe((idle && !state.running).then_some(delete)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            col = col.push(container(list).width(Length::Fill).padding(12).style(bento_card_style));
        }
        col.into()
    }

    fn view_hub(&self) -> Element<'_, Message> {
        let is_s = self.hub_tab == HubTab::Skills;
        let is_u = self.hub_tab == HubTab::UiVault;
        let is_b = self.hub_tab == HubTab::Blueprints;
        let is_st = self.hub_tab == HubTab::Store;
        let is_d = self.hub_tab == HubTab::DevTools;
        let is_w = self.hub_tab == HubTab::WinBox;
        let is_r = self.hub_tab == HubTab::Rewind;

        let seg_tabs = container(
            row![
                button(text("Skills").size(10))
                    .padding([5, 9])
                    .style(move |t, s| segmented_item_style(t, s, is_s))
                    .on_press(Message::SwitchHubTab(HubTab::Skills)),
                button(text("UI Vault").size(10))
                    .padding([5, 9])
                    .style(move |t, s| segmented_item_style(t, s, is_u))
                    .on_press(Message::SwitchHubTab(HubTab::UiVault)),
                button(text("Blueprints").size(10))
                    .padding([5, 9])
                    .style(move |t, s| segmented_item_style(t, s, is_b))
                    .on_press(Message::SwitchHubTab(HubTab::Blueprints)),
                button(text("Store").size(10))
                    .padding([5, 9])
                    .style(move |t, s| segmented_item_style(t, s, is_st))
                    .on_press(Message::SwitchHubTab(HubTab::Store)),
                button(text("DevTools").size(10))
                    .padding([5, 9])
                    .style(move |t, s| segmented_item_style(t, s, is_d))
                    .on_press(Message::SwitchHubTab(HubTab::DevTools)),
                button(text("WinBox").size(10))
                    .padding([5, 9])
                    .style(move |t, s| segmented_item_style(t, s, is_w))
                    .on_press(Message::SwitchHubTab(HubTab::WinBox)),
                button(text("Rewind").size(10))
                    .padding([5, 9])
                    .style(move |t, s| segmented_item_style(t, s, is_r))
                    .on_press(Message::SwitchHubTab(HubTab::Rewind)),
            ]
            .spacing(3),
        )
        .padding(3)
        .style(segmented_tray_style);

        let top_bar = row![
            seg_tabs,
            horizontal_space(),
            button(text("OpenCode Box").size(11))
                .padding([6, 10])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::LaunchApp(
                    "alacritty".into(),
                    vec!["-e".into(), "vibe-box".into(), "opencode".into()],
                )),
            button(text("Claude Box").size(11))
                .padding([6, 10])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::LaunchApp(
                    "alacritty".into(),
                    vec!["-e".into(), "vibe-box".into(), "claude".into()],
                )),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = match self.hub_tab {
            HubTab::Skills => self.view_skills_tab(),
            HubTab::UiVault => self.view_ui_vault_tab(),
            HubTab::Blueprints => self.view_blueprints_tab(),
            HubTab::Store => self.view_store_tab(),
            HubTab::DevTools => self.view_devtools_tab(),
            HubTab::WinBox => self.view_winbox_tab(),
            HubTab::Rewind => self.view_rewind_tab(),
        };

        let sub = if self.loading {
            "Indexing skills vault...".into()
        } else {
            format!(
                "{} skills synced · {} checkpoints",
                self.skills.len(),
                self.rewind_items.len()
            )
        };

        column![self.header_bar("Vetra Hub", sub), top_bar, body]
            .spacing(10)
            .into()
    }

    fn view_skills_tab(&self) -> Element<'_, Message> {
        let cats = ["All", "Engineering", "Design & UI", "Agents & AI", "Growth & Content"];
        let mut cat_row = row![].spacing(4);
        for c in cats {
            let active = self.skill_category == c;
            cat_row = cat_row.push(
                button(text(c).size(10))
                    .padding([4, 9])
                    .style(move |t, s| segmented_item_style(t, s, active))
                    .on_press(Message::SkillCategorySelected(c.to_string())),
            );
        }

        let sq = self.skill_search.to_lowercase();
        let mut skills_col = column![].spacing(6);
        if self.loading && self.skills.is_empty() {
            skills_col = skills_col.push(
                container(text("Indexing local & curated skills...").size(12).color(TEXT_SECONDARY))
                    .padding(14)
                    .width(Length::Fill)
                    .style(bento_card_style),
            );
        } else {
            for skill in self
                .skills
                .iter()
                .filter(|s| {
                    (self.skill_category == "All" || s.category == self.skill_category)
                        && (sq.is_empty()
                            || s.name.to_lowercase().contains(&sq)
                            || s.source.to_lowercase().contains(&sq)
                            || s.description.to_lowercase().contains(&sq))
                })
                .take(80)
            {
                let en = skill.enabled;
                skills_col = skills_col.push(
                    container(
                        row![
                            column![
                                row![
                                    text(&skill.name).size(12),
                                    container(text(&skill.source).size(9).color(ACCENT_AMBER))
                                        .padding([2, 6])
                                        .style(badge_chip_style),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                                text(shorten(&skill.description, 85))
                                    .size(10)
                                    .color(TEXT_MUTED),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text(if en { "ON" } else { "OFF" }).size(10))
                                .padding([4, 10])
                                .style(move |t, s| pill_button_style(t, s, en))
                                .on_press(Message::ToggleSkill(skill.id.clone())),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 11])
                    .style(bento_card_style),
                );
            }
        }

        let mut curated_col = column![
            row![
                text("Curated Packs").size(12).color(ACCENT_AMBER),
                horizontal_space(),
                button(text("Sync").size(10))
                    .padding([4, 8])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::SyncSkillsNow),
                button(text("Pull").size(10))
                    .padding([4, 8])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::PullCuratedSkills),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        ]
        .spacing(5);

        for r in &self.curated {
            curated_col = curated_col.push(
                container(
                    column![
                        row![
                            text(&r.name).size(11),
                            horizontal_space(),
                            text(&r.stars_hint).size(10).color(ACCENT_AMBER),
                        ],
                        text(&r.repo).size(10).color(ACCENT_SKY),
                    ]
                    .spacing(1),
                )
                .padding([6, 9])
                .width(Length::Fill)
                .style(bento_card_style),
            );
        }

        row![
            column![
                row![
                    text_input("Filter skills (ponytail, ecc, superpowers...)", &self.skill_search)
                        .on_input(Message::SkillSearchChanged)
                        .style(glass_input_style)
                        .padding([7, 11])
                        .size(12),
                    button(text("Refresh").size(11))
                        .padding([7, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::RefreshVault),
                ]
                .spacing(6),
                cat_row,
                slim_scrollable(skills_col).height(Length::Fill),
            ]
            .spacing(8)
            .width(Length::FillPortion(7)),
            slim_scrollable(curated_col)
                .height(Length::Fill)
                .width(Length::FillPortion(4)),
        ]
        .spacing(12)
        .height(Length::Fill)
        .into()
    }

    fn view_blueprints_tab(&self) -> Element<'_, Message> {
        let mut cards = column![].spacing(8);
        for bp in &self.blueprints {
            let id = bp.id.to_string();
            cards = cards.push(
                container(
                    row![
                        column![
                            text(bp.name).size(13),
                            text(bp.stack).size(11).color(ACCENT_SKY),
                            text(bp.description).size(10).color(TEXT_MUTED),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        row![
                            button(text("Antigravity").size(11))
                                .padding([5, 10])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::CreateBlueprint(
                                    id.clone(),
                                    "antigravity-app".into(),
                                )),
                            button(text("VS Code").size(11))
                                .padding([5, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::CreateBlueprint(id.clone(), "code".into())),
                            button(text("Zed").size(11))
                                .padding([5, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::CreateBlueprint(id, "zed".into())),
                        ]
                        .spacing(6),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding(11)
                .style(bento_card_style),
            );
        }

        column![
            row![
                text("Project Name:").size(12).color(TEXT_SECONDARY),
                text_input("my-vetra-app", &self.new_project_name)
                    .on_input(Message::ProjectNameChanged)
                    .style(glass_input_style)
                    .padding([7, 10])
                    .size(12)
                    .width(Length::Fixed(240.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            slim_scrollable(cards).height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    fn view_winbox_tab(&self) -> Element<'_, Message> {
        let gpu_on = self.exe_gpu_turbo;
        let iso_on = self.exe_isolated;
        let controls = container(
            row![
                button(
                    text(if gpu_on {
                        "NVIDIA Graphics: ON"
                    } else {
                        "NVIDIA Graphics: OFF"
                    })
                    .size(11)
                )
                .padding([5, 10])
                .style(move |t, s| pill_button_style(t, s, gpu_on))
                .on_press(Message::ToggleExeGpuTurbo),
                button(
                    text(if iso_on {
                        "Isolated Bottle: ON"
                    } else {
                        "Isolated Bottle: OFF"
                    })
                    .size(11)
                )
                .padding([5, 10])
                .style(move |t, s| pill_button_style(t, s, iso_on))
                .on_press(Message::ToggleExeIsolated),
                horizontal_space(),
                button(text("Windows C:").size(11))
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::LaunchApp(
                        "/usr/local/bin/koda-winbridge".into(),
                        vec!["open".into()],
                    )),
                button(text("Wine C:\\").size(11))
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::OpenCDrive),
                button(text("VC++ / DXVK").size(11))
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::RunExeRuntimeSetup),
            ]
            .spacing(6),
        )
        .padding(9)
        .style(bento_card_style);

        let bar = row![
            text_input("Path to any Windows .exe or .msi...", &self.exe_path_input)
                .on_input(Message::ExePathChanged)
                .on_submit(Message::LaunchCustomExe)
                .style(glass_input_style)
                .padding([7, 11])
                .size(12),
            button(text("Launch .exe").size(11))
                .padding([7, 12])
                .style(|t, s| pill_button_style(t, s, true))
                .on_press(Message::LaunchCustomExe),
        ]
        .spacing(8);

        let mut list = column![].spacing(6);
        let win_apps: Vec<&AppEntry> = self
            .apps
            .iter()
            .filter(|a| a.kind == AppKind::WindowsExe)
            .collect();
        if win_apps.is_empty() {
            list = list.push(
                container(
                    text("Drop any .exe or .msi into ~/Downloads, ~/Desktop, or ~/WindowsApps — or click 'Windows C:' above.")
                        .size(11)
                        .color(TEXT_MUTED),
                )
                .padding(14)
                .width(Length::Fill)
                .style(bento_card_style),
            );
        } else {
            for app in win_apps {
                let raw_path = app.args.get(1).cloned().unwrap_or_default();
                list = list.push(
                    container(
                        row![
                            self.app_icon(app, 24.0),
                            column![
                                text(&app.name).size(12),
                                text(&app.subtitle).size(10).color(TEXT_MUTED),
                            ]
                            .width(Length::Fill),
                            button(text("Run").size(11))
                                .padding([4, 10])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::LaunchApp(app.command.clone(), app.args.clone())),
                            button(text("Pin").size(11))
                                .padding([4, 9])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::PinExe(raw_path)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 11])
                    .style(bento_card_style),
                );
            }
        }

        column![controls, bar, slim_scrollable(list).height(Length::Fill)]
            .spacing(9)
            .height(Length::Fill)
            .into()
    }

    fn view_rewind_tab(&self) -> Element<'_, Message> {
        let bar = container(
            row![
                text("Auto-saved before every Safe Box AI agent session")
                    .size(11)
                    .color(TEXT_SECONDARY),
                horizontal_space(),
                button(text("+ Save Checkpoint").size(11))
                    .padding([5, 11])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::RewindSnapNow),
            ]
            .align_y(Alignment::Center),
        )
        .padding(9)
        .style(bento_card_style);

        let mut list = column![].spacing(6);
        if self.rewind_items.is_empty() {
            list = list.push(
                container(
                    text("No checkpoints yet — click '+ Save Checkpoint' or launch an agent in Safe Box.")
                        .size(11)
                        .color(TEXT_MUTED),
                )
                .padding(14)
                .width(Length::Fill)
                .style(bento_card_style),
            );
        } else {
            for item in &self.rewind_items {
                let (restore_label, restore_msg) = self.guarded(
                    &format!("restore-{}", item.id),
                    "Restore",
                    "This replaces the files in the folder (the present state is saved first). Press again to restore.",
                    Message::RewindRestore(item.id.clone()),
                );
                list = list.push(
                    container(
                        row![
                            column![
                                row![
                                    text(&item.note).size(12),
                                    text(&item.timestamp).size(10).color(ACCENT_SKY),
                                ]
                                .spacing(8),
                                text(&item.project_dir).size(10).color(TEXT_MUTED),
                            ]
                            .width(Length::Fill),
                            button(text(restore_label).size(11))
                                .padding([4, 10])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(restore_msg),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 11])
                    .style(bento_card_style),
                );
            }
        }

        column![bar, slim_scrollable(list).height(Length::Fill)]
            .spacing(9)
            .height(Length::Fill)
            .into()
    }

    fn view_store_tab(&self) -> Element<'_, Message> {
        let apps: [(&str, &str, &str, &str); 12] = [
            ("Discord", "Chat, voice & dev communities", "flatpak", "com.discordapp.Discord"),
            ("Spotify", "Music & coding focus playlists", "flatpak", "com.spotify.Client"),
            ("OBS Studio", "Screen recording & streaming", "flatpak", "com.obsproject.Studio"),
            ("Postman", "API testing & collections", "flatpak", "com.getpostman.Postman"),
            ("Obsidian", "Jarvis Memory Vault (~/VetraMemory) + Graph View", "flatpak", "md.obsidian.Obsidian"),
            ("Blender", "3D modeling & rendering", "flatpak", "org.blender.Blender"),
            ("Telegram", "Fast desktop messaging", "flatpak", "org.telegram.desktop"),
            ("VLC Media", "Play any video or audio format", "flatpak", "org.videolan.VLC"),
            ("GIMP", "Image & UI asset editing", "flatpak", "org.gimp.GIMP"),
            ("DBeaver", "Universal SQL & Postgres client", "flatpak", "io.dbeaver.DBeaverCommunity"),
            ("Bitwarden", "Open-source password vault", "flatpak", "com.bitwarden.desktop"),
            ("Steam", "PC gaming via Proton", "flatpak", "com.valvesoftware.Steam"),
        ];

        let mut grid = column![].spacing(7);
        for pair in apps.chunks(2) {
            let mut r = row![].spacing(8);
            for (name, desc, kind, pkg) in pair {
                let install_cmd = if *kind == "flatpak" {
                    format!("sudo flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo; if flatpak install -y flathub {pkg}; then echo 'Installed. You find it in the Start menu.'; else echo 'The installation did not work.'; fi; read -r -p 'Press Enter...'")
                } else {
                    format!("if sudo apt-get update && sudo apt-get install -y {pkg}; then echo 'Installed.'; else echo 'The installation did not work.'; fi; read -r -p 'Press Enter...'")
                };
                r = r.push(
                    container(
                        row![
                            column![
                                text(*name).size(12).color(TEXT_PRIMARY),
                                text(*desc).size(10).color(TEXT_MUTED),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text("Install").size(10))
                                .padding([5, 11])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::LaunchApp(
                                    "alacritty".into(),
                                    vec!["-e".into(), "bash".into(), "-c".into(), install_cmd],
                                )),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::FillPortion(1))
                    .padding([8, 11])
                    .style(bento_card_style),
                );
            }
            grid = grid.push(r);
        }

        column![
            container(
                row![
                    text("Vetra App Store · 1-Click Flathub & APT Installer")
                        .size(11)
                        .color(TEXT_SECONDARY),
                    horizontal_space(),
                    button(text("Update All").size(10))
                        .padding([4, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp(
                            "alacritty".into(),
                            vec!["-e".into(), "/usr/local/bin/vetra-update".into()],
                        )),
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 11])
            .style(bento_card_style),
            slim_scrollable(grid).height(Length::Fill),
        ]
        .spacing(8)
        .height(Length::Fill)
        .into()
    }

    fn view_ui_vault_tab(&self) -> Element<'_, Message> {
        let cats = ["All", "Text", "Cards", "Navigation", "Backgrounds", "Interactive", "Layouts"];
        let mut cat_row = row![].spacing(5);
        for c in cats {
            let active = self.ui_category == c;
            cat_row = cat_row.push(
                button(text(c).size(10))
                    .padding([4, 9])
                    .style(move |t, s| pill_button_style(t, s, active))
                    .on_press(Message::UiCategorySelected(c.into())),
            );
        }

        let needle = self.ui_search.trim().to_lowercase();
        let filtered: Vec<&UiComponentRef> = self
            .ui_components
            .iter()
            .filter(|c| {
                (self.ui_category == "All" || c.category.eq_ignore_ascii_case(&self.ui_category))
                    && (needle.is_empty()
                        || c.name.to_lowercase().contains(&needle)
                        || c.description.to_lowercase().contains(&needle)
                        || c.source.to_lowercase().contains(&needle))
            })
            .collect();

        let mut grid = column![].spacing(7);
        if filtered.is_empty() {
            grid = grid.push(
                container(
                    text("No matching UI components found in /usr/share/vibeos/ui-vault/components.json.")
                        .size(11)
                        .color(TEXT_MUTED),
                )
                .width(Length::Fill)
                .padding(14)
                .style(bento_card_style),
            );
        } else {
            for pair in filtered.chunks(2) {
                let mut r = row![].spacing(8);
                for comp in pair {
                    r = r.push(
                        container(
                            column![
                                row![
                                    text(&comp.name).size(12).color(TEXT_PRIMARY),
                                    horizontal_space(),
                                    container(text(&comp.source).size(9).color(ACCENT_SKY))
                                        .padding([2, 6])
                                        .style(badge_chip_style),
                                ]
                                .align_y(Alignment::Center),
                                text(&comp.description).size(10).color(TEXT_SECONDARY),
                                row![
                                    text(&comp.deps).size(9).color(TEXT_MUTED).width(Length::Fill),
                                    button(text("Copy TSX").size(10))
                                        .padding([4, 9])
                                        .style(|t, s| pill_button_style(t, s, true))
                                        .on_press(Message::UiCopyCode(
                                            comp.name.clone(),
                                            comp.code.clone(),
                                        )),
                                    button(text("Drop to Projects").size(10))
                                        .padding([4, 9])
                                        .style(|t, s| pill_button_style(t, s, false))
                                        .on_press(Message::UiDropComponent(comp.id.clone())),
                                ]
                                .spacing(5)
                                .align_y(Alignment::Center),
                            ]
                            .spacing(5),
                        )
                        .width(Length::FillPortion(1))
                        .padding([8, 11])
                        .style(bento_card_style),
                    );
                }
                if pair.len() == 1 {
                    r = r.push(Space::with_width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
        }

        column![
            row![
                text_input(
                    "Search 24 baked-in React Bits / Shadcn / Motion components...",
                    &self.ui_search
                )
                .on_input(Message::UiSearchChanged)
                .style(glass_input_style)
                .padding([6, 10])
                .size(11),
                container(
                    text(format!("{} offline", self.ui_components.len()))
                        .size(10)
                        .color(ACCENT_EMERALD)
                )
                .padding([5, 9])
                .style(badge_chip_style),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            cat_row,
            slim_scrollable(grid).height(Length::Fill),
        ]
        .spacing(7)
        .height(Length::Fill)
        .into()
    }

    fn view_devtools_tab(&self) -> Element<'_, Message> {
        let tool_btn = |lbl: &'static str, key: &'static str, accent: bool| {
            button(text(lbl).size(10))
                .padding([5, 10])
                .style(move |t, s| pill_button_style(t, s, accent))
                .on_press(Message::DevRunTool(key.into()))
        };

        column![
            row![
                tool_btn("JSON Pretty", "json_pretty", true),
                tool_btn("JSON Minify", "json_min", false),
                tool_btn("Base64 Enc", "b64_enc", false),
                tool_btn("Base64 Dec", "b64_dec", false),
                tool_btn("Decode JWT", "jwt", true),
                tool_btn("New UUID v4", "uuid", false),
                tool_btn("Now Timestamp", "time", false),
                horizontal_space(),
                button(text("Copy Output").size(10))
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, !self.dev_output.is_empty()))
                    .on_press(Message::CopyClip(self.dev_output.clone())),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            text_input(
                "Paste JSON, Base64 string, or JWT token here...",
                &self.dev_input
            )
            .on_input(Message::DevInputChanged)
            .style(glass_input_style)
            .padding([8, 10])
            .size(11),
            container(
                slim_scrollable(
                    text(if self.dev_output.is_empty() {
                        "Output appears here — click any tool above (100% offline, instant)."
                    } else {
                        &self.dev_output
                    })
                    .size(11)
                    .color(if self.dev_output.is_empty() {
                        TEXT_MUTED
                    } else {
                        TEXT_PRIMARY
                    }),
                )
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(10)
            .style(bento_card_style),
            row![
                text("CLI Dev Stack:").size(10).color(TEXT_MUTED),
                button(text("Start Postgres/Redis (vetra-db)").size(10))
                    .padding([4, 9])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::LaunchApp(
                        "alacritty".into(),
                        vec!["-e".into(), "bash".into(), "-c".into(), "vetra-db status; exec bash".into()],
                    )),
                button(text("Local HTTPS Proxy (vetra-https)").size(10))
                    .padding([4, 9])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::LaunchApp(
                        "alacritty".into(),
                        vec!["-e".into(), "bash".into(), "-c".into(), "vetra-https --help; exec bash".into()],
                    )),
                button(text("Secret Scanner (vetra-env)").size(10))
                    .padding([4, 9])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::LaunchApp(
                        "alacritty".into(),
                        vec!["-e".into(), "bash".into(), "-c".into(), "vetra-env check ~/Projects; read -r -p 'Press Enter...'".into()],
                    )),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(8)
        .height(Length::Fill)
        .into()
    }

    fn view_ports(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(6);
        if self.loading {
            list = list.push(
                container(text("Scanning localhost ports...").size(11).color(TEXT_SECONDARY))
                    .padding(12)
                    .width(Length::Fill)
                    .style(bento_card_style),
            );
        } else if self.active_ports.is_empty() {
            list = list.push(
                container(
                    text("None of your programs is listening on a port.")
                        .size(11)
                        .color(TEXT_MUTED),
                )
                .padding(12)
                .width(Length::Fill)
                .style(bento_card_style),
            );
        } else {
            for p in &self.active_ports {
                let (share_label, share_msg) = self.guarded(
                    &format!("share-{}", p.port),
                    "Share",
                    "Anyone with the link can open this server from the internet. Press again to share.",
                    Message::SharePort(p.port),
                );
                let (kill_label, kill_msg) = self.guarded(
                    &format!("kill-{}", p.port),
                    "Kill",
                    "This ends the program behind the port. Press again to end it.",
                    Message::KillPort(p.port),
                );
                list = list.push(
                    container(
                        row![
                            column![
                                text(format!(":{} · {}", p.port, p.label)).size(12),
                                text(&p.url).size(10).color(ACCENT_SKY),
                            ]
                            .width(Length::Fill),
                            button(text("Open").size(10))
                                .padding([4, 9])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::OpenPort(p.url.clone())),
                            button(text(share_label).size(10))
                                .padding([4, 9])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(share_msg),
                            button(text(kill_label).size(10))
                                .padding([4, 9])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(kill_msg),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 10])
                    .style(bento_card_style),
                );
            }
        }

        column![
            self.header_bar(
                "Port Radar",
                format!("{} live dev servers", self.active_ports.len()),
            ),
            slim_scrollable(list).height(Length::Fill),
        ]
        .spacing(10)
        .into()
    }

    fn view_ai(&self) -> Element<'_, Message> {
        let badge = |name: &str, ok: bool| {
            container(
                text(format!("{name}: {}", if ok { "ON" } else { "--" }))
                    .size(10)
                    .color(if ok { ACCENT_EMERALD } else { TEXT_MUTED }),
            )
            .padding([4, 9])
            .style(badge_chip_style)
        };

        let mut models = column![].spacing(6);
        if self.loading {
            models = models.push(text("Checking Ollama & keys...").size(11).color(TEXT_SECONDARY));
        } else if self.ai_radar.ollama_models.is_empty() {
            models = models.push(
                container(
                    text("No local Ollama models yet — pull one below.")
                        .size(11)
                        .color(TEXT_MUTED),
                )
                .padding(11)
                .width(Length::Fill)
                .style(bento_card_style),
            );
        } else {
            for m in &self.ai_radar.ollama_models {
                let loaded = m.loaded;
                let selected = self
                    .ai_selected_model
                    .as_deref()
                    .map(|s| s == m.name)
                    .unwrap_or(false);
                let dot_color = if loaded { ACCENT_EMERALD } else { TEXT_MUTED };
                models = models.push(
                    container(
                        row![
                            container(Space::with_width(7))
                                .width(Length::Fixed(7.0))
                                .height(Length::Fixed(7.0))
                                .style(move |_| container::Style {
                                    background: Some(iced::Background::Color(dot_color)),
                                    border: iced::Border {
                                        radius: 999.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                            column![
                                text(&m.name).size(12),
                                text(format!(
                                    "{:.1} GB · {}",
                                    m.size_gb,
                                    if loaded { "IN VRAM" } else { "Ready" }
                                ))
                                .size(10)
                                .color(TEXT_MUTED),
                            ]
                            .width(Length::Fill),
                            button(text(if selected { "Active" } else { "Use" }).size(10))
                                .padding([4, 9])
                                .style(move |t, s| pill_button_style(t, s, selected))
                                .on_press(Message::AiModelSelect(m.name.clone())),
                            button(text("Terminal").size(10))
                                .padding([4, 9])
                                .style(move |t, s| pill_button_style(t, s, loaded))
                                .on_press(Message::RunOllamaModel(m.name.clone())),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([7, 10])
                    .style(bento_card_style),
                );
            }
        }

        let active_name = self
            .ai_selected_model
            .as_deref()
            .unwrap_or("auto Qwen model");
        let chat_placeholder = format!("Ask {active_name} anything...");
        let chat_row = row![
            text_input(&chat_placeholder, &self.ai_chat_input)
                .on_input(Message::AiPromptChanged)
                .on_submit(Message::AiPromptSubmit)
                .style(glass_input_style)
                .padding([7, 10])
                .size(11),
            button(text(if self.ai_chat_busy { "..." } else { "Send" }).size(11))
                .padding([7, 12])
                .style(|t, s| pill_button_style(t, s, true))
                .on_press(Message::AiPromptSubmit),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut body = column![
            slim_scrollable(models).height(Length::Fixed(130.0)),
            chat_row,
        ]
        .spacing(8)
        .height(Length::Fill);

        if !self.ai_chat_answer.is_empty() {
            body = body.push(
                container(
                    column![
                        slim_scrollable(
                            text(&self.ai_chat_answer).size(11).color(TEXT_PRIMARY)
                        )
                        .height(Length::Fill),
                        row![
                            horizontal_space(),
                            button(text("Copy").size(10))
                                .padding([3, 9])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::CopyClip(self.ai_chat_answer.clone())),
                        ],
                    ]
                    .spacing(6),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(9)
                .style(bento_card_style),
            );
        }

        column![
            self.header_bar(
                "AI & Ollama Radar",
                if self.loading {
                    "Checking status...".into()
                } else if self.ai_radar.ollama_online {
                    "Ollama ONLINE".into()
                } else {
                    "Ollama standby".into()
                },
            ),
            row![
                badge("Anthropic", self.ai_radar.anthropic_key),
                badge("Gemini", self.ai_radar.gemini_key),
                badge("OpenAI", self.ai_radar.openai_key),
                horizontal_space(),
                button(text("Open Agent Studio").size(10))
                    .padding([4, 10])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::LaunchApp(
                        "/usr/local/bin/vetra-ai-studio".into(),
                        vec![],
                    )),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            body,
            row![
                button(container(text("Pull Qwen 1.5B").size(10)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([6, 6])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::PullOllamaModel("qwen2.5-coder:1.5b".into())),
                button(container(text("Pull Qwen 3B").size(10)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([6, 6])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::PullOllamaModel("qwen2.5-coder:3b".into())),
                button(container(text("Pull Qwen 7B").size(10)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([6, 6])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::PullOllamaModel("qwen2.5-coder:7b".into())),
            ]
            .spacing(6),
        ]
        .spacing(8)
        .into()
    }

    fn view_clip(&self) -> Element<'_, Message> {
        let (clear_label, clear_msg) = self.guarded(
            "clear-clipboard",
            "Clear History",
            "Press again to delete everything that is not pinned.",
            Message::ClearClipboard,
        );
        let mut list = column![].spacing(6);
        if self.loading {
            list = list.push(
                container(text("Loading clipboard history...").size(11).color(TEXT_SECONDARY))
                    .padding(12)
                    .width(Length::Fill)
                    .style(bento_card_style),
            );
        } else if self.clipboard_history.is_empty() {
            list = list.push(
                container(
                    text("Copy any code snippet or stack trace — it appears here automatically (Win+V).")
                        .size(11)
                        .color(TEXT_MUTED),
                )
                .padding(12)
                .width(Length::Fill)
                .style(bento_card_style),
            );
        } else {
            for item in &self.clipboard_history {
                let pinned = item.pinned;
                let mut actions = row![
                    button(text("Copy").size(10))
                        .padding([4, 9])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::CopyEntry(item.clone())),
                    button(text(if pinned { "Pinned" } else { "Pin" }).size(10))
                        .padding([4, 9])
                        .style(move |t, s| pill_button_style(t, s, pinned))
                        .on_press(Message::PinClip(item.clone(), !pinned)),
                    button(text("×").size(10))
                        .padding([4, 7])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::DeleteClip(item.clone())),
                ]
                .spacing(5);
                if item.looks_like_error {
                    actions = actions.push(
                        button(text("Explain").size(10))
                            .padding([4, 9])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::ExplainClip(item.text.clone())),
                    );
                }
                list = list.push(
                    container(
                        row![
                            row![text(&item.preview).size(11)]
                                .push_maybe(item.image_path().map(|p| image(p).height(Length::Fixed(54.0))))
                                .spacing(8)
                                .align_y(Alignment::Center)
                                .width(Length::Fill),
                            actions,
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([7, 10])
                    .style(bento_card_style),
                );
            }
        }

        column![
            self.header_bar(
                "Clipboard Vault",
                format!("{} saved · Win+V", self.clipboard_history.len()),
            ),
            slim_scrollable(list).height(Length::Fill),
            row![
                horizontal_space(),
                button(text(clear_label).size(10))
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press_maybe((!self.clipboard_history.is_empty()).then_some(clear_msg)),
            ],
        ]
        .spacing(10)
        .into()
    }

    fn view_quick_settings(&self) -> Element<'_, Message> {
        // 1. Direct-Manipulation Sound & Display Sliders
        let sliders_card = container(
            column![
                row![
                    text("Sound").size(11).color(TEXT_SECONDARY),
                    horizontal_space(),
                    text(if self.sys_controls.muted {
                        "Muted".into()
                    } else {
                        format!("{}%", self.sys_controls.volume_percent)
                    })
                    .size(11)
                    .color(ACCENT_SKY),
                    button(text(if self.sys_controls.muted { "Unmute" } else { "Mute" }).size(10))
                        .padding([2, 7])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::ToggleMute),
                    button(text("Mixer").size(10))
                        .padding([2, 7])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp("pavucontrol".into(), vec![])),
                    button(text("Devices").size(10))
                        .padding([2, 7])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::SwitchPanelMode("settings:sound".into())),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                slider(
                    0..=150,
                    self.sys_controls.volume_percent,
                    Message::VolumeSlide
                )
                .style(glass_slider_style)
                .width(Length::Fill),
                row![
                    text("Display").size(11).color(TEXT_SECONDARY),
                    horizontal_space(),
                    text(format!("{}%", self.sys_controls.brightness_percent))
                        .size(11)
                        .color(ACCENT_SKY),
                ]
                .align_y(Alignment::Center),
                slider(
                    5..=100,
                    self.sys_controls.brightness_percent.max(5),
                    Message::BrightnessSlide
                )
                .style(glass_slider_style)
                .width(Length::Fill),
            ]
            .spacing(5),
        )
        .width(Length::Fill)
        .padding(9)
        .style(bento_card_style);

        // 2. 4-Pill Quick Toggles (Night Light, DND, Focus 25m, Lock)
        let nl = self.sys_controls.night_light;
        let dnd = self.sys_controls.dnd;
        let focus_on = self.sys_controls.focus_remaining.is_some();
        let focus_lbl = self
            .sys_controls
            .focus_remaining
            .as_deref()
            .unwrap_or("Focus");

        let quick_toggles = row![
            button(container(text("Night").size(10)).center_x(Length::Fill))
                .width(Length::FillPortion(1))
                .padding([6, 4])
                .style(move |t, s| pill_button_style(t, s, nl))
                .on_press(Message::ToggleNightLight),
            button(container(text("DND").size(10)).center_x(Length::Fill))
                .width(Length::FillPortion(1))
                .padding([6, 4])
                .style(move |t, s| pill_button_style(t, s, dnd))
                .on_press(Message::ToggleDnd),
            button(container(text(focus_lbl).size(10)).center_x(Length::Fill))
                .width(Length::FillPortion(1))
                .padding([6, 4])
                .style(move |t, s| pill_button_style(t, s, focus_on))
                .on_press(Message::ToggleFocus),
            button(container(text("Lock").size(10)).center_x(Length::Fill))
                .width(Length::FillPortion(1))
                .padding([6, 4])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::LockScreen),
        ]
        .spacing(6);

        // 3. 3-Way Power Profile Segmented Bar
        let prof = self.sys_controls.power_profile.as_str();
        let power_bar = container(
            row![
                button(container(text("Saver").size(10)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([4, 4])
                    .style(move |t, s| segmented_item_style(t, s, prof == "power-saver"))
                    .on_press(Message::SetPowerProfile("power-saver".into())),
                button(container(text("Balanced").size(10)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([4, 4])
                    .style(move |t, s| segmented_item_style(t, s, prof == "balanced"))
                    .on_press(Message::SetPowerProfile("balanced".into())),
                button(container(text("Perf").size(10)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([4, 4])
                    .style(move |t, s| segmented_item_style(t, s, prof == "performance"))
                    .on_press(Message::SetPowerProfile("performance".into())),
            ]
            .spacing(3),
        )
        .width(Length::Fill)
        .padding(3)
        .style(segmented_tray_style);

        // 4. Wallpaper + Bluetooth Row
        let is_obs = self.active_wallpaper == "obsidian";
        let is_aur = self.active_wallpaper == "aurora";
        let appearance_row = row![
            container(
                row![
                    button(container(text("Obsidian").size(10)).center_x(Length::Fill))
                        .width(Length::FillPortion(1))
                        .padding([4, 6])
                        .style(move |t, s| segmented_item_style(t, s, is_obs))
                        .on_press(Message::SwitchWallpaper("obsidian".into())),
                    button(container(text("Aurora").size(10)).center_x(Length::Fill))
                        .width(Length::FillPortion(1))
                        .padding([4, 6])
                        .style(move |t, s| segmented_item_style(t, s, is_aur))
                        .on_press(Message::SwitchWallpaper("aurora".into())),
                ]
                .spacing(3),
            )
            .width(Length::FillPortion(3))
            .padding(3)
            .style(segmented_tray_style),
            button(container(text("Bluetooth").size(10)).center_x(Length::Fill))
                .width(Length::FillPortion(2))
                .padding([7, 8])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::LaunchApp("blueman-manager".into(), vec![])),
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        // 5. Wi-Fi Card with Inline Password Prompt
        let mut wifi_col = column![].spacing(4);
        if let Some(ssid) = &self.wifi_prompt_ssid {
            wifi_col = wifi_col.push(
                column![
                    text(format!("Password for {ssid}:")).size(11).color(ACCENT_SKY),
                    text_input("Enter Wi-Fi password...", &self.wifi_password)
                        .secure(true)
                        .on_input(Message::WifiPassChanged)
                        .on_submit(Message::SubmitWifiConnect)
                        .style(glass_input_style)
                        .padding([6, 9])
                        .size(11),
                    row![
                        button(container(text("Connect").size(10)).center_x(Length::Fill))
                            .width(Length::FillPortion(2))
                            .padding([5, 8])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::SubmitWifiConnect),
                        button(container(text("Cancel").size(10)).center_x(Length::Fill))
                            .width(Length::FillPortion(1))
                            .padding([5, 8])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::CancelWifiPass),
                    ]
                    .spacing(6),
                ]
                .spacing(6),
            );
        } else if self.loading {
            wifi_col = wifi_col.push(text("Loading Wi-Fi...").size(11).color(TEXT_SECONDARY));
        } else if self.sys_controls.networks.is_empty() {
            wifi_col = wifi_col.push(
                text("No cached Wi-Fi networks — click Scan")
                    .size(11)
                    .color(TEXT_MUTED),
            );
        } else {
            for net in &self.sys_controls.networks {
                let active = net.active;
                let locked = !net.security.trim().is_empty() && net.security.trim() != "--";
                wifi_col = wifi_col.push(
                    button(
                        row![
                            container(Space::with_width(6))
                                .width(Length::Fixed(6.0))
                                .height(Length::Fixed(6.0))
                                .style(move |_| container::Style {
                                    background: Some(iced::Background::Color(if active {
                                        ACCENT_EMERALD
                                    } else {
                                        TEXT_MUTED
                                    })),
                                    border: iced::Border {
                                        radius: 999.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                            text(shorten(&net.ssid, 20)).size(11),
                            horizontal_space(),
                            text(if locked { "WPA" } else { "Open" })
                                .size(9)
                                .color(if active {
                                    Color::from_rgba(0.05, 0.05, 0.07, 0.72)
                                } else {
                                    TEXT_MUTED
                                }),
                            text(&net.signal).size(10).color(if active {
                                Color::from_rgba(0.05, 0.05, 0.07, 0.85)
                            } else {
                                TEXT_MUTED
                            }),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([4, 8])
                    .style(move |t, s| pill_button_style(t, s, active))
                    .on_press(Message::SelectWifi(net.ssid.clone(), net.security.clone())),
                );
            }
        }

        let wifi_card = container(
            column![
                row![
                    text(format!(
                        "Wi-Fi · {}",
                        self.sys_controls
                            .active_wifi
                            .as_deref()
                            .unwrap_or("Disconnected")
                    ))
                    .size(11)
                    .color(ACCENT_SKY),
                    horizontal_space(),
                    button(text("Scan").size(10))
                        .padding([2, 7])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::RescanWifi),
                    button(text("Adv").size(10))
                        .padding([2, 7])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp("nm-connection-editor".into(), vec![])),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
                slim_scrollable(wifi_col).height(Length::Fixed(86.0)),
            ]
            .spacing(5),
        )
        .width(Length::Fill)
        .padding(9)
        .style(bento_card_style);

        // 6. Scrollable middle cards (so Now Playing or Wi-Fi password prompt NEVER clips the bottom footer!)
        let mut body_col = column![
            sliders_card,
            quick_toggles,
            power_bar,
            appearance_row,
            wifi_card,
        ]
        .spacing(7);

        if let Some(np) = &self.sys_controls.now_playing {
            body_col = body_col.push(
                container(
                    row![
                        column![
                            text(shorten(&np.title, 22)).size(11).color(ACCENT_VIOLET),
                            text(shorten(&np.artist, 22)).size(9).color(TEXT_MUTED),
                        ]
                        .width(Length::Fill),
                        button(text("Prev").size(10))
                            .padding([3, 7])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::MediaAction("previous".into())),
                        button(text(if np.playing { "Pause" } else { "Play" }).size(10))
                            .padding([3, 8])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::MediaAction("play-pause".into())),
                        button(text("Next").size(10))
                            .padding([3, 7])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::MediaAction("next".into())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 9])
                .style(bento_card_style),
            );
        }

        // 7. Hardware & Battery Strip
        let bat_prefix = if let Some(b) = &self.sys_controls.battery {
            format!("{}{}% · ", if b.charging { "+" } else { "" }, b.percent)
        } else {
            String::new()
        };
        let gpu_line = if let Some(gpu) = &self.snapshot.gpu {
            format!("{} · {}°C", shorten(&gpu.name, 18), gpu.temp_c)
        } else {
            vibe_core::telemetry::graphics_maker().into()
        };

        body_col = body_col.push(
            container(
                row![
                    column![
                        text(format!(
                            "{bat_prefix}RAM {:.1}/{:.1}G · CPU {:.0}%",
                            self.snapshot.used_ram_mb as f32 / 1024.0,
                            self.snapshot.total_ram_mb as f32 / 1024.0,
                            self.snapshot.cpu_percent
                        ))
                        .size(11),
                        text(gpu_line).size(10).color(ACCENT_EMERALD),
                    ]
                    .spacing(1),
                    horizontal_space(),
                    button(text("Monitor").size(10))
                        .padding([4, 8])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::LaunchApp(
                            "alacritty".into(),
                            vec!["-e".into(), "btm".into()],
                        )),
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 9])
            .style(bento_card_style),
        );

        let mut main_col = column![
            self.header_bar("Control Center", vibe_core::os_label()),
            slim_scrollable(body_col).height(Length::Fill),
        ]
        .spacing(7);

        // 8. Footer
        let upd_txt = if self.update_status.has_any_update() {
            "Update ●"
        } else {
            "Updates"
        };
        let (reboot_label, reboot_msg) = self.guarded(
            "reboot",
            "Reboot",
            "Unsaved work will be lost. Press again to reboot.",
            Message::SystemPower("reboot".into()),
        );
        let (off_label, off_msg) = self.guarded(
            "poweroff",
            "Power",
            "Unsaved work will be lost. Press again to power off.",
            Message::SystemPower("poweroff".into()),
        );
        main_col = main_col.push(
            row![
                button(text("Settings").size(10))
                    .padding([5, 10])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::SwitchPanelMode("settings".into())),
                button(text(upd_txt).size(10).color(if self.update_status.has_any_update() {
                    Color::from_rgb(0.05, 0.05, 0.07)
                } else {
                    ACCENT_SKY
                }))
                .padding([5, 9])
                .style(|t, s| pill_button_style(t, s, self.update_status.has_any_update()))
                .on_press(Message::SwitchPanelMode("update".into())),
                horizontal_space(),
                button(text(reboot_label).size(10))
                    .padding([5, 8])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(reboot_msg),
                button(text(off_label).size(10))
                    .padding([5, 8])
                    .style(danger_close_style)
                    .on_press(off_msg),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        );

        main_col.into()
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
