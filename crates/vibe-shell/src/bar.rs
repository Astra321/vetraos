mod glyphs;
mod icons;
mod screens;
mod theme;
mod toplevels;
mod ui;

use chrono::Local;
use iced::widget::{
    button, column, container, image, mouse_area, row, text, tooltip, MouseArea, Space,
};
use iced::{event, mouse, Alignment, Color, Element, Event, Length, Subscription, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::{to_layer_message, Appearance, Application};
use icons::IconBank;
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use theme::*;
use ui::glyphs as g;
use toplevels::{window_matches_pinned, ToplevelTracker, WindowInfo};
use vibe_core::ai_monitor::{sample_ai_radar, AiRadarSnapshot};
use vibe_core::apps::{default_apps, AppEntry};
use vibe_core::clipboard::ClipRecorder;
use vibe_core::notices::unread_count;
use vibe_core::runtime::runtime_path;
use vibe_core::ports::{scan_dev_ports, ActivePort};
use vibe_core::system_controls::{read_battery_status, read_focus_remaining, BatteryInfo};
use vibe_core::telemetry::{SystemSnapshot, TelemetryMonitor};


/// The bar itself; above it the window goes on, invisible, so that the names of the icons fit.
const BAR_HEIGHT: u32 = 50;
const NAMES_HEIGHT: u32 = 40;
/// "Stopped on purpose": `koda-desktop-start` then starts the bar again and counts no crash.
const START_AGAIN: i32 = 143;

/// VetraOS — Slim native Wayland wlr-layer-shell Smooth taskbar.
/// - Pure transparent vector Koda prism emblem + real full-color app icons
/// - Left-Click app icon: Focus / Unminimize / Minimize (or Launch if closed)
/// - Right-Click app icon: Cursor-anchored context menu (New Window / Focus / Minimize / Close)
/// - Live Battery %, Focus Mode countdown, Snip & OCR trigger, Port Radar, AI Radar, Control Center
/// - Zero blocking I/O on the UI thread
fn main() -> Result<(), iced_layershell::Error> {
    vibe_core::diagnostics::install_panic_hook("koda-bar");
    screens::wait_for_screen_and_watch(|| {
        eprintln!("[koda-bar] A screen went away, starting again");
        std::process::exit(START_AGAIN);
    });
    KodaBar::run(Settings {
        layer_settings: LayerShellSettings {
            size: Some((0, NAMES_HEIGHT + BAR_HEIGHT)),
            exclusive_zone: 58,
            anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
            margin: (0, 14, 7, 14),
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
        fonts: fonts(),
        default_font: INTER,
        ..Default::default()
    })
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Tick,
    CursorMoved(f32),
    TogglePanel(String),
    TriggerSnip,
    LaunchJarvis,
    ClickPinnedApp(String),
    RightClickPinnedApp(String),
    ClickDynamicWindow(u64),
    RightClickDynamicWindow(u64, String),
}

#[derive(Clone, Default)]
struct BgTelemetry {
    snapshot: SystemSnapshot,
    active_ports: Vec<ActivePort>,
    ai_radar: AiRadarSnapshot,
    battery: Option<BatteryInfo>,
    focus_remaining: Option<String>,
    unread: usize,
}

struct KodaBar {
    icons: IconBank,
    pinned_apps: Vec<AppEntry>,
    tracker: ToplevelTracker,
    windows: Vec<WindowInfo>,
    bg: Arc<Mutex<BgTelemetry>>,
    snapshot: SystemSnapshot,
    active_ports: Vec<ActivePort>,
    ai_radar: AiRadarSnapshot,
    battery: Option<BatteryInfo>,
    focus_remaining: Option<String>,
    unread: usize,
    active_panel: Option<String>,
    cursor_x: f32,
    clock_str: String,
    date_str: String,
    last_published: String,
    /// How often the clickable part was still to be set
    region_left: u8,
}

/// Clicks above the bar go to the window that is seen there.
fn only_the_bar_takes_clicks() -> Task<Message> {
    use iced_layershell::actions::ActionCallback;
    Task::done(Message::SetInputRegion(ActionCallback::new(|region| {
        region.add(0, NAMES_HEIGHT as i32, i32::MAX / 2, BAR_HEIGHT as i32);
    })))
}

fn start_background_sampler(bg: Arc<Mutex<BgTelemetry>>) {
    thread::spawn(move || {
        let mut telemetry = TelemetryMonitor::new();
        let mut clipboard = ClipRecorder::default();
        let mut tick: u32 = 0;
        let mut warned: u8 = 100;

        loop {
            let snapshot = telemetry.sample();
            let active_ports = scan_dev_ports();
            let battery = read_battery_status();
            if let Some(b) = &battery {
                if let Some(level) = battery_warning(b.percent, b.charging, &mut warned) {
                    notify(
                        if level == 5 { "critical" } else { "normal" },
                        "Battery is low",
                        &format!("{}% left. Connect the charger.", b.percent),
                    );
                }
            }
            let focus_remaining = read_focus_remaining();
            clipboard.poll();
            let unread = (tick % 3 == 0).then(unread_count);
            let ai_radar = if tick % 3 == 0 {
                Some(sample_ai_radar())
            } else {
                None
            };

            if let Ok(mut guard) = bg.lock() {
                guard.snapshot = snapshot;
                guard.active_ports = active_ports;
                guard.battery = battery;
                guard.focus_remaining = focus_remaining;
                if let Some(n) = unread {
                    guard.unread = n;
                }
                if let Some(ai) = ai_radar {
                    guard.ai_radar = ai;
                }
            }

            tick = tick.wrapping_add(1);
            thread::sleep(Duration::from_secs(2));
        }
    });
}

fn read_running_panel_mode() -> Option<String> {
    let pid_str = fs::read_to_string(runtime_path("koda-panel.pid")).ok()?;
    let pid = pid_str.trim();
    if pid.is_empty() {
        return None;
    }
    if PathBuf::from(format!("/proc/{pid}")).exists() {
        fs::read_to_string(runtime_path("koda-panel.mode"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    } else {
        let _ = fs::remove_file(runtime_path("koda-panel.pid"));
        let _ = fs::remove_file(runtime_path("koda-panel.mode"));
        None
    }
}

fn kill_existing_panel() {
    if let Ok(pid_str) = fs::read_to_string(runtime_path("koda-panel.pid")) {
        let pid = pid_str.trim();
        if let Ok(pid_num) = pid.parse::<u32>() {
            let comm = fs::read_to_string(format!("/proc/{pid_num}/comm")).unwrap_or_default();
            if comm.trim().starts_with("koda-panel") {
                if let Ok(mut c) = Command::new("kill")
                    .args(["-TERM", pid])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    thread::spawn(move || { let _ = c.wait(); });
                }
            }
        }
    }
    let _ = fs::remove_file(runtime_path("koda-panel.pid"));
    let _ = fs::remove_file(runtime_path("koda-panel.mode"));
}

fn spawn_panel(mode: &str, anchor_x: Option<i32>) {
    let log_out = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(runtime_path("koda-panel.log"))
        .ok();
    let log_err = log_out.as_ref().and_then(|f| f.try_clone().ok());

    let mut cmd = Command::new("/usr/local/bin/koda-panel");
    cmd.arg(mode).stdin(Stdio::null());
    if let Some(ax) = anchor_x {
        cmd.env("KODA_ANCHOR_X", ax.to_string());
    }
    if let Some(out) = log_out {
        cmd.stdout(Stdio::from(out));
    } else {
        cmd.stdout(Stdio::null());
    }
    if let Some(err) = log_err {
        cmd.stderr(Stdio::from(err));
    } else {
        cmd.stderr(Stdio::null());
    }

    if let Ok(mut child) = cmd.spawn() {
        let _ = fs::write(runtime_path("koda-panel.pid"), child.id().to_string());
        let _ = fs::write(runtime_path("koda-panel.mode"), mode);
        thread::spawn(move || { let _ = child.wait(); });
    }
}

/// Writes the window list only when it changed (also when just a title changed).
fn publish_windows_for_spotlight(windows: &[WindowInfo], last: &mut String) {
    let mut lines = Vec::with_capacity(windows.len());
    for w in windows {
        let clean_title = w.title.replace('\t', " ").replace('\n', " ");
        let clean_app = w.app_id.replace('\t', " ").replace('\n', " ");
        lines.push(format!("{}\t{}\t{}", w.id, clean_app, clean_title));
    }
    let now = lines.join("\n");
    if now != *last && fs::write(runtime_path("koda-windows.json"), &now).is_ok() {
        *last = now;
    }
}

/// Starts a program and waits for it in the background, so it never stays behind as a zombie.
fn launch(cmd: &str, args: &[String]) -> bool {
    match Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(e) => {
            // The dock has no place for text, so the person learns it from a notification
            notify("critical", "Could not open the app", &format!("{cmd}: {e}"));
            false
        }
    }
}

fn notify(urgency: &str, title: &str, body: &str) {
    if let Ok(mut child) = Command::new("notify-send")
        .args(["-a", "VetraOS", "-u", urgency, title, body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// The level to warn about now (15, then 5), or `None`. `warned` is the last level warned about.
fn battery_warning(percent: u8, charging: bool, warned: &mut u8) -> Option<u8> {
    if charging || percent > 20 {
        *warned = 100;
        return None;
    }
    let level = match percent {
        0..=5 => 5,
        6..=15 => 15,
        _ => return None,
    };
    if level < *warned {
        *warned = level;
        return Some(level);
    }
    None
}

impl Application for KodaBar {
    type Executor = iced::executor::Default;
    type Message = Message;
    type Theme = Theme;
    type Flags = ();

    fn new(_flags: ()) -> (Self, Task<Message>) {
        let bg = Arc::new(Mutex::new(BgTelemetry::default()));
        start_background_sampler(Arc::clone(&bg));

        let tracker = ToplevelTracker::start();
        let pinned_apps: Vec<AppEntry> = default_apps().into_iter().filter(|a| a.pinned).collect();
        let now = Local::now();

        (
            Self {
                icons: IconBank::load(),
                pinned_apps,
                tracker,
                windows: Vec::new(),
                bg,
                snapshot: SystemSnapshot::default(),
                active_ports: Vec::new(),
                ai_radar: AiRadarSnapshot::default(),
                battery: read_battery_status(),
                focus_remaining: read_focus_remaining(),
                unread: 0,
                active_panel: None,
                cursor_x: 0.0,
                clock_str: now.format("%H:%M").to_string(),
                date_str: now.format("%b %d").to_string(),
                last_published: String::from("\0"),
                region_left: 5,
            },
            Task::none(),
        )
    }

    fn namespace(&self) -> String {
        String::from("koda-bar")
    }

    fn theme(&self) -> Theme {
        Theme::Dark
    }

    fn style(&self, theme: &Theme) -> Appearance {
        transparent_app_style(theme)
    }

    fn subscription(&self) -> Subscription<Message> {
        let ticks = iced::time::every(Duration::from_millis(200)).map(|_| Message::Tick);
        let pointer = event::listen_with(|ev, _status, _id| match ev {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                Some(Message::CursorMoved(position.x))
            }
            _ => None,
        });
        Subscription::batch([ticks, pointer])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                if let Ok(cmd) = fs::read_to_string(runtime_path("koda-win.cmd")) {
                    let _ = fs::remove_file(runtime_path("koda-win.cmd"));
                    let trimmed = cmd.trim();
                    if let Some(id_s) = trimmed.strip_prefix("focus:") {
                        if let Ok(id) = id_s.parse::<u64>() {
                            self.tracker.focus(id);
                        }
                    } else if let Some(id_s) = trimmed.strip_prefix("toggle:") {
                        if let Ok(id) = id_s.parse::<u64>() {
                            self.tracker.toggle_or_focus(id);
                        }
                    } else if let Some(id_s) = trimmed.strip_prefix("close:") {
                        if let Ok(id) = id_s.parse::<u64>() {
                            self.tracker.close(id);
                        }
                    }
                }

                self.windows = self.tracker.snapshot();
                publish_windows_for_spotlight(&self.windows, &mut self.last_published);
                self.active_panel = read_running_panel_mode();
                if let Ok(guard) = self.bg.lock() {
                    self.snapshot = guard.snapshot.clone();
                    self.active_ports = guard.active_ports.clone();
                    self.ai_radar = guard.ai_radar.clone();
                    self.battery = guard.battery.clone();
                    self.focus_remaining = guard.focus_remaining.clone();
                    self.unread = guard.unread;
                }
                let now = Local::now();
                self.clock_str = now.format("%H:%M").to_string();
                self.date_str = now.format("%b %d").to_string();
                // A few times: the first message may come before the window is there
                if self.region_left > 0 {
                    self.region_left -= 1;
                    return only_the_bar_takes_clicks();
                }
            }
            Message::CursorMoved(x) => {
                self.cursor_x = x;
            }
            Message::TogglePanel(mode) => {
                publish_windows_for_spotlight(&self.windows, &mut self.last_published);
                let current = read_running_panel_mode();
                kill_existing_panel();
                if current.as_deref() == Some(mode.as_str()) {
                    self.active_panel = None;
                } else {
                    let anchor_x = match mode.as_str() {
                        "ports" | "ai" | "clip" | "winx" if self.cursor_x > 1.0 => {
                            Some((14.0 + self.cursor_x).round() as i32)
                        }
                        _ => None,
                    };
                    spawn_panel(&mode, anchor_x);
                    self.active_panel = Some(mode);
                }
            }
            Message::TriggerSnip => {
                kill_existing_panel();
                self.active_panel = None;
                launch("/usr/local/bin/koda-snip", &[]);
            }
            Message::LaunchJarvis => {
                kill_existing_panel();
                self.active_panel = None;
                if !launch("/usr/local/bin/vetra-jarvis-hud", &[]) {
                    launch(
                        "alacritty",
                        &[
                            "--title".into(),
                            "Jarvis".into(),
                            "-e".into(),
                            "/usr/local/bin/vetra-jarvis".into(),
                        ],
                    );
                }
            }
            Message::ClickPinnedApp(app_id) => {
                self.windows = self.tracker.snapshot();
                let matching: Vec<&WindowInfo> = self
                    .windows
                    .iter()
                    .filter(|w| window_matches_pinned(&app_id, w))
                    .collect();

                if !matching.is_empty() {
                    kill_existing_panel();
                    self.active_panel = None;

                    if matching.len() == 1 {
                        self.tracker.toggle_or_focus(matching[0].id);
                    } else if let Some(min_win) = matching.iter().find(|w| w.minimized) {
                        self.tracker.focus(min_win.id);
                    } else if let Some(unfocused) = matching.iter().find(|w| !w.activated) {
                        self.tracker.focus(unfocused.id);
                    } else {
                        self.tracker.toggle_or_focus(matching[0].id);
                    }
                } else if let Some(app) = self.pinned_apps.iter().find(|a| a.id == app_id) {
                    kill_existing_panel();
                    self.active_panel = None;
                    launch(&app.command, &app.args);
                }
            }
            Message::RightClickPinnedApp(app_id) => {
                self.windows = self.tracker.snapshot();
                let win_id = self
                    .windows
                    .iter()
                    .find(|w| window_matches_pinned(&app_id, w))
                    .map(|w| w.id)
                    .unwrap_or(0);
                let mode = format!("ctx:{app_id}:{win_id}");
                let current = read_running_panel_mode();
                kill_existing_panel();
                if current.as_deref() == Some(mode.as_str()) {
                    self.active_panel = None;
                } else {
                    spawn_panel(&mode, Some((14.0 + self.cursor_x).round() as i32));
                    self.active_panel = Some(mode);
                }
            }
            Message::ClickDynamicWindow(win_id) => {
                kill_existing_panel();
                self.active_panel = None;
                self.tracker.toggle_or_focus(win_id);
            }
            Message::RightClickDynamicWindow(win_id, title) => {
                let safe_title = title.replace(':', " ");
                let mode = format!("ctx:dyn:{win_id}:{safe_title}");
                let current = read_running_panel_mode();
                kill_existing_panel();
                if current.as_deref() == Some(mode.as_str()) {
                    self.active_panel = None;
                } else {
                    spawn_panel(&mode, Some((14.0 + self.cursor_x).round() as i32));
                    self.active_panel = Some(mode);
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let open_panel = self.active_panel.as_deref().unwrap_or("");
        let start_picture: Element<'_, Message> = match self.icons.get("koda") {
            Some(handle) => image(handle).width(25).height(25).into(),
            None => ui::icon(g::GRID, 20.0).into(),
        };
        let start = mouse_area(
            button(container(start_picture).center(40))
                .padding(0)
                .style(move |t, s| dock_icon_style(t, s, matches!(open_panel, "start" | "winx")))
                .on_press(Message::TogglePanel("start".into())),
        )
        .on_right_press(Message::TogglePanel("winx".into()));

        let mut dock = row![tip(start, "Start".into()), divider()].spacing(3).align_y(Alignment::Center);
        for app in &self.pinned_apps {
            let mut windows = self.windows.iter().filter(|w| window_matches_pinned(&app.id, w)).peekable();
            let open = windows.peek().is_some() || self.is_proc_running(app);
            let focused = windows.any(|w| w.activated && !w.minimized);
            let picture = match self.icons.for_app(app) {
                Some(handle) => image(handle).width(25).height(25).into(),
                None => ui::icon(g::PACKAGE, 21.0).into(),
            };
            dock = dock.push(tip(
                program(picture, focused, open, Message::ClickPinnedApp(app.id.clone()))
                    .on_right_press(Message::RightClickPinnedApp(app.id.clone())),
                app.name.clone(),
            ));
        }

        let others: Vec<&WindowInfo> = self
            .windows
            .iter()
            .filter(|w| !self.pinned_apps.iter().any(|p| window_matches_pinned(&p.id, w)))
            .take(5)
            .collect();
        if !others.is_empty() {
            dock = dock.push(divider());
        }
        for w in others {
            let picture = match self.icons.for_window(&w.app_id, &w.title) {
                Some(handle) => image(handle).width(25).height(25).into(),
                None => ui::icon(g::WINDOW, 21.0).into(),
            };
            let name = shorten(if w.title.is_empty() { &w.app_id } else { &w.title }, 34);
            dock = dock.push(tip(
                program(picture, w.activated && !w.minimized, true, Message::ClickDynamicWindow(w.id))
                    .on_right_press(Message::RightClickDynamicWindow(w.id, name.clone())),
                name,
            ));
        }

        let servers = match self.active_ports.as_slice() {
            [] => "Servers: none running".to_string(),
            [one] => format!("Server running on port {}", one.port),
            many => format!("{} servers running", many.len()),
        };
        let ai = if self.ai_radar.ollama_online { "Local AI: running" } else { "Local AI: not running" };
        dock = dock
            .push(divider())
            .push(tool(g::GRID, false, open_panel == "hub", "Hub (Win+K)".into(), Message::TogglePanel("hub".into())))
            .push(tool(g::SERVER, !self.active_ports.is_empty(), open_panel == "ports", servers, Message::TogglePanel("ports".into())))
            .push(tool(g::SPARKLES, self.ai_radar.ollama_online, open_panel == "ai", ai.into(), Message::TogglePanel("ai".into())))
            .push(tool(g::MIC, false, false, "Jarvis (Win+J)".into(), Message::LaunchJarvis))
            .push(tool(g::CLIPBOARD, false, open_panel == "clip", "Clipboard (Win+V)".into(), Message::TogglePanel("clip".into())))
            .push(tool(g::CROP, false, false, "Screenshot (Win+Shift+S)".into(), Message::TriggerSnip));

        // ─── Right side: control center, then the clock with notifications ───
        let mut state = row![].spacing(9).align_y(Alignment::Center);
        if let Some(left) = &self.focus_remaining {
            state = state.push(
                row![ui::icon(g::CLOCK, 15.0).color(ACCENT), text(left).size(CAPTION).font(MEDIUM)]
                    .spacing(5)
                    .align_y(Alignment::Center),
            );
        }
        if let Some(b) = &self.battery {
            let color = if b.charging {
                SUCCESS
            } else if b.percent <= 20 {
                DANGER
            } else {
                TEXT_SECONDARY
            };
            state = state.push(
                row![
                    ui::icon(g::BATTERY, 17.0).color(color),
                    text(format!("{}%{}", b.percent, if b.charging { " +" } else { "" })).size(CAPTION).font(MEDIUM),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            );
        }
        state = state.push(ui::icon(g::SLIDERS, 17.0));
        let mut about = "Control center (Win+A)".to_string();
        if self.snapshot.used_ram_mb > 0 {
            about += &format!(" · Memory {:.1} GB", self.snapshot.used_ram_mb as f32 / 1024.0);
        }
        if let Some(gpu) = &self.snapshot.gpu {
            about += &format!(" · Graphics {} °C", gpu.temp_c);
        }
        let control = mouse_area(
            button(container(state).center_y(40))
                .padding([0, 12])
                .style(move |t, s| dock_icon_style(t, s, open_panel == "qs" || open_panel.starts_with("settings")))
                .on_press(Message::TogglePanel("qs".into())),
        )
        .on_right_press(Message::TogglePanel("settings".into()));

        let mut clock = row![
            text(&self.clock_str).size(BODY).font(SEMIBOLD).color(TEXT_PRIMARY),
            text(&self.date_str).size(CAPTION).color(TEXT_SECONDARY),
        ]
        .spacing(7)
        .align_y(Alignment::Center);
        if self.unread > 0 {
            clock = clock.push(
                row![ui::icon(g::BELL, 15.0).color(ACCENT), text(self.unread.min(99)).size(CAPTION).font(MEDIUM).color(TEXT_PRIMARY)]
                    .spacing(4)
                    .align_y(Alignment::Center),
            );
        }
        let clock = button(container(clock).center_y(40))
            .padding([0, 12])
            .style(move |t, s| dock_icon_style(t, s, open_panel == "notices"))
            .on_press(Message::TogglePanel("notices".into()));

        let island = |content| container(content).height(BAR_HEIGHT as f32).center_y(BAR_HEIGHT as f32).padding([0, 5]).style(glass_island_style);
        container(
            row![
                Space::with_width(Length::FillPortion(1)),
                island(dock),
                Space::with_width(Length::FillPortion(1)),
                island(row![tip(control, about), tip(clock, "Notifications and calendar (Win+N)".into())].spacing(2)),
            ]
            .align_y(Alignment::Center),
        )
        .height(Length::Fill)
        .align_y(Alignment::End)
        .into()
    }
}

fn divider<'a>() -> Element<'a, Message> {
    container(iced::widget::vertical_rule(1).style(hairline_style)).height(24).padding([0, 4]).into()
}

fn tip<'a>(what: impl Into<Element<'a, Message>>, name: String) -> Element<'a, Message> {
    tooltip(what, container(text(name).size(CAPTION)).padding([5, 9]).style(tooltip_style), tooltip::Position::Top)
        .gap(8)
        .into()
}

/// A program: a line under it when it has the focus, a dot when it is open.
fn program<'a>(picture: Element<'a, Message>, focused: bool, open: bool, act: Message) -> MouseArea<'a, Message> {
    let mark = container(Space::new(if focused { 16 } else { 4 }, 3)).style(move |_| container::Style {
        background: Some(if focused { ACCENT } else if open { TEXT_MUTED } else { Color::TRANSPARENT }.into()),
        border: iced::Border { radius: 2.0.into(), ..Default::default() },
        ..Default::default()
    });
    mouse_area(
        button(
            container(column![Space::with_height(3), picture, mark].spacing(3).align_x(Alignment::Center)).center(40),
        )
        .padding(0)
        .style(move |t, s| dock_icon_style(t, s, focused))
        .on_press(act),
    )
}

/// A tool of the shell. The dot says that something is running behind it.
fn tool<'a>(glyph: char, running: bool, open: bool, name: String, act: Message) -> Element<'a, Message> {
    let dot = running.then(|| container(ui::dot(SUCCESS)).align_right(Length::Fill).padding([5, 5]));
    tip(
        button(
            iced::widget::stack![container(ui::icon(glyph, 19.0)).center(Length::Fill)].push_maybe(dot).width(36).height(40),
        )
        .padding(0)
        .style(move |t, s| dock_icon_style(t, s, open))
        .on_press(act),
        name,
    )
}

impl KodaBar {
    fn is_proc_running(&self, app: &AppEntry) -> bool {
        self.snapshot.running_procs.iter().any(|p| match app.id.as_str() {
            "chromium" => p.contains("chrom"),
            "antigravity" => p.contains("antigravity"),
            "ai-studio" => p == "vetra-ai-studio",
            "claude-desktop" => p == "claude-desktop",
            "vscode" => p == "code" || p == "code-oss",
            "zed" => p == "zed" || p == "zed-editor",
            "files" => p == "vetra-files" || p == "thunar" || p == "cosmic-files",
            "terminal" => p == "alacritty",
            _ => false,
        })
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

#[cfg(test)]
mod tests {
    use super::battery_warning;

    #[test]
    fn battery_warns_once_per_level_and_again_after_charging() {
        let mut w = 100;
        let mut run = |p, c| battery_warning(p, c, &mut w);
        assert_eq!(run(30, false), None);
        assert_eq!(run(16, false), None);
        assert_eq!(run(15, false), Some(15));
        assert_eq!(run(14, false), None);
        assert_eq!(run(5, false), Some(5));
        assert_eq!(run(4, false), None);
        assert_eq!(run(4, true), None);
        assert_eq!(run(4, false), Some(5));
    }
}
