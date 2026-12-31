//! The Settings window: its frame and the pages about this computer. Pages about the desktop
//! itself (sound, keyboard, time and programs) are in panel_desktop.rs.

use super::shell::terminal;
use super::*;
use iced::widget::column;
use ui::glyphs as g;
use ui::Pick;

impl SettingsTab {
    fn name(self) -> &'static str {
        match self {
            SettingsTab::Network => "Network",
            SettingsTab::Display => "Display",
            SettingsTab::Sound => "Sound",
            SettingsTab::Input => "Keyboard and mouse",
            SettingsTab::Power => "Power",
            SettingsTab::Region => "Time and programs",
            SettingsTab::Shortcuts => "Shortcuts",
            SettingsTab::WinBox => "Windows programs",
            SettingsTab::System => "System",
            SettingsTab::Update => "Updates",
        }
    }

    fn icon(self) -> char {
        match self {
            SettingsTab::Network => g::WIFI,
            SettingsTab::Display => g::DISPLAY,
            SettingsTab::Sound => g::VOLUME,
            SettingsTab::Input => g::KEYBOARD,
            SettingsTab::Power => g::BATTERY,
            SettingsTab::Region => g::GLOBE,
            SettingsTab::Shortcuts => g::KEY,
            SettingsTab::WinBox => g::WINDOWS,
            SettingsTab::System => g::CPU,
            SettingsTab::Update => g::DOWNLOAD,
        }
    }
}

const TAB_GROUPS: [(&str, &[SettingsTab]); 3] = [
    (
        "This computer",
        &[SettingsTab::Display, SettingsTab::Sound, SettingsTab::Input, SettingsTab::Network, SettingsTab::Power],
    ),
    ("Your desktop", &[SettingsTab::Region, SettingsTab::Shortcuts, SettingsTab::WinBox]),
    ("VetraOS", &[SettingsTab::Update, SettingsTab::System]),
];

/// Every shortcut of rc.xml that a person would look for, by what it is about.
const SHORTCUTS: [(&str, &[(&str, &str)]); 4] = [
    (
        "Open",
        &[
            ("Start menu and search", "Win + Space"),
            ("Files", "Win + E"),
            ("Terminal", "Win + T"),
            ("Settings", "Win + I"),
            ("Control center", "Win + A"),
            ("Notifications and calendar", "Win + N"),
            ("Clipboard", "Win + V"),
            ("Hub", "Win + K"),
        ],
    ),
    (
        "Windows and workspaces",
        &[
            ("Window to the left half", "Win + Left"),
            ("Window to the right half", "Win + Right"),
            ("Fill the screen", "Win + Up"),
            ("Minimize", "Win + Down"),
            ("Next window", "Alt + Tab"),
            ("Close the window", "Alt + F4"),
            ("Show the desktop", "Win + D"),
            ("Go to workspace 1 to 4", "Win + 1..4"),
            ("Take the window along to workspace 1 to 4", "Win + Shift + 1..4"),
        ],
    ),
    (
        "Assistants",
        &[
            ("Jarvis", "Win + J"),
            ("Jarvis, without touching anything", "Win + Shift + J"),
            ("AI Studio", "Win + Shift + A"),
            ("Explain the error in the clipboard", "Win + Shift + E"),
        ],
    ),
    (
        "Screen",
        &[
            ("Screenshot, with the text in it", "Win + Shift + S"),
            ("Record the screen", "Win + Shift + R"),
            ("Pick a color", "Win + Shift + C"),
            ("Change the keyboard language", "Alt + Shift"),
            ("Focus for 25 minutes", "Win + F12"),
            ("Lock", "Win + L"),
        ],
    ),
];

impl KodaPanel {
    pub fn view_settings(&self) -> Element<'_, Message> {
        let mut rail = column![container(ui::title("Settings")).padding(Padding { top: 6.0, bottom: 4.0, left: 10.0, right: 0.0 })]
            .spacing(1);
        for (name, tabs) in TAB_GROUPS {
            rail = rail.push(
                container(ui::section(name)).padding(Padding { top: 12.0, bottom: 4.0, left: 10.0, right: 0.0 }),
            );
            for tab in tabs {
                let news = *tab == SettingsTab::Update && self.update_status.has_any_update();
                rail = rail.push(ui::nav_with(
                    tab.icon(),
                    tab.name(),
                    self.settings_tab == *tab,
                    news.then(|| ui::dot(ACCENT)),
                    Message::SwitchSettingsTab(*tab),
                ));
            }
        }
        let rail = container(rail).width(Length::Fixed(216.0)).height(Length::Fill).padding(8).style(rail_style);

