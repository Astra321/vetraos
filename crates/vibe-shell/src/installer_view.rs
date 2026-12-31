//! The pages of the installer. Reading the disks and starting the installation are in installer_gui.rs.

use super::*;
use iced::widget::{button, column, container, horizontal_rule, horizontal_space, row, text, Space};
use ui::glyphs as g;
use ui::Pick;

const STEPS: [(Step, &str); 5] = [
    (Step::Welcome, "Welcome"),
    (Step::Region, "Language and region"),
    (Step::Disk, "Where to install"),
    (Step::Account, "Your account"),
    (Step::Confirm, "Check and install"),
];

fn position(step: Step) -> usize {
    STEPS.iter().position(|s| s.0 == step).unwrap_or(0)
}

/// A field with its name above it, and what is wrong with it below.
fn named_field<'a>(name: &'a str, field: impl Into<Element<'a, Message>>, note: Option<(Color, &'a str)>) -> Element<'a, Message> {
    column![ui::hint(name).color(TEXT_SECONDARY), ui::framed(field)]
        .push_maybe(note.map(|(color, words)| ui::hint(words).color(color)))
        .spacing(5)
        .width(Length::Fill)
        .into()
}

/// One line of the summary.
fn fact<'a>(name: &'a str, value: String) -> Element<'a, Message> {
    row![
        text(name).size(BODY).color(TEXT_SECONDARY).width(Length::Fixed(150.0)),
        text(value).size(BODY).font(MEDIUM).color(TEXT_PRIMARY).width(Length::Fill),
    ]
    .spacing(12)
    .into()
}

impl InstallerApp {
    fn has_windows(&self) -> bool {
        self.partitions.iter().any(|p| p.is_windows)
    }

    /// Whether everything of a step is filled in.
    fn is_done(&self, step: Step) -> bool {
        match step {
            Step::Welcome | Step::Region => true,
            Step::Disk => !self.selected_root.is_empty() && (!self.is_uefi || !self.selected_efi.is_empty()),
            Step::Account => {
                is_valid_unix_user(&self.username.trim().to_lowercase())
                    && is_valid_hostname(self.hostname.trim())
                    && !self.password.is_empty()
                    && self.password == self.password_again
            }
            Step::Confirm => false,
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let at = position(self.step);
        let mut steps = column![
            container(column![ui::title("VetraOS"), ui::hint(format!("Version {}", vibe_core::OS_VERSION))].spacing(2))
                .padding(Padding { top: 6.0, bottom: 14.0, left: 10.0, right: 0.0 }),
        ]
        .spacing(2);
        for (i, (step, name)) in STEPS.into_iter().enumerate() {
            let here = i == at;
            let mark: Element<'_, Message> = if here || i > at {
                text(i + 1).size(CAPTION).font(SEMIBOLD).color(if here { ACCENT } else { TEXT_MUTED }).into()
            } else if self.is_done(step) {
                ui::icon(g::CHECK, 14.0).color(SUCCESS).into()
            } else {
                ui::icon(g::WARNING, 14.0).color(WARNING).into()
            };
            steps = steps.push(
                button(
                    row![
                        container(mark).center(22).style(badge_chip_style),
                        text(name).size(BODY).font(if here { MEDIUM } else { INTER }),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |t, s| sidebar_row_style(t, s, here))
                .on_press_maybe((!self.installing).then_some(Message::GoStep(step))),
            );
        }
        let safe = self.has_windows().then(|| {
            container(
                row![
                    ui::icon(g::SHIELD, 17.0).color(SUCCESS),
                    ui::hint("The installation itself never writes to the Windows drive.").width(Length::Fill)
                ]
                .spacing(9)
                .align_y(Alignment::Center),
            )
            .padding(10)
        });
        let rail = container(column![steps, Space::with_height(Length::Fill)].push_maybe(safe))
            .width(Length::Fixed(224.0))
            .height(Length::Fill)
            .padding(10)
            .style(rail_style);

        let (name, about, content) = match self.step {
            Step::Welcome => self.view_welcome(),
            Step::Region => self.view_region(),
            Step::Disk => self.view_disk(),
            Step::Account => self.view_account(),
            Step::Confirm => self.view_confirm(),
        };
        let page = column![
            column![ui::display(name), text(about).size(BODY).color(TEXT_SECONDARY)].spacing(5),
            ui::scroll(content),
            self.view_foot(at),
        ]
        .spacing(16)
        .padding(Padding { top: 6.0, left: 6.0, ..Padding::ZERO });

        container(row![rail, container(page).width(Length::Fill)].spacing(16))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(12)
            .style(canvas_style)
            .into()
    }

    /// What is happening or missing, the way back, and the way on.
    fn view_foot(&self, at: usize) -> Element<'_, Message> {
        let missing = self.missing();
        let words = if self.step == Step::Confirm && !missing.is_empty() && !self.installing { missing } else { self.status.as_str() };
        let failed = [" did not ", " could not ", "Choose ", "Say ", "can have only", "Enter "].iter().any(|w| words.contains(w));
        let failed = failed && std::ptr::eq(words, self.status.as_str());
        let back = (at > 0).then(|| {
            ui::secondary("Back").on_press_maybe((!self.installing).then(|| Message::GoStep(STEPS[at - 1].0)))
        });
        let next = if self.step == Step::Confirm {
            ui::danger(if self.installing { "Installing..." } else { "Erase and install" })
                .on_press_maybe((missing.is_empty() && !self.installing).then_some(Message::LaunchInstall))
        } else {
            ui::primary(if at == 0 { "Start" } else { "Continue" })
                .on_press_maybe(self.is_done(self.step).then(|| Message::GoStep(STEPS[at + 1].0)))
        };
        column![
            horizontal_rule(1).style(hairline_style),
            row![text(words).size(BODY).color(if failed { DANGER } else { TEXT_SECONDARY }).width(Length::Fill)].push_maybe(back).push(next).spacing(8).align_y(Alignment::Center),
        ]
        .spacing(12)
        .into()
    }

