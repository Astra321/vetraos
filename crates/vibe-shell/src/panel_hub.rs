//! The Hub: skills for AI helpers, design parts, project starters, programs, developer tools,
//! Windows programs and saved states of projects.

use super::shell::terminal;
use super::*;
use iced::widget::column;
use ui::glyphs as g;

const HUB_TABS: [(HubTab, &str, char, &str); 7] = [
    (HubTab::Store, "Programs", g::PACKAGE, "Well-known programs, installed from Flathub."),
    (HubTab::WinBox, "Windows programs", g::WINDOWS, "Start .exe and .msi files."),
    (HubTab::Skills, "AI skills", g::SPARKLES, "What the AI helpers on this computer know how to do."),
    (HubTab::Blueprints, "New project", g::FOLDER_PLUS, "Start from a ready-made project."),
    (HubTab::UiVault, "Design parts", g::LAYERS, "Ready-made parts for web pages. They work without the internet."),
    (HubTab::DevTools, "Developer tools", g::WRENCH, "Small tools that never send your data anywhere."),
    (HubTab::Rewind, "Saved states", g::CLOCK, "Go back to how a project was. Saved before every AI session in the safe box."),
];

fn filter_row<'a>(cats: &[(&'static str, &'static str)], now: &str, act: fn(String) -> Message) -> Element<'a, Message> {
    let mut r = row![].spacing(6);
    for (id, name) in cats {
        r = r.push(ui::choice(*name, now == *id).on_press(act(id.to_string())));
    }
    ui::gutter(r.wrap())
}

/// Cards in two columns.
fn two_columns<'a>(cards: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut grid = column![].spacing(10);
    let mut cards = cards.into_iter();
    while let Some(left) = cards.next() {
        let right = cards.next().unwrap_or_else(|| Space::with_width(0).into());
        grid = grid.push(row![
            container(left).width(Length::FillPortion(1)),
            container(right).width(Length::FillPortion(1)),
        ].spacing(10));
    }
    ui::scroll(grid).into()
}