        let page = match self.settings_tab {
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
        row![
            rail,
            column![ui::panel_header(self.settings_tab.name(), self.state(String::new()), Message::Dismiss), ui::scroll(page)]
                .spacing(14)
                .width(Length::Fill),
        ]
        .spacing(20)
        .height(Length::Fill)
        .into()
    }

    fn view_settings_display(&self) -> Element<'_, Message> {
        let mut page = column![].spacing(20).push_maybe(self.view_display_question());
        if self.displays.is_empty() {
            page = page.push(ui::card(ui::hint(if self.loading { "Looking for displays..." } else { "No display was found." })));
        }
        for d in &self.displays {
            let modes = d.modes.iter().map(|m| Pick { id: m.clone(), name: short_mode(m) }).collect();
            let (output, old) = (d.name.clone(), d.current_mode.clone());
            let resolution = ui::select(modes, &d.current_mode, "Unknown", move |m| {
                Message::Desk(DeskMsg::TryDisplay { output: output.clone(), what: "mode", new: m.id, old: old.clone() })
            });
            let now = d.scale.parse::<f32>().ok();
            let size = ui::segmented([("100%", "1.0"), ("125%", "1.25"), ("150%", "1.5"), ("200%", "2.0")].map(|(name, value)| {
                let try_it = DeskMsg::TryDisplay {
                    output: d.name.clone(),
                    what: "scale",
                    new: value.into(),
                    old: d.scale.clone(),
                };
                (name, now == value.parse::<f32>().ok(), Message::Desk(try_it))
            }));
            page = page.push(ui::titled(
                format!("Display {}", d.name),
                vec![
                    ui::setting("Resolution", "You can go back if the picture is wrong.", resolution),
                    ui::setting("Size of text and windows", "", container(size).width(Length::Fixed(290.0))),
                ],
            ));
        }
        let picture = |name: &'static str, id: &'static str| (name, self.active_wallpaper == id, Message::SwitchWallpaper(id.into()));
        page.push(ui::titled(
            "Look",
            vec![
                ui::setting(
                    "Wallpaper",
                    "",
                    container(ui::segmented([picture("Obsidian", "obsidian"), picture("Aurora", "aurora")])).width(Length::Fixed(220.0)),
                ),
                ui::setting(
                    "Night light",
                    "Warmer colors, easier on the eyes in the evening.",
                    ui::switch(self.sys_controls.night_light, Message::ToggleNightLight),
                ),
            ],
        ))
        .into()
    }

    fn view_settings_network(&self) -> Element<'_, Message> {
        let c = &self.sys_controls;
        let (tail_about, tail_word, tail_command) = if c.tailscale_ready {
            ("Reach your own devices from anywhere. Installed.", "Sign in", "sudo tailscale up; read -r -p 'Press Enter...'")
        } else {
            (
                "Reach your own devices from anywhere, with Tailscale.",
                "Install",
                "curl -fsSL https://tailscale.com/install.sh | sh && sudo tailscale up; read -r -p 'Press Enter...'",
            )
        };
        column![
            self.view_wifi(),
            ui::titled(
                "Safety",
                vec![ui::setting(
                    "Firewall",
                    "Keeps other devices on the network away from your programs.",
                    if c.firewall_active { ui::status(SUCCESS, "On") } else { ui::status(WARNING, "Off") },
                )],
            ),
            ui::titled(
                "Your devices",
                vec![
                    ui::setting("Private network", tail_about, ui::secondary(tail_word).on_press(terminal(tail_command))),
                    ui::setting(
                        "Send screenshots to a phone",
                        "Opens a page that a phone on the same Wi-Fi can load.",
                        ui::secondary("Start").on_press(Message::LaunchApp(
                            "alacritty".into(),
                            vec!["-e".into(), "/usr/local/bin/koda-drop".into()],
                        )),
                    ),
                ],
            ),
        ]
        .spacing(20)
        .into()
    }

    fn view_settings_power(&self) -> Element<'_, Message> {
        let battery: Element<'_, Message> = match &self.sys_controls.battery {
            Some(b) => row![
                container(ui::meter(b.percent as f32 / 100.0, if b.percent <= 15 && !b.charging { WARNING } else { SUCCESS }))
                    .width(Length::Fixed(140.0)),
                ui::label(format!("{}%", b.percent)),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
            None => ui::hint("No battery").into(),
        };
        let about = match &self.sys_controls.battery {
            Some(b) if b.charging => "Charging",
            Some(_) => "In use",
            None => "This computer runs on mains power.",
        };
        column![
            ui::titled(
                "Energy",
                vec![
                    ui::setting("Battery", about, battery),
                    column![ui::setting("Power mode", "Fast uses more energy and makes the fans louder.", Space::with_width(0)), self.power_modes()]
                        .spacing(10)
                        .into(),
                ],
            ),
            ui::titled(
                "Screen",
                vec![
                    ui::setting(
                        "When nobody uses the computer",
                        "The screen gets darker after 15 minutes. After 20 it locks and switches off.",
                        ui::secondary("Switch off now").on_press(Message::ScreenOff),
                    ),
                    ui::setting(
                        "Lock",
                        "The computer always locks before it sleeps.",
                        ui::secondary("Lock now").on_press(Message::LockScreen),
                    ),
                ],
            ),
        ]
        .spacing(20)
        .into()
    }

    fn view_settings_shortcuts(&self) -> Element<'_, Message> {
        let mut page = column![].spacing(20);
        for (name, keys) in SHORTCUTS {
            let rows = keys.iter().map(|(what, combination)| ui::setting(*what, "", ui::keys(combination))).collect();
            page = page.push(ui::titled(name, rows));
        }
        page.into()
    }

    fn view_settings_winbox(&self) -> Element<'_, Message> {
        let list = Message::SwitchPanelMode("hub:winbox".into());
        column![
            ui::titled(
                "Programs",
                vec![
                    ui::setting("Your Windows programs", "Start .exe and .msi files and choose how they run.", ui::secondary("Open list").on_press(list)),
                    ui::setting(
                        "Parts that many programs need",
                        "Visual C++ and DirectX. Install them if a program does not start.",
                        ui::secondary("Install").on_press(Message::RunExeRuntimeSetup),
                    ),
                ],
            ),
            ui::titled(
                "Files",
                vec![
                    ui::setting(
                        "Drive C: of Windows",
                        "The Windows on this computer. Read only while its fast startup is on.",
                        ui::secondary("Open").on_press(Message::LaunchApp("/usr/local/bin/koda-winbridge".into(), vec!["open".into()])),
                    ),
                    ui::setting(
                        "Drive C: of VetraOS",
                        "Where Windows programs that you start here keep their files.",
                        ui::secondary("Open").on_press(Message::OpenCDrive),
                    ),
                ],
            ),
        ]
        .spacing(20)
        .into()
    }

    fn view_settings_system(&self) -> Element<'_, Message> {
        let used = self.snapshot.used_ram_mb as f32 / 1024.0;
        let total = self.snapshot.total_ram_mb as f32 / 1024.0;
        let about = ui::titled(
            "About",
            vec![
                ui::setting("Version", "", ui::body(vibe_core::os_label())),
                ui::setting(
                    "Memory",
                    self.zram.as_str(),
                    row![
                        container(ui::meter(if total > 0.0 { used / total } else { 0.0 }, ACCENT)).width(Length::Fixed(140.0)),
                        ui::body(format!("{used:.1} of {total:.0} GB")),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                ),
                ui::setting(
                    "Containers",
                    "Podman. The docker command works too.",
                    if self.sys_controls.podman_ready { ui::status(SUCCESS, "Ready") } else { ui::status(TEXT_MUTED, "Not installed") },
                ),
            ],
        );
        let care = ui::titled(
            "Care",
            vec![
                ui::setting(
                    "System check",
                    "Looks for problems and says how to solve them.",
                    ui::secondary("Run").on_press(terminal("vibe-doctor; read -p 'Press Enter...'")),
                ),
                ui::setting(
                    "First steps",
                    "The questions from the first start, once more.",
                    ui::secondary("Open").on_press(Message::LaunchApp("alacritty".into(), vec!["-e".into(), "vibe-wizard".into()])),
                ),
                ui::setting(
                    "Install on this computer",
                    "Puts VetraOS on its own part of the disk, next to Windows.",
                    row![
                        ui::ghost("Partitions").on_press(Message::LaunchApp("/usr/local/bin/vetra-gparted".into(), vec![])),
                        ui::secondary("Install").on_press(Message::LaunchApp("/usr/local/bin/vetra-install-gui".into(), vec![])),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                ),
            ],
        );
        column![about, care, self.view_error_reports()].spacing(20).into()
    }

    fn view_error_reports(&self) -> Element<'_, Message> {
        let (send, send_msg) = self.guarded(
            "send-report",
            "Send",
            "The report will be public on GitHub. Press again to send it.",
            Message::SendDiagnosticsNow,
        );
        let errors: Element<'_, Message> = if self.recent_errors.is_empty() {
            ui::setting("Errors", "", ui::status(SUCCESS, "None"))
        } else {
            let mut list = column![ui::setting(
                format!("Errors: {}", self.recent_errors.len()),
                "Kept on this computer only.",
                ui::ghost("Clear").on_press(Message::ClearDiagnosticsLog),
            )]
            .spacing(6);
            for ev in self.recent_errors.iter().take(5) {
                list = list.push(
                    row![
                        ui::icon(g::WARNING, 14.0).color(WARNING),
                        ui::one_line(format!("{}: {}", ev.component, shorten(&ev.message.replace('\n', " "), 100))).size(CAPTION).color(TEXT_SECONDARY),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            list.into()
        };
        let report: Element<'_, Message> = match &self.report {
            None => ui::setting(
                "Report to the makers of VetraOS",
                "A public page on github.com/Astra321/vetraos. You read every word before it is sent.",
                ui::secondary(if self.telemetry_sending { "Please wait..." } else { "Write a report" })
                    .on_press_maybe((!self.telemetry_sending).then_some(Message::PreviewReport)),
            ),
            Some(words) => column![
                ui::label("This is the whole report"),
                ui::hint("Keys, addresses and your home folder were taken out. Read it before you send it."),
                container(ui::scroll(text(words.as_str()).size(CAPTION).font(MONO).color(TEXT_SECONDARY)))
                    .height(Length::Fixed(220.0))
                    .padding(11)
                    .style(segmented_tray_style),
                row![
                    horizontal_space(),
                    ui::secondary("Do not send").on_press(Message::CloseReport),
                    ui::primary(send).on_press_maybe((!self.telemetry_sending).then_some(send_msg)),
                ]
                .spacing(8),
            ]
            .spacing(8)
            .into(),
        };
        ui::titled(
            "Errors and reports",
            vec![
                errors,
                report,
                ui::setting(
                    "Prepare reports by itself",
                    "Nothing is sent until you press Send.",
                    ui::switch(self.telemetry_cfg.auto_send, Message::ToggleTelemetryAutoSend),
                ),
            ],
        )
    }

    fn view_settings_update(&self) -> Element<'_, Message> {
        let st = &self.update_status;
        let prog = &self.update_progress;
        let news = st.has_any_update();

        let (glyph, color, headline, detail) = if prog.running {
            (
                g::DOWNLOAD,
                ACCENT,
                format!("Installing, step {} of {}", prog.step, prog.total_steps.max(7)),
                prog.label.clone(),
            )
        } else if self.update_checking {
            (g::REFRESH, ACCENT, "Looking for updates...".into(), "This takes a few seconds.".into())
        } else if news {
            let mut parts = Vec::new();
            if st.commits_behind > 0 {
                parts.push("a new VetraOS".to_string());
            }
            if st.apt_updates > 0 {
                parts.push(format!("{} system packages", st.apt_updates));
            }
            if st.flatpak_updates > 0 {
                parts.push(format!("{} programs", st.flatpak_updates));
            }
            (g::DOWNLOAD, ACCENT, "An update is available".into(), format!("Ready to install: {}", parts.join(", ")))
        } else if let Some(err) = &st.error {
            (g::WARNING, WARNING, "The check did not work".into(), err.clone())
        } else if st.checked {
            (g::CHECK, SUCCESS, "VetraOS is up to date".into(), format!("Last checked {}", st.checked_at))
        } else {
            (g::DOWNLOAD, TEXT_SECONDARY, "Updates".into(), "Not checked yet.".into())
        };

        let mut hero = column![
            row![
                container(ui::icon(glyph, 22.0).color(color)).center(44).style(tinted_chip_style(color)),
                column![ui::title(headline), ui::hint(detail)].spacing(2).width(Length::Fill),
                ui::secondary(if self.update_checking { "Checking..." } else { "Check now" })
                    .on_press_maybe((!self.update_checking && !prog.running).then_some(Message::CheckUpdatesNow)),
            ]
            .push(if news {
                ui::primary(if prog.running { "Installing..." } else { "Install" })
                    .on_press_maybe((!prog.running).then_some(Message::ApplyUpdatesNow))
            } else {
                ui::ghost(if prog.running { "Installing..." } else { "Install again" })
                    .on_press_maybe((!prog.running).then_some(Message::ApplyUpdatesNow))
            })
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(14);
        if prog.running || prog.done {
            hero = hero.push(ui::meter(prog.percent / 100.0, if prog.done { SUCCESS } else { ACCENT }));
            if !prog.log_tail.is_empty() {
                hero = hero.push(
                    container(text(&prog.log_tail).size(CAPTION).font(MONO).color(TEXT_SECONDARY))
                        .width(Length::Fill)
                        .padding(11)
                        .style(segmented_tray_style),
                );
            }
        }
        let mut page = column![ui::card(hero)].spacing(20);

        if !st.changelog.is_empty() {
            let mut changes = column![].spacing(6);
            for item in &st.changelog {
                changes = changes.push(
                    row![ui::hint("•"), ui::body(item.as_str()).width(Length::Fill)].spacing(8),
                );
            }
            let version = format!("{} ({})", st.latest_commit, if st.latest_date.is_empty() { "GitHub" } else { &st.latest_date });
            page = page.push(column![ui::section(format!("New in {version}")), ui::card(changes)].spacing(8));
        }

        let cfg = &self.updater_cfg;
        page = page.push(ui::titled(
            "How updates work",
            vec![
                ui::setting("Check by itself", "Every six hours. Nothing is installed without you.", ui::switch(cfg.auto_check, Message::ToggleUpdaterAutoCheck)),
                ui::setting("System packages", "Debian packages, with their security fixes.", ui::switch(cfg.include_apt, Message::ToggleUpdaterApt)),
                ui::setting("Programs from the store", "Flatpak programs.", ui::switch(cfg.include_flatpak, Message::ToggleUpdaterFlatpak)),
                ui::setting("Save your projects first", "A copy of the Projects folder as it was before the update.", ui::switch(cfg.btrfs_snapshot, Message::ToggleUpdaterSnapshot)),
                ui::setting("Development versions", "Newer, but less tested and not signed.", ui::switch(cfg.channel == "edge", Message::ToggleUpdaterChannel)),
                ui::setting(
                    "Update in a terminal",
                    "Shows every step. The command vetra-update --rollback goes back.",
                    ui::ghost("Open").on_press(Message::LaunchApp("alacritty".into(), vec!["-e".into(), "/usr/local/bin/vetra-update".into()])),
                ),
            ],
        ));

        if !self.saved_states.is_empty() {
            let idle = !self.restoring && !prog.running;
            let rows = self
                .saved_states
                .iter()
                .map(|state| {
                    let (back, back_msg) = self.guarded(
                        &format!("restore-{}", state.name),
                        "Go back",
                        "The next start uses this state. Press again to do it.",
                        Message::RestoreState(state.name.clone()),
                    );
                    let (delete, delete_msg) = self.guarded(
                        &format!("delete-{}", state.name),
                        "Delete",
                        "This way back will be gone. Press again to free its space.",
                        Message::DeleteState(state.name.clone()),
                    );
                    ui::setting(
                        state.title.as_str(),
                        if state.running { "In use now" } else { "" },
                        row![
                            ui::secondary(back).on_press_maybe(idle.then_some(back_msg)),
                            ui::danger(delete).on_press_maybe((idle && !state.running).then_some(delete_msg)),
                        ]
                        .spacing(6),
                    )
                })
                .collect();
            page = page.push(
                column![
                    ui::titled("Go back to before an update", rows),
                    ui::hint("This undoes changes to the system and its packages, also databases and Docker data. Your own files stay as they are now."),
                ]
                .spacing(8),
            );
        }
        page.into()
    }
}