    fn view_welcome(&self) -> (&'static str, &'static str, Element<'_, Message>) {
        let gain = |glyph, name: &'static str, about: &'static str| -> Element<'_, Message> {
            row![ui::icon(glyph, 20.0).color(ACCENT), column![ui::label(name), ui::hint(about)].spacing(2)]
                .spacing(14)
                .align_y(Alignment::Center)
                .into()
        };
        let mut content = column![].spacing(14);
        if !self.is_live_boot {
            content = content.push(ui::notice(
                g::INFO,
                ACCENT,
                "This VetraOS already runs from the disk. You only need the installer for another copy.",
            ));
        }
        let mut gains = vec![gain(
            g::DRIVE,
            "Everything stays",
            "Programs, chats, models, Wi-Fi and files are still there after a restart.",
        )];
        if self.has_windows() {
            gains.push(gain(g::WINDOWS, "Next to Windows", "At startup you choose between VetraOS and Windows."));
        }
        gains.extend([
            gain(g::UNDO, "A way back", "With the recommended file system, a copy of the fresh installation is kept."),
            gain(g::CLOCK, "Quicker than the USB stick", "The system starts and works faster from the disk."),
        ]);
        content = content.push(ui::group(gains));
        (
            "Install VetraOS on this computer",
            "It takes five short steps. Nothing on the disk changes before the last one, unless you make room for VetraOS yourself.",
            content.into(),
        )
    }

    fn view_region(&self) -> (&'static str, &'static str, Element<'_, Message>) {
        let matches = |wanted: &str, name: &str| {
            let wanted = wanted.trim().to_lowercase().replace(' ', "_");
            !wanted.is_empty() && name.to_lowercase().replace(' ', "_").contains(&wanted)
        };
        let languages = LANGUAGES.iter().map(|l| Pick { id: l.0.into(), name: l.1.into() }).collect();
        let language = ui::select(languages, LANGUAGES[self.language].0, "Choose", |p| {
            Message::SetLanguage(LANGUAGES.iter().position(|l| l.0 == p.id).unwrap_or(0))
        });

        let name_of = |code: &str| {
            self.known_layouts.iter().find(|(c, _)| c == code).map_or(code.to_string(), |(_, n)| n.clone())
        };
        let several = self.layouts.len() > 1;
        let mut layouts: Vec<Element<'_, Message>> = self
            .layouts
            .iter()
            .enumerate()
            .map(|(i, code)| {
                let about = if i == 0 { "Also used for the password at sign-in" } else { "Alt + Shift switches to it" };
                ui::setting(
                    name_of(code),
                    about,
                    ui::icon_button(g::CLOSE, "Remove", several.then(|| Message::ToggleLayout(code.clone()))),
                )
            })
            .collect();
        layouts.push(ui::field("Add another one, for example French", &self.layout_search).on_input(Message::LayoutSearch).into());
        let layout_hits: Vec<_> = self
            .known_layouts
            .iter()
            .filter(|(c, n)| !self.layouts.contains(c) && (matches(&self.layout_search, n) || *c == self.layout_search))
            .take(5)
            .map(|(code, name)| (name.clone(), false, Message::ToggleLayout(code.clone())))
            .collect();
        let zone_hits: Vec<_> = self
            .zones
            .iter()
            .filter(|z| matches(&self.zone_search, z))
            .take(5)
            .map(|z| (z.replace('_', " "), *z == self.timezone, Message::SetTimezone(z.clone())))
            .collect();

        let content = column![
            ui::titled("Language", vec![ui::setting("Language of dates, numbers and programs", "The VetraOS desktop itself is in English for now", language)]),
            ui::titled("Keyboard", layouts),
        ]
        .push_maybe((!layout_hits.is_empty()).then(|| ui::options(layout_hits)))
        .push(ui::titled(
            "Time zone",
            vec![ui::setting(
                self.timezone.replace('_', " "),
                "",
                ui::field("Search for a city", &self.zone_search).on_input(Message::ZoneSearch).width(Length::Fixed(230.0)),
            )],
        ))
        .push_maybe((!zone_hits.is_empty()).then(|| ui::options(zone_hits)))
        .spacing(16);
        ("Language and region", "The keyboard and time zone follow the language. You can change each of them.", content.into())
    }

    fn view_disk(&self) -> (&'static str, &'static str, Element<'_, Message>) {
        let line = |p: &PartEntry, selected: bool, state: (Color, &'static str), act: Option<Message>| {
            let mut about = vec![format!("{:.0} GB", p.size_gb)];
            if !p.label.is_empty() {
                about.push(format!("\"{}\"", p.label));
            }
            if !p.is_empty() {
                about.push(p.fstype.clone());
            }
            if p.is_removable {
                about.push("removable".into());
            }
            if !p.mountpoint.is_empty() {
                about.push(format!("open as {}", p.mountpoint));
            }
            let usable = act.is_some();
            let mark = if selected { ui::icon(g::CHECK, 17.0).color(ACCENT) } else { ui::icon(g::DRIVE, 17.0).color(TEXT_MUTED) };
            button(
                row![
                    mark,
                    column![
                        text(short_dev(&p.path).to_string())
                            .size(BODY)
                            .font(MEDIUM)
                            .color(if usable { TEXT_PRIMARY } else { TEXT_MUTED }),
                        ui::hint(about.join(", ")),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    ui::status(state.0, state.1),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([9, 12])
            .style(move |t, s| list_row_style(t, s, selected))
            .on_press_maybe(act)
        };

        let mut places = column![].spacing(2);
        let mut others = column![].spacing(2);
        let mut starts = column![].spacing(2);
        let (mut n_places, mut n_others, mut n_starts) = (0, 0, 0);
        for p in &self.partitions {
            if p.is_efi {
                n_starts += 1;
                starts = starts.push(line(p, p.path == self.selected_efi, (SUCCESS, "Nothing is erased"), Some(Message::SelectEfi(p.path.clone()))));
            } else if p.can_be_root() {
                n_places += 1;
                let state = if p.is_empty() {
                    (SUCCESS, "Empty")
                } else if p.is_vetraos() {
                    (WARNING, "VetraOS and its files would be erased")
                } else {
                    (WARNING, "Has data that would be erased")
                };
                places = places.push(line(p, p.path == self.selected_root, state, Some(Message::SelectRoot(p.path.clone()))));
            } else {
                n_others += 1;
                let state = if p.is_windows {
                    "Windows, protected"
                } else if p.is_live_medium {
                    "In use now"
                } else if p.is_protected_fs {
                    "Other data, protected"
                } else {
                    "Too small"
                };
                others = others.push(line(p, false, (TEXT_MUTED, state), None));
            }
        }
        let list = |content| container(content).width(Length::Fill).padding(4).style(card_style);
        let place: Element<'_, Message> = if n_places > 0 {
            list(places).into()
        } else {
            list(column![ui::empty(g::DRIVE, "No free place yet", "Make room below, then look again.")]).into()
        };
        let content = column![
            column![ui::section("Install in"), place].spacing(8),
            ui::titled(
                "No free place?",
                Vec::from_iter(self.has_windows().then(|| {
                    ui::setting(
                        "Take 38 GB from the Windows drive",
                        "Checks the drive first and asks again before it changes anything. Save important files elsewhere before.",
                        ui::secondary("Make room").on_press(Message::AutoPrepDisk),
                    )
                }))
                .into_iter()
                .chain([
                    ui::setting(
                        "Divide the disk yourself",
                        "For people who know how. VetraOS needs 18 GB, better 40 GB.",
                        ui::secondary("Open GParted").on_press(Message::OpenGParted)
                    ),
                    ui::setting(
                        "Look at the disks again",
                        "After you made room",
                        ui::with_icon(g::REFRESH, "Look again").on_press(Message::RefreshDisks)
                    ),
                ])
                .collect()
            ),
        ]
        .push_maybe((self.is_uefi && n_starts > 0).then(|| {
            column![ui::section("The startup menu goes to"), list(starts)].spacing(8)
        }))
        .push_maybe((self.is_uefi && n_starts == 0 && !self.partitions.is_empty()).then(|| {
            ui::notice(g::WARNING, WARNING, "There is no startup partition (EFI) on this computer. Create one in GParted.")
        }))
        .push_maybe((n_others > 0).then(|| column![ui::section("Cannot be used"), list(others)].spacing(8)))
        .spacing(20);
        ("Where to install", "Choose the place for VetraOS. It is erased in the last step.", content.into())
    }

    fn view_account(&self) -> (&'static str, &'static str, Element<'_, Message>) {
        let user = self.username.trim().to_lowercase();
        let wrong_user = !user.is_empty() && !is_valid_unix_user(&user);
        let differ = !self.password_again.is_empty() && self.password != self.password_again;
        let wrong_host = !is_valid_hostname(self.hostname.trim());
        let password = |hint: &str, value: &str| ui::field(hint, value).secure(!self.show_password);
        let us_typing = self.layouts[0] != "us";

        let you = vec![
            named_field(
                "User name",
                ui::field("For example sara", &self.username).on_input(Message::UsernameChanged),
                Some(if wrong_user {
                    (DANGER, "Only small letters, digits, - and _, and a letter first. \"root\" is taken.")
                } else {
                    (TEXT_MUTED, "Small letters without spaces")
                }),
            ),
            row![
                named_field("Password", password("", &self.password).on_input(Message::PasswordChanged), None),
                named_field(
                    "The password again",
                    password("", &self.password_again).on_input(Message::PasswordAgainChanged),
                    differ.then_some((DANGER, "The two are not the same."))
                ),
            ]
            .spacing(12)
            .into(),
            ui::setting(
                "Show the password",
                if us_typing {
                    "This window still types with the English (US) keyboard, so better look at it once."
                } else {
                    ""
                },
                ui::switch(self.show_password, Message::ToggleShowPassword),
            ),
        ];
        let computer = vec![
            named_field(
                "Name of the computer",
                ui::field("vetraos", &self.hostname).on_input(Message::HostnameChanged),
                Some(if wrong_host { (DANGER, "Only letters, digits and - are possible.") } else { (TEXT_MUTED, "Shown in the network") }),
            ),
            ui::setting(
                "Sign in automatically",
                if self.autologin {
                    "Anyone who starts this computer reaches your files without a password."
                } else {
                    "Off: the computer asks for your password when it starts."
                },
                ui::switch(self.autologin, Message::ToggleAutologin),
            ),
            ui::setting(
                "File system",
                if self.fs_type == "btrfs" { "Saves space and can go back to an earlier state" } else { "Old and simple, without a way back" },
                container(ui::segmented([
                    ("Recommended", self.fs_type == "btrfs", Message::SetFsType("btrfs".into())),
                    ("ext4", self.fs_type == "ext4", Message::SetFsType("ext4".into())),
                ]))
                .width(Length::Fixed(270.0)),
            ),
        ];
        (
            "Your account",
            "With this name and password you sign in and unlock the screen.",
            column![ui::titled("You", you), ui::titled("This computer", computer)].spacing(20).into(),
        )
    }

    /// The first thing that is still missing, or nothing when the installation may start.
    fn missing(&self) -> &'static str {
        if self.selected_root.is_empty() {
            "Choose where to install first (step 3)."
        } else if self.is_uefi && self.selected_efi.is_empty() {
            "Choose the place for the startup menu first (step 3)."
        } else if !is_valid_unix_user(&self.username.trim().to_lowercase()) {
            "Choose a user name first (step 4)."
        } else if self.password.is_empty() || self.password != self.password_again {
            "Enter the same password twice (step 4)."
        } else if !is_valid_hostname(self.hostname.trim()) {
            "Choose a name for the computer (step 4)."
        } else if self.has_bitlocker && !self.recovery_key_ready {
            "Say that you have the recovery key of Windows."
        } else if self.erase_confirm.trim() != short_dev(&self.selected_root) {
            "Type the name of the place to confirm."
        } else {
            ""
        }
    }

    fn view_confirm(&self) -> (&'static str, &'static str, Element<'_, Message>) {
        let target = self.partitions.iter().find(|p| p.path == self.selected_root);
        let or_missing = |s: &str| if s.is_empty() { "Not chosen yet".to_string() } else { s.to_string() };
        let mut facts = vec![
            fact("Install in", or_missing(short_dev(&self.selected_root))),
            fact(
                "Startup menu",
                if self.is_uefi {
                    format!("{}, nothing there is erased", or_missing(short_dev(&self.selected_efi)))
                } else {
                    "At the start of the disk (BIOS)".into()
                },
            ),
            fact("Your user name", or_missing(self.username.trim())),
            fact("This computer", or_missing(self.hostname.trim())),
            fact("Language", LANGUAGES[self.language].1.into()),
            fact("Keyboard", self.layouts.join(", ")),
            fact("Time zone", self.timezone.replace('_', " ")),
        ];
        if self.autologin {
            facts.push(fact("Sign in", "Automatically, without a password".into()));
        }

        let mut content = column![ui::group(facts)].spacing(14);
        if self.has_bitlocker {
            content = content.push(
                container(ui::setting(
                    "I have the recovery key of Windows",
                    "A drive is encrypted with BitLocker, and Windows may ask for the key once. You find it at account.microsoft.com/devices/recoverykey",
                    ui::switch(self.recovery_key_ready, Message::ToggleRecoveryKey),
                ))
                .padding(14)
                .style(tinted_card_style(WARNING)),
            );
        }
        if let Some(target) = target {
            content = content.push(
                container(
                    column![
                        row![ui::icon(g::WARNING, 18.0).color(DANGER), text(target.erase_warning()).size(BODY).color(TEXT_PRIMARY)]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        row![
                            text(format!("Type {} to confirm", short_dev(&self.selected_root))).size(BODY).color(TEXT_SECONDARY),
                            horizontal_space(),
                            ui::field(short_dev(&self.selected_root), &self.erase_confirm)
                                .on_input(Message::EraseConfirmChanged)
                                .width(Length::Fixed(230.0)),
                        ]
                        .align_y(Alignment::Center),
                    ]
                    .spacing(12),
                )
                .width(Length::Fill)
                .padding(14)
                .style(tinted_card_style(DANGER)),
            );
        }
        ("Check and install", "This is the last moment to change something. It takes some minutes, then you restart.", content.into())
    }
}