impl KodaPanel {
    pub fn view_hub(&self) -> Element<'_, Message> {
        let mut rail = column![container(ui::title("Hub")).padding(Padding { top: 6.0, bottom: 12.0, left: 10.0, right: 0.0 })].spacing(1);
        for (tab, name, glyph, _) in HUB_TABS {
            rail = rail.push(ui::nav(glyph, name, self.hub_tab == tab, Message::SwitchHubTab(tab)));
        }
        let safe = |name: &'static str, tool: &str| {
            ui::nav(
                g::SHIELD,
                name,
                false,
                Message::LaunchApp("alacritty".into(), vec!["-e".into(), "vibe-box".into(), tool.into()]),
            )
        };
        rail = rail
            .push(Space::with_height(Length::Fill))
            .push(container(ui::section("AI in a safe box")).padding(Padding { top: 0.0, bottom: 4.0, left: 10.0, right: 0.0 }))
            .push(safe("Claude", "claude"))
            .push(safe("OpenCode", "opencode"));
        let rail = container(rail).width(Length::Fixed(204.0)).height(Length::Fill).padding(8).style(rail_style);

        let (_, name, _, about) = HUB_TABS.into_iter().find(|t| t.0 == self.hub_tab).unwrap_or(HUB_TABS[0]);
        let page = match self.hub_tab {
            HubTab::Skills => self.view_skills_tab(),
            HubTab::UiVault => self.view_ui_vault_tab(),
            HubTab::Blueprints => self.view_blueprints_tab(),
            HubTab::Store => self.view_store_tab(),
            HubTab::DevTools => self.view_devtools_tab(),
            HubTab::WinBox => self.view_winbox_tab(),
            HubTab::Rewind => self.view_rewind_tab(),
        };
        row![
            rail,
            column![ui::panel_header(name, self.state(about.into()), Message::Dismiss), page].spacing(14).width(Length::Fill),
        ]
        .spacing(20)
        .height(Length::Fill)
        .into()
    }

    fn view_skills_tab(&self) -> Element<'_, Message> {
        let needle = self.skill_search.to_lowercase();
        let found: Vec<&SkillInfo> = self
            .skills
            .iter()
            .filter(|s| {
                (self.skill_category == "All" || s.category == self.skill_category)
                    && (needle.is_empty()
                        || s.name.to_lowercase().contains(&needle)
                        || s.source.to_lowercase().contains(&needle)
                        || s.description.to_lowercase().contains(&needle))
            })
            .collect();
        let list: Element<'_, Message> = if self.loading {
            ui::empty(g::SPARKLES, "Reading the skills...", "")
        } else if self.skills.is_empty() {
            ui::empty(g::SPARKLES, "No skills yet", "Press Download packs to get the recommended ones.")
        } else if found.is_empty() {
            ui::empty(g::SEARCH, "Nothing found", "Try another word or another group.")
        } else {
            let rows = found
                .iter()
                .take(80)
                .map(|s| {
                    row![
                        column![
                            row![ui::label(&s.name), ui::badge(&s.source)].spacing(8).align_y(Alignment::Center),
                            ui::hint(shorten(&s.description, 130)),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        ui::switch(s.enabled, Message::ToggleSkill(s.id.clone())),
                    ]
                    .spacing(16)
                    .align_y(Alignment::Center)
                    .into()
                })
                .collect();
            let more = (found.len() > 80).then(|| ui::hint(format!("The first 80 of {}. Search to see others.", found.len())));
            let packs = (!self.curated.is_empty()).then(|| {
                let rows = self
                    .curated
                    .iter()
                    .map(|r| ui::setting(r.name.as_str(), r.repo.as_str(), ui::hint(&r.stars_hint)))
                    .collect();
                ui::titled("Recommended packs", rows)
            });
            ui::scroll(column![ui::group(rows)].push_maybe(more).push_maybe(packs).spacing(16)).into()
        };
        column![
            ui::gutter(row![
                ui::field("Search skills", &self.skill_search).on_input(Message::SkillSearchChanged),
                ui::icon_button(g::REFRESH, "Read again", Some(Message::RefreshVault)),
                ui::secondary("Give to all helpers").on_press(Message::SyncSkillsNow),
                ui::secondary("Download packs").on_press(Message::PullCuratedSkills),
            ]
            .spacing(8)
            .align_y(Alignment::Center)),
            filter_row(
                &[
                    ("All", "All"),
                    ("Engineering", "Programming"),
                    ("Design & UI", "Design"),
                    ("Agents & AI", "AI"),
                    ("Growth & Content", "Writing and marketing"),
                ],
                &self.skill_category,
                Message::SkillCategorySelected,
            ),
            list,
        ]
        .spacing(12)
        .height(Length::Fill)
        .into()
    }

    fn view_blueprints_tab(&self) -> Element<'_, Message> {
        let rows = self
            .blueprints
            .iter()
            .map(|bp| {
                let make = |editor: &str| Message::CreateBlueprint(bp.id.to_string(), editor.into());
                row![
                    column![ui::label(bp.name), ui::hint(bp.stack).color(TEXT_SECONDARY), ui::hint(bp.description)]
                        .spacing(2)
                        .width(Length::Fill),
                    ui::secondary("VS Code").on_press(make("code")),
                    ui::secondary("Zed").on_press(make("zed")),
                    ui::secondary("Antigravity").on_press(make("antigravity-app")),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            })
            .collect();
        column![
            ui::gutter(ui::group(vec![ui::setting(
                "Name of the project",
                "Also the name of its folder in Projects.",
                ui::field("my-app", &self.new_project_name).on_input(Message::ProjectNameChanged).width(Length::Fixed(260.0)),
            )])),
            ui::section("Create it and open it in"),
            ui::scroll(ui::group(rows)),
        ]
        .spacing(12)
        .height(Length::Fill)
        .into()
    }

    fn view_winbox_tab(&self) -> Element<'_, Message> {
        let apps: Vec<Element<'_, Message>> = self
            .apps
            .iter()
            .filter(|a| a.kind == AppKind::WindowsExe)
            .map(|app| {
                let path = app.args.get(1).cloned().unwrap_or_default();
                row![
                    self.app_icon(app, 28.0),
                    column![ui::one_line(&app.name).font(MEDIUM).color(TEXT_PRIMARY), ui::one_line(&app.subtitle).size(CAPTION).color(TEXT_MUTED)].spacing(1).width(Length::Fill),
                    ui::icon_button(g::PIN, "Keep in the start menu", Some(Message::PinExe(path))),
                    ui::secondary("Start").on_press(Message::LaunchApp(app.command.clone(), app.args.clone())),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
            })
            .collect();
        let list = if self.loading {
            ui::empty(g::WINDOWS, "Looking for Windows programs...", "")
        } else if apps.is_empty() {
            ui::empty(g::WINDOWS, "No Windows programs found", "Put an .exe or .msi file into Downloads, Desktop or WindowsApps, or write its path above.")
        } else {
            ui::titled("Found on this computer", apps)
        };
        let path = !self.exe_path_input.trim().is_empty();
        ui::scroll(
            column![
                row![
                    ui::field("Path of an .exe or .msi file", &self.exe_path_input)
                        .on_input(Message::ExePathChanged)
                        .on_submit(Message::LaunchCustomExe),
                    ui::primary("Start").on_press_maybe(path.then_some(Message::LaunchCustomExe)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                ui::titled(
                    "How it runs",
                    vec![
                        ui::setting("Use the NVIDIA card", "Faster for games and 3D. Uses more energy.", ui::switch(self.exe_gpu_turbo, Message::ToggleExeGpuTurbo)),
                        ui::setting(
                            "Keep it apart",
                            "The program gets a Windows drive of its own.",
                            ui::switch(self.exe_isolated, Message::ToggleExeIsolated)
                        ),
                        ui::setting(
                            "Drives and helpers",
                            "Visual C++ and DirectX are needed by many programs.",
                            row![
                                ui::ghost("Drive C: of Windows").on_press(Message::LaunchApp("/usr/local/bin/koda-winbridge".into(), vec!["open".into()])),
                                ui::ghost("Drive C: of VetraOS").on_press(Message::OpenCDrive),
                                ui::secondary("Install helpers").on_press(Message::RunExeRuntimeSetup),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        ),
                    ],
                ),
                list,
            ]
            .spacing(18),
        )
        .into()
    }

    fn view_rewind_tab(&self) -> Element<'_, Message> {
        let list: Element<'_, Message> = if self.rewind_items.is_empty() {
            ui::empty(g::CLOCK, "Nothing saved yet", "Press Save now, or start an AI in the safe box.")
        } else {
            let rows = self
                .rewind_items
                .iter()
                .map(|item| {
                    let (label, act) = self.guarded(
                        &format!("restore-{}", item.id),
                        "Go back",
                        "This replaces the files in the folder (the present state is saved first). Press again to go back.",
                        Message::RewindRestore(item.id.clone()),
                    );
                    ui::setting(item.note.as_str(), format!("{} · {}", item.timestamp, item.project_dir), ui::secondary(label).on_press(act))
                })
                .collect();
            ui::scroll(ui::group(rows)).into()
        };
        column![ui::gutter(row![horizontal_space(), ui::with_icon(g::PLUS, "Save now").on_press(Message::RewindSnapNow)]), list]
            .spacing(12)
            .height(Length::Fill)
            .into()
    }

    fn view_store_tab(&self) -> Element<'_, Message> {
        let apps = [
            ("Discord", "Chat and calls", g::MESSAGE, "com.discordapp.Discord"),
            ("Telegram", "Messages", g::SEND, "org.telegram.desktop"),
            ("Spotify", "Music", g::MUSIC, "com.spotify.Client"),
            ("VLC", "Plays any video or music", g::VIDEO, "org.videolan.VLC"),
            ("Obsidian", "Notes, also those of Jarvis", g::FILE_TEXT, "md.obsidian.Obsidian"),
            ("Bitwarden", "Passwords", g::KEY, "com.bitwarden.desktop"),
            ("GIMP", "Edits pictures", g::IMAGE, "org.gimp.GIMP"),
            ("Blender", "3D models and films", g::LAYERS, "org.blender.Blender"),
            ("OBS Studio", "Records and streams the screen", g::DISPLAY, "com.obsproject.Studio"),
            ("Steam", "Games", g::PLAY, "com.valvesoftware.Steam"),
            ("Postman", "Tests web services", g::GLOBE, "com.getpostman.Postman"),
            ("DBeaver", "Looks into databases", g::DATABASE, "io.dbeaver.DBeaverCommunity"),
        ];
        let cards = apps
            .into_iter()
            .map(|(name, about, glyph, package)| {
                let install = format!("sudo flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo; if flatpak install -y flathub {package}; then echo 'Installed. You find it in the Start menu.'; else echo 'The installation did not work.'; fi; read -r -p 'Press Enter...'");
                ui::card(
                    row![
                        container(ui::icon(glyph, 20.0).color(TEXT_SECONDARY)).center(40).style(badge_chip_style),
                        column![ui::label(name), ui::hint(about)].spacing(1).width(Length::Fill),
                        ui::secondary("Install").on_press(terminal(&install)),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding(12)
                .into()
            })
            .collect();
        column![
            two_columns(cards),
            ui::gutter(row![
                ui::hint("Installed programs are in the start menu.").width(Length::Fill),
                ui::ghost("Update everything").on_press(Message::LaunchApp("alacritty".into(), vec!["-e".into(), "/usr/local/bin/vetra-update".into()])),
            ]
            .align_y(Alignment::Center)),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    fn view_ui_vault_tab(&self) -> Element<'_, Message> {
        let needle = self.ui_search.trim().to_lowercase();
        let found: Vec<&UiComponentRef> = self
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
        let list = if self.loading {
            ui::empty(g::LAYERS, "Reading the parts...", "")
        } else if found.is_empty() {
            ui::empty(g::SEARCH, "Nothing found", "Try another word or another group.")
        } else {
            let cards = found
                .into_iter()
                .map(|c| {
                    ui::card(
                        column![
                            row![ui::one_line(&c.name).font(MEDIUM).color(TEXT_PRIMARY), ui::badge(&c.source)].spacing(8).align_y(Alignment::Center),
                            ui::hint(&c.description).color(TEXT_SECONDARY),
                            row![
                                ui::one_line(&c.deps).size(CAPTION).color(TEXT_MUTED),
                                ui::ghost("Save to Projects").on_press(Message::UiDropComponent(c.id.clone())),
                                ui::with_icon(g::COPY, "Copy").on_press(Message::UiCopyCode(c.name.clone(), c.code.clone())),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        ]
                        .spacing(8),
                    )
                    .into()
                })
                .collect();
            two_columns(cards)
        };
        column![
            ui::gutter(ui::field("Search parts", &self.ui_search).on_input(Message::UiSearchChanged)),
            filter_row(
                &[
                    ("All", "All"),
                    ("Text", "Text"),
                    ("Cards", "Cards"),
                    ("Navigation", "Navigation"),
                    ("Backgrounds", "Backgrounds"),
                    ("Interactive", "Interactive"),
                    ("Layouts", "Layouts"),
                ],
                &self.ui_category,
                Message::UiCategorySelected,
            ),
            list,
        ]
        .spacing(12)
        .height(Length::Fill)
        .into()
    }

    fn view_devtools_tab(&self) -> Element<'_, Message> {
        let tool = |name: &'static str, key: &'static str| ui::secondary(name).on_press(Message::DevRunTool(key.into()));
        let ready = !self.dev_output.is_empty();
        let output: Element<'_, Message> = if ready {
            ui::scroll(text(&self.dev_output).size(BODY).font(MONO).color(TEXT_PRIMARY)).into()
        } else {
            ui::empty(g::CODE, "The result comes here", "Paste something above and choose what to do with it.")
        };
        ui::gutter(column![
            ui::field("Paste JSON, Base64 text or a token", &self.dev_input).on_input(Message::DevInputChanged),
            row![
                tool("Format JSON", "json_pretty"),
                tool("Shorten JSON", "json_min"),
                tool("To Base64", "b64_enc"),
                tool("From Base64", "b64_dec"),
                tool("Read token (JWT)", "jwt"),
                tool("New UUID", "uuid"),
                tool("Time now", "time"),
            ]
            .spacing(6)
            .wrap(),
            container(output).width(Length::Fill).height(Length::Fill).padding(14).style(card_style),
            row![
                ui::ghost("Databases").on_press(terminal("vetra-db status; exec bash")),
                ui::ghost("HTTPS for local servers").on_press(terminal("vetra-https --help; exec bash")),
                ui::ghost("Find secrets in projects").on_press(terminal("vetra-env check ~/Projects; read -r -p 'Press Enter...'")),
                horizontal_space(),
                ui::with_icon(g::COPY, "Copy result").on_press_maybe(ready.then(|| Message::CopyClip(self.dev_output.clone()))),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        ]
        .spacing(12)
        .height(Length::Fill))
    }
}
