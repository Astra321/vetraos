mod icons;
mod theme;
mod toplevels;

use chrono::Local;
use iced::widget::{
    button, column, container, image, mouse_area, row, text, tooltip, Space,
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
use theme::{
    dock_icon_style, ghost_pill_style, glass_island_style, transparent_app_style, ACCENT_AMBER,
    ACCENT_EMERALD, ACCENT_SKY, ACCENT_VIOLET, TEXT_MUTED, TEXT_SECONDARY,
};
use toplevels::{window_matches_pinned, ToplevelTracker, WindowInfo};
use vibe_core::ai_monitor::{sample_ai_radar, AiRadarSnapshot};
use vibe_core::apps::{default_apps, AppEntry};
use vibe_core::clipboard::ClipRecorder;
use vibe_core::notices::unread_count;
use vibe_core::runtime::runtime_path;
use vibe_core::ports::{scan_dev_ports, ActivePort};
use vibe_core::system_controls::{read_battery_status, read_focus_remaining, BatteryInfo};
use vibe_core::telemetry::{SystemSnapshot, TelemetryMonitor};


/// VetraOS — Slim native Wayland wlr-layer-shell Smooth taskbar.
/// - Pure transparent vector Koda prism emblem + real full-color app icons
/// - Left-Click app icon: Focus / Unminimize / Minimize (or Launch if closed)
/// - Right-Click app icon: Cursor-anchored context menu (New Window / Focus / Minimize / Close)
/// - Live Battery %, Focus Mode countdown, Snip & OCR trigger, Port Radar, AI Radar, Control Center
/// - Zero blocking I/O on the UI thread
fn main() -> Result<(), iced_layershell::Error> {
    vibe_core::diagnostics::install_panic_hook("koda-bar");
    KodaBar::run(Settings {
        layer_settings: LayerShellSettings {
            size: Some((0, 50)),
            exclusive_zone: 58,
            anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
            margin: (0, 14, 7, 14),
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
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
                            "Vetra J.A.R.V.I.S. · Voice Assistant".into(),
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
        // 1. Unified Floating Obsidian Glass Dock (Start + Apps + Compact Tools — macOS / Linear cohesion)
        let start_active = matches!(self.active_panel.as_deref(), Some("start" | "winx"));
        let start_icon: Element<'_, Message> = if let Some(handle) = self.icons.get("koda") {
            image(handle)
                .width(Length::Fixed(25.0))
                .height(Length::Fixed(25.0))
                .into()
        } else {
            text("V").size(17).color(Color::WHITE).into()
        };

        let left_btn = mouse_area(
            button(start_icon)
                .padding([6, 9])
                .style(move |t, s| dock_icon_style(t, s, start_active, false))
                .on_press(Message::TogglePanel("start".into())),
        )
        .on_right_press(Message::TogglePanel("winx".into()));

        let v_sep = || {
            container(Space::with_width(1))
                .height(Length::Fixed(22.0))
                .style(|_| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(
                        1.0, 1.0, 1.0, 0.12,
                    ))),
                    ..Default::default()
                })
        };

        let mut dock_row = row![left_btn, Space::with_width(2), v_sep(), Space::with_width(2)]
            .spacing(3)
            .align_y(Alignment::Center);
        for app in &self.pinned_apps {
            let matching: Vec<&WindowInfo> = self
                .windows
                .iter()
                .filter(|w| window_matches_pinned(&app.id, w))
                .collect();
            let focused = matching.iter().any(|w| w.activated && !w.minimized);
            let open = !matching.is_empty() || self.is_proc_running(app);

            let icon_el: Element<'_, Message> = if let Some(handle) = self.icons.for_app(app) {
                image(handle)
                    .width(Length::Fixed(24.0))
                    .height(Length::Fixed(24.0))
                    .into()
            } else {
                text(&app.icon_badge).size(11).color(TEXT_SECONDARY).into()
            };

            let (ind_str, ind_col) = if focused {
                ("━━", Color::from_rgb(0.96, 0.96, 0.98))
            } else if open {
                ("•", Color::from_rgba(1.0, 1.0, 1.0, 0.55))
            } else {
                ("•", Color::TRANSPARENT)
            };

            let btn = mouse_area(
                button(
                    column![icon_el, text(ind_str).size(5).color(ind_col)]
                        .align_x(Alignment::Center)
                        .spacing(1),
                )
                .padding([4, 9])
                .style(move |t, s| dock_icon_style(t, s, focused, open))
                .on_press(Message::ClickPinnedApp(app.id.clone())),
            )
            .on_right_press(Message::RightClickPinnedApp(app.id.clone()));

            let tip = tooltip(
                btn,
                container(text(&app.name).size(11))
                    .padding([5, 9])
                    .style(glass_island_style),
                tooltip::Position::Top,
            )
            .gap(8);

            dock_row = dock_row.push(tip);
        }

        let dynamic_windows: Vec<&WindowInfo> = self
            .windows
            .iter()
            .filter(|w| {
                !self
                    .pinned_apps
                    .iter()
                    .any(|p| window_matches_pinned(&p.id, w))
            })
            .take(5)
            .collect();

        if !dynamic_windows.is_empty() {
            dock_row = dock_row.push(v_sep());
            for win in dynamic_windows {
                let focused = win.activated && !win.minimized;
                let (ind_str, ind_col) = if focused {
                    ("━━", Color::from_rgb(0.96, 0.96, 0.98))
                } else {
                    ("•", Color::from_rgba(1.0, 1.0, 1.0, 0.50))
                };
                let icon_el: Element<'_, Message> =
                    if let Some(handle) = self.icons.for_window(&win.app_id, &win.title) {
                        image(handle)
                            .width(Length::Fixed(23.0))
                            .height(Length::Fixed(23.0))
                            .into()
                    } else {
                        text("◻").size(15).color(TEXT_SECONDARY).into()
                    };
                let label = if !win.title.is_empty() {
                    shorten(&win.title, 22)
                } else {
                    shorten(&win.app_id, 22)
                };
                let btn = mouse_area(
                    button(
                        column![icon_el, text(ind_str).size(5).color(ind_col)]
                            .align_x(Alignment::Center)
                            .spacing(1),
                    )
                    .padding([4, 8])
                    .style(move |t, s| dock_icon_style(t, s, focused, true))
                    .on_press(Message::ClickDynamicWindow(win.id)),
                )
                .on_right_press(Message::RightClickDynamicWindow(win.id, label.clone()));

                let tip = tooltip(
                    btn,
                    container(text(label).size(11))
                        .padding([5, 9])
                        .style(glass_island_style),
                    tooltip::Position::Top,
                )
                .gap(8);

                dock_row = dock_row.push(tip);
            }
        }

        // Compact Tools seamlessly joined inside the floating dock (quiet monochrome text + 6px status dots)
        let hub_active = self.active_panel.as_deref() == Some("hub");
        let ports_active = self.active_panel.as_deref() == Some("ports");
        let ai_active = self.active_panel.as_deref() == Some("ai");
        let clip_active = self.active_panel.as_deref() == Some("clip");

        let port_label = if let Some(first) = self.active_ports.first() {
            if self.active_ports.len() == 1 {
                format!(":{}", first.port)
            } else {
                format!(":{} +{}", first.port, self.active_ports.len() - 1)
            }
        } else {
            "Ports".into()
        };
        let port_color = if self.active_ports.is_empty() {
            TEXT_SECONDARY
        } else {
            ACCENT_EMERALD
        };
        let ai_dot = if self.ai_radar.ollama_online {
            ACCENT_EMERALD
        } else {
            TEXT_MUTED
        };

        dock_row = dock_row
            .push(Space::with_width(2))
            .push(v_sep())
            .push(Space::with_width(2))
            .push(
                button(text("Hub").size(11).color(TEXT_SECONDARY))
                    .padding([7, 9])
                    .style(move |t, s| ghost_pill_style(t, s, hub_active))
                    .on_press(Message::TogglePanel("hub".into())),
            )
            .push(
                button(text(port_label).size(11).color(port_color))
                    .padding([7, 9])
                    .style(move |t, s| ghost_pill_style(t, s, ports_active))
                    .on_press(Message::TogglePanel("ports".into())),
            )
            .push(
                button(
                    row![
                        container(Space::with_width(5))
                            .width(Length::Fixed(5.0))
                            .height(Length::Fixed(5.0))
                            .style(move |_| container::Style {
                                background: Some(iced::Background::Color(ai_dot)),
                                border: iced::Border {
                                    radius: 999.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        text("AI").size(11).color(TEXT_SECONDARY),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([7, 9])
                .style(move |t, s| ghost_pill_style(t, s, ai_active))
                .on_press(Message::TogglePanel("ai".into())),
            )
            .push(
                tooltip(
                    button(
                        row![
                            container(Space::with_width(5))
                                .width(Length::Fixed(5.0))
                                .height(Length::Fixed(5.0))
                                .style(|_| container::Style {
                                    background: Some(iced::Background::Color(ACCENT_SKY)),
                                    border: iced::Border {
                                        radius: 999.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                            text("Jarvis").size(11).color(Color::from_rgb(0.95, 0.96, 0.98)),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .padding([7, 9])
                    .style(|t, s| ghost_pill_style(t, s, false))
                    .on_press(Message::LaunchJarvis),
                    container(text("J.A.R.V.I.S. Voice HUD (Win+J)").size(11))
                        .padding([5, 9])
                        .style(glass_island_style),
                    tooltip::Position::Top,
                )
                .gap(8),
            )
            .push(
                button(text("Clip").size(11).color(TEXT_SECONDARY))
                    .padding([7, 8])
                    .style(move |t, s| ghost_pill_style(t, s, clip_active))
                    .on_press(Message::TogglePanel("clip".into())),
            )
            .push(
                tooltip(
                    button(text("Snip").size(11).color(TEXT_SECONDARY))
                        .padding([7, 8])
                        .style(|t, s| ghost_pill_style(t, s, false))
                        .on_press(Message::TriggerSnip),
                    container(text("Snip & OCR (Win+Shift+S)").size(11))
                        .padding([5, 9])
                        .style(glass_island_style),
                    tooltip::Position::Top,
                )
                .gap(8),
            );

        let unified_dock = container(dock_row)
            .padding([3, 8])
            .style(glass_island_style);

        // 4. Right Control Island — Focus Timer + Battery % + RAM/GPU + Clock
        //    Left-click = Control Center | Right-click = Settings
        let qs_active = matches!(self.active_panel.as_deref(), Some("qs" | "settings"));
        let ntsync_dot = if self.snapshot.ntsync_ready {
            ACCENT_EMERALD
        } else {
            ACCENT_AMBER
        };
        let mem_str = if let Some(gpu) = &self.snapshot.gpu {
            format!(
                "{:.1}G · {}°",
                self.snapshot.used_ram_mb as f32 / 1024.0,
                gpu.temp_c
            )
        } else if self.snapshot.used_ram_mb > 0 {
            format!("{:.1}G", self.snapshot.used_ram_mb as f32 / 1024.0)
        } else {
            "Ready".into()
        };

        let mut right_items = row![].spacing(6).align_y(Alignment::Center);
        if let Some(rem) = &self.focus_remaining {
            right_items = right_items.push(
                text(format!("Focus {rem}"))
                    .size(11)
                    .color(ACCENT_VIOLET),
            );
        }
        right_items = right_items.push(
            container(Space::with_width(6))
                .width(Length::Fixed(6.0))
                .height(Length::Fixed(6.0))
                .style(move |_| container::Style {
                    background: Some(iced::Background::Color(ntsync_dot)),
                    border: iced::Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
        right_items = right_items.push(text(mem_str).size(11).color(TEXT_SECONDARY));
        if let Some(bat) = &self.battery {
            let bat_col = if bat.charging {
                ACCENT_EMERALD
            } else if bat.percent <= 20 {
                Color::from_rgb(0.96, 0.34, 0.36)
            } else {
                TEXT_SECONDARY
            };
            let prefix = if bat.charging { "+" } else { "" };
            right_items = right_items.push(
                text(format!("{prefix}{}%", bat.percent))
                    .size(11)
                    .color(bat_col),
            );
        }
        // The clock opens notifications and the calendar
        let notices_active = self.active_panel.as_deref() == Some("notices");
        let mut clock = row![
            text(&self.clock_str).size(12),
            text(&self.date_str).size(10).color(TEXT_MUTED),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if self.unread > 0 {
            clock = clock.push(text(format!("{} new", self.unread.min(99))).size(10).color(ACCENT_SKY));
        }
        let clock_btn = button(clock)
            .padding([7, 11])
            .style(move |t, s| ghost_pill_style(t, s, notices_active))
            .on_press(Message::TogglePanel("notices".into()));

        let right_btn = mouse_area(
            button(right_items)
                .padding([7, 11])
                .style(move |t, s| ghost_pill_style(t, s, qs_active))
                .on_press(Message::TogglePanel("qs".into())),
        )
        .on_right_press(Message::TogglePanel("settings".into()));

        let right_island = container(row![right_btn, clock_btn].spacing(2)).padding([3, 4]).style(glass_island_style);

        container(
            row![
                Space::with_width(Length::FillPortion(1)),
                unified_dock,
                Space::with_width(Length::FillPortion(1)),
                right_island,
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_y(Length::Fill)
        .into()
    }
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
