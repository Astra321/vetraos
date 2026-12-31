//! The panels of the shell itself: start menu, Win+X menu, window menu, screenshot, volume
//! display, ports, local AI, clipboard and the control center.

use super::*;
use iced::widget::column;
use ui::glyphs as g;

/// One line of the start menu's result list. The view and the Enter key read the same list.
pub enum Hit<'a> {
    Exe(String),
    Window(&'a OpenWinEntry),
    App(&'a AppEntry),
    File(&'a PathBuf),
}

/// The next line for an arrow key; at the ends it goes round.
pub fn step_line(now: usize, by: i32, count: usize) -> usize {
    if count == 0 {
        0
    } else {
        (now.min(count - 1) as i32 + by).rem_euclid(count as i32) as usize
    }
}

fn kind_of(app: &AppEntry) -> &'static str {
    match app.kind {
        AppKind::Browser => "Browser",
        AppKind::Ide => "Editor",
        AppKind::AiAgent => "AI",
        AppKind::System => "System",
        AppKind::WindowsExe => "Windows",
    }
}

fn menu_row<'a>(glyph: char, words: &'a str, danger: bool, act: Message) -> Element<'a, Message> {
    let color = if danger { DANGER } else { TEXT_SECONDARY };
    button(
        row![ui::icon(glyph, 16.0).color(color), text(words).size(BODY).font(MEDIUM)]
            .spacing(11)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 10])
    .style(move |t, s| if danger { danger_row_style(t, s) } else { list_row_style(t, s, false) })
    .on_press(act)
    .into()
}

fn line<'a>() -> Element<'a, Message> {
    container(horizontal_rule(1).style(hairline_style)).padding([4, 0]).into()
}

fn waiting<'a>(words: &'a str) -> Element<'a, Message> {
    container(ui::hint(words)).center_x(Length::Fill).padding([24, 0]).into()
}

pub fn terminal(command: &str) -> Message {
    Message::LaunchApp("alacritty".into(), vec!["-e".into(), "bash".into(), "-c".into(), command.into()])
}

impl KodaPanel {
    pub fn view_osd<'a>(&'a self, kind: &'a str, value: u8) -> Element<'a, Message> {
        let muted = kind == "Muted";
        let glyph = match kind {
            "Brightness" => g::SUN,
            "Muted" => g::VOLUME_OFF,
            _ => g::VOLUME,
        };
        let color = if muted { TEXT_MUTED } else { ACCENT };
        container(
            row![
                ui::icon(glyph, 20.0).color(TEXT_PRIMARY),
                ui::meter(value as f32 / 100.0, color),
                text(if muted { "Muted".to_string() } else { format!("{value}%") })
                    .size(BODY)
                    .font(MEDIUM)
                    .width(Length::Fixed(44.0))
                    .align_x(Alignment::End),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([0, 18])
        .center_y(Length::Fill)
        .style(glass_island_style)
        .into()
    }

    pub fn view_snip<'a>(&'a self, img_path: &'a str) -> Element<'a, Message> {
        let found = !self.snip_ocr_text.is_empty();
        let words: Element<'_, Message> = if found {
            ui::scroll(ui::body(&self.snip_ocr_text)).into()
        } else {
            ui::hint("There is no text in this picture.").into()
        };
        column![
            ui::panel_header("Screenshot", self.state("The picture is in the clipboard.".into()), Message::Dismiss),
            ui::gutter(row![
                image(img_path).width(Length::Fixed(170.0)).height(Length::Fill),
                column![
                    ui::section("Text in the picture"),
                    container(words).width(Length::Fill).height(Length::Fill).padding(11).style(card_style),
                ]
                .spacing(7),
            ]
            .spacing(12)
            .height(Length::Fill)),
            ui::gutter(row![
                ui::with_icon(g::COPY, "Copy picture").on_press(Message::SnipCopyImage(img_path.to_string())),
                ui::with_icon(g::FILE_TEXT, "Copy text")
                    .on_press_maybe(found.then(|| Message::CopyClip(self.snip_ocr_text.clone()))),
                ui::with_icon(g::PENCIL, "Draw").on_press(Message::SnipAnnotate(img_path.to_string())),
                horizontal_space(),
                ui::with_icon(g::SPARKLES, "Ask AI").on_press(Message::SnipAskAi),
            ]
            .spacing(8)),
        ]
        .spacing(12)
        .into()
    }

    // ─── Start menu ───

    pub fn hits(&self) -> Vec<Hit<'_>> {
        let raw = self.search_query.trim();
        let lower = raw.to_lowercase();
        if raw.is_empty() || raw.starts_with(['=', '?', '>']) {
            Vec::new()
        } else if lower.ends_with(".exe") || lower.ends_with(".msi") {
            vec![Hit::Exe(raw.to_string())]
        } else if raw.starts_with('/') {
            self.file_results.iter().map(Hit::File).collect()
        } else {
            let windows = self.matching_windows(&lower).into_iter().map(Hit::Window);
            windows.chain(self.matching_apps(&lower).into_iter().map(Hit::App)).collect()
        }
    }

    fn hit_row<'a>(&self, hit: Hit<'a>, selected: bool) -> Element<'a, Message> {
        let glyph = |c| container(ui::icon(c, 18.0).color(TEXT_SECONDARY)).center(28).into();
        let (picture, name, about, tag, act): (Element<'a, Message>, String, String, &str, Message) = match hit {
            Hit::Exe(path) => (
                glyph(g::WINDOWS),
                path.rsplit(['/', '\\']).next().unwrap_or(&path).to_string(),
                "Run this Windows program".into(),
                "Windows",
                Message::RunSpotlightSubmit,
            ),
            Hit::Window(w) => (
                glyph(g::WINDOW),
                shorten(&w.title, 60),
                w.app_id.clone(),
                "Open now",
                Message::WindowCommand(format!("focus:{}", w.id)),
            ),
            Hit::App(a) => (
                self.app_icon(a, 28.0),
                a.name.clone(),
                shorten(&a.subtitle, 64),
                kind_of(a),
                Message::LaunchApp(a.command.clone(), a.args.clone()),
            ),
            Hit::File(p) => (
                glyph(if p.is_dir() { g::FOLDER } else { g::FILE }),
                p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                shorten(&p.parent().unwrap_or(p).to_string_lossy(), 64),
                "File",
                open_file_message(p),
            ),
        };
        let end: Element<'a, Message> = if selected { ui::keys("Enter") } else { ui::hint(tag).into() };
        button(
            row![
                picture,
                column![ui::one_line(name).font(MEDIUM).color(TEXT_PRIMARY), ui::one_line(about).size(CAPTION).color(TEXT_MUTED)].spacing(1).width(Length::Fill),
                end,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([7, 10])
        .style(move |t, s| list_row_style(t, s, selected))
        .on_press(act)
        .into()
    }

    /// A line that is always the first and only answer: a result, a question, a command.
    fn answer_row<'a>(glyph: char, words: String, act: Message) -> Element<'a, Message> {
        button(
            row![
                container(ui::icon(glyph, 18.0).color(ACCENT)).center(28),
                ui::one_line(words).font(MEDIUM).color(TEXT_PRIMARY),
                ui::keys("Enter"),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([9, 10])
        .style(|t, s| list_row_style(t, s, true))
        .on_press(act)
        .into()
    }

    fn start_results(&self) -> Element<'_, Message> {
        let raw = self.search_query.trim();
        if let Some(expr) = raw.strip_prefix('=') {
            return match eval_math(expr) {
                Some(ans) => Self::answer_row(g::CHECK, format!("{ans}  (copies the result)"), Message::CopyClip(ans)),
                None => waiting("Type a calculation, for example =12*7.5"),
            };
        }
        if let Some(question) = raw.strip_prefix('?') {
            if question.trim().is_empty() {
                return waiting("Type a question for the AI on this computer.");
            }
            let ask = Self::answer_row(g::SPARKLES, format!("Ask: {}", question.trim()), Message::RunSpotlightSubmit);
            let answer = (!self.quick_ai_answer.is_empty()).then(|| {
                ui::card(
                    column![
                        ui::body(&self.quick_ai_answer).color(TEXT_PRIMARY),
                        ui::with_icon(g::COPY, "Copy").on_press(Message::CopyClip(self.quick_ai_answer.clone())),
                    ]
                    .spacing(10),
                )
            });
            return ui::scroll(column![ask].push_maybe(answer).spacing(8)).into();
        }
        if let Some(cmd) = raw.strip_prefix('>') {
            return if cmd.trim().is_empty() {
                waiting("Type a command. It runs in a terminal.")
            } else {
                Self::answer_row(g::TERMINAL, format!("Run: {}", cmd.trim()), Message::RunSpotlightSubmit)
            };
        }
        let hits = self.hits();
        if hits.is_empty() {
            return if raw.starts_with('/') && raw.len() < 3 {
                waiting("Type at least two letters of a file name.")
            } else {
                ui::empty(g::SEARCH, "Nothing found", "Try fewer letters, or / in front to look for files.")
            };
        }
        let picked = self.picked.min(hits.len() - 1);
        let mut list = column![].spacing(2);
        for (i, hit) in hits.into_iter().enumerate() {
            list = list.push(self.hit_row(hit, i == picked));
        }
        ui::scroll(list).id(scrollable::Id::new(RESULTS_ID)).into()
    }

    pub fn view_start(&self) -> Element<'_, Message> {
        let idle = self.search_query.trim().is_empty();
        let search = container(
            row![
                ui::icon(g::SEARCH, 19.0).color(TEXT_MUTED),
                text_input("Search programs and windows", &self.search_query)
                    .id(text_input::Id::new(SEARCH_ID))
                    .on_input(Message::SearchChanged)
                    .on_submit(Message::RunSpotlightSubmit)
                    .style(bare_input_style)
                    .padding([11, 0])
                    .size(TITLE),
            ]
            .push_maybe((!idle).then(|| ui::icon_button(g::CLOSE, "Clear", Some(Message::SearchChanged(String::new())))))
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([2, 14])
        .style(composer_card_style);

        let body: Element<'_, Message> = if idle {
            let mode = |sign: &'static str, what: &'static str| {
                button(
                    row![ui::keys(sign), text(what).size(CAPTION)].spacing(7).align_y(Alignment::Center),
                )
                .padding([4, 7])
                .style(ghost_style)
                .on_press(Message::SearchChanged(sign.into()))
            };
            let mut grid = column![].spacing(4);
            for chunk in self.apps.chunks(5) {
                let mut r = row![].spacing(4);
                for app in chunk {
                    r = r.push(
                        button(
                            column![
                                self.app_icon(app, 36.0),
                                text(shorten(&app.name, 15))
                                    .size(CAPTION)
                                    .color(TEXT_PRIMARY),
                            ]
                            .spacing(8)
                            .align_x(Alignment::Center)
                            .width(Length::Fill),
                        )
                        .width(Length::FillPortion(1))
                        .padding([11, 4])
                        .style(|t, s| app_tile_style(t, s, false))
                        .on_press(Message::LaunchApp(app.command.clone(), app.args.clone())),
                    );
                }
                for _ in chunk.len()..5 {
                    r = r.push(Space::with_width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
            column![
                row![mode("/", "Files"), mode("=", "Calculate"), mode("?", "Ask AI"), mode(">", "Run a command")].spacing(2),
                ui::scroll(grid),
            ]
            .spacing(8)
            .height(Length::Fill)
            .into()
        } else {
            container(self.start_results()).height(Length::Fill).into()
        };

        let news = self.update_status.has_any_update();
        let open = |cmd: &str, args: Vec<String>| Some(Message::LaunchApp(cmd.into(), args));
        let foot: Element<'_, Message> = if self.toast.is_empty() {
            row![
                ui::icon_button(g::SLIDERS, "Settings", Some(Message::SwitchPanelMode("settings".into()))),
                ui::icon_button(g::FOLDER, "Files", open("/usr/local/bin/vetra-files-launch", vec![])),
                ui::icon_button(g::CROP, "Screenshot", open("/usr/local/bin/koda-snip", vec![])),
                ui::icon_button(g::MIC, "Jarvis", open("/usr/local/bin/vetra-jarvis-hud", vec![])),
                ui::icon_button(g::WINDOWS, "Windows drive", open("/usr/local/bin/koda-winbridge", vec!["open".into()])),
                horizontal_space(),
            ]
            .push_maybe(news.then(|| ui::ghost("Update available").on_press(Message::SwitchPanelMode("update".into()))))
            .push(ui::icon_button(g::LOCK, "Lock", Some(Message::LockScreen)))
            .push(ui::icon_button(g::POWER, "Shut down or restart", Some(Message::SwitchPanelMode("winx".into()))))
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        } else {
            container(ui::body(&self.toast).color(TEXT_PRIMARY)).padding([8, 4]).into()
        };

        column![ui::gutter(search), body, ui::gutter(column![horizontal_rule(1).style(hairline_style), foot].spacing(8))]
            .spacing(10)
            .into()
    }

    // ─── Menus ───

    pub fn view_winx(&self) -> Element<'_, Message> {
        let (restart, restart_msg) = self.guarded(
            "reboot",
            "Restart",
            "Unsaved work will be lost. Press again to restart.",
            Message::SystemPower("reboot".into()),
        );
        let (off, off_msg) = self.guarded(
            "poweroff",
            "Shut down",
            "Unsaved work will be lost. Press again to shut down.",
            Message::SystemPower("poweroff".into()),
        );
        let (out, out_msg) = self.guarded(
            "logout",
            "Log out",
            if vibe_core::prefs::signs_in_automatically() {
                "All programs close and the desktop starts again. Press again."
            } else {
                "All programs close. Press again to log out."
            },
            Message::SystemPower("logout".into()),
        );
        let open = |cmd: &str, args: Vec<String>| Message::LaunchApp(cmd.into(), args);
        column![
            container(ui::hint(self.state(vibe_core::os_label()))).padding([4, 10]).height(Length::Fixed(40.0)),
            menu_row(g::SLIDERS, "Settings", false, Message::SwitchPanelMode("settings".into())),
            menu_row(g::FOLDER, "Files", false, open("/usr/local/bin/vetra-files-launch", vec![])),
            menu_row(g::TERMINAL, "Terminal", false, open("alacritty", vec![])),
            menu_row(g::CPU, "Task manager", false, open("alacritty", vec!["-e".into(), "btm".into()])),
            menu_row(g::WINDOWS, "Windows drive", false, open("/usr/local/bin/koda-winbridge", vec!["open".into()])),
            menu_row(g::HEART_PULSE, "System check", false, terminal("vibe-doctor; read -p 'Press Enter...'")),
            line(),
            menu_row(g::LOCK, "Lock", false, Message::LockScreen),
            menu_row(g::MOON, "Sleep", false, Message::SystemPower("suspend".into())),
            menu_row(g::LOG_OUT, out, false, out_msg),
            menu_row(g::RESTART, restart, false, restart_msg),
            menu_row(g::POWER, off, true, off_msg),
        ]
        .spacing(1)
        .into()
    }

    pub fn view_app_context<'a>(&'a self, app_id: &'a str, win_id: u64, title: &'a str) -> Element<'a, Message> {
        let app = self.apps.iter().find(|a| a.id == app_id);
        let heading = match app {
            Some(a) => a.name.as_str(),
            None if !title.is_empty() => title,
            None => "Window",
        };
        let heading = if self.toast.is_empty() { heading } else { &self.toast };
        let mut menu = column![container(ui::one_line(heading).size(CAPTION).font(SEMIBOLD).color(TEXT_MUTED)).padding([5, 10])].spacing(1);
        if win_id > 0 {
            menu = menu
                .push(menu_row(g::WINDOW, "Show", false, Message::WindowCommand(format!("focus:{win_id}"))))
                .push(menu_row(g::MINUS, "Minimize or restore", false, Message::WindowCommand(format!("toggle:{win_id}"))));
        }
        if let Some(app) = app {
            let open = Message::LaunchApp(app.command.clone(), app.args.clone());
            menu = menu.push(menu_row(g::PLUS, if win_id > 0 { "New window" } else { "Open" }, false, open));
        }
        if win_id > 0 {
            menu = menu.push(menu_row(g::CLOSE, "Close", true, Message::WindowCommand(format!("close:{win_id}"))));
        }
        menu.into()
    }

    // ─── Ports, local AI, clipboard ───

    pub fn view_ports(&self) -> Element<'_, Message> {
        let list: Element<'_, Message> = if self.loading {
            waiting("Looking for servers...")
        } else if self.active_ports.is_empty() {
            ui::empty(g::SERVER, "No servers are running", "Start a development server, and it shows up here with its address.")
        } else {
            let rows = self
                .active_ports
                .iter()
                .map(|p| {
                    let (share, share_msg) = self.guarded(
                        &format!("share-{}", p.port),
                        "Share",
                        "Anyone with the link can open this server from the internet. Press again to share.",
                        Message::SharePort(p.port),
                    );
                    let (end, end_msg) = self.guarded(
                        &format!("kill-{}", p.port),
                        "End",
                        "This ends the program behind the port. Press again to end it.",
                        Message::KillPort(p.port),
                    );
                    ui::setting(
                        p.label.as_str(),
                        p.url.as_str(),
                        row![
                            ui::secondary("Open").on_press(Message::OpenPort(p.url.clone())),
                            ui::ghost(share).on_press(share_msg),
                            ui::danger(end).on_press(end_msg),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                })
                .collect();
            ui::scroll(ui::group(rows)).into()
        };
        let count = match self.active_ports.len() {
            0 => String::new(),
            1 => "1 server on this computer".into(),
            n => format!("{n} servers on this computer"),
        };
        column![ui::panel_header("Running servers", self.state(count), Message::Dismiss), list].spacing(12).into()
    }

    pub fn view_ai(&self) -> Element<'_, Message> {
        let key = |name: &'static str, ok: bool| {
            ui::status(if ok { SUCCESS } else { TEXT_DISABLED }, format!("{name} key {}", if ok { "found" } else { "missing" }))
        };
        let models: Element<'_, Message> = if self.loading {
            waiting("Looking for models...")
        } else if self.ai_radar.ollama_models.is_empty() {
            ui::empty(g::CPU, "No model on this computer yet", "Download one below. It then works without the internet.")
        } else {
            let mut list = column![].spacing(2);
            for m in &self.ai_radar.ollama_models {
                let used = self.ai_selected_model.as_deref() == Some(m.name.as_str());
                let state = format!("{:.1} GB{}", m.size_gb, if m.loaded { " · in memory" } else { "" });
                list = list.push(
                    row![
                        button(
                            row![
                                column![ui::one_line(&m.name).font(MEDIUM).color(TEXT_PRIMARY), ui::hint(state)].spacing(1).width(Length::Fill),
                            ]
                            .push_maybe(used.then(|| ui::icon(g::CHECK, 16.0).color(ACCENT)))
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([6, 10])
                        .style(|t, s| list_row_style(t, s, false))
                        .on_press(Message::AiModelSelect(m.name.clone())),
                        ui::icon_button(g::TERMINAL, "Chat in a terminal", Some(Message::RunOllamaModel(m.name.clone()))),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
            container(ui::scroll(list)).height(Length::Fill).padding(4).style(card_style).into()
        };

        let answer = (!self.ai_chat_answer.is_empty()).then(|| {
            ui::card(
                column![
                    ui::scroll(ui::body(&self.ai_chat_answer).color(TEXT_PRIMARY)),
                    ui::with_icon(g::COPY, "Copy").on_press(Message::CopyClip(self.ai_chat_answer.clone())),
                ]
                .spacing(8),
            )
            .height(Length::FillPortion(2))
        });

        let mut get = row![ui::hint("Download:")].spacing(6).align_y(Alignment::Center);
        for (size, model) in [
            ("Small, 1 GB", "qwen2.5-coder:1.5b"),
            ("Medium, 2 GB", "qwen2.5-coder:3b"),
            ("Large, 5 GB", "qwen2.5-coder:7b"),
        ] {
            get = get.push(ui::ghost(size).on_press(Message::PullOllamaModel(model.into())));
        }

        let state = if self.loading {
            "Checking..."
        } else if self.ai_radar.ollama_online {
            "The AI on this computer is running."
        } else {
            "The AI on this computer is not running."
        };
        let body = column![container(models).height(Length::FillPortion(1))]
        .push_maybe(answer)
        .push(
            row![
                ui::field("Ask something", &self.ai_chat_input)
                    .on_input(Message::AiPromptChanged)
                    .on_submit(Message::AiPromptSubmit),
                ui::primary(if self.ai_chat_busy { "Thinking..." } else { "Ask" })
                    .on_press_maybe((!self.ai_chat_busy && !self.ai_chat_input.trim().is_empty()).then_some(Message::AiPromptSubmit)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .push(get)
        .push(horizontal_rule(1).style(hairline_style))
        .push(
            row![
                column![
                    key("Claude", self.ai_radar.anthropic_key),
                    key("Gemini", self.ai_radar.gemini_key),
                    key("OpenAI", self.ai_radar.openai_key),
                ]
                .spacing(3)
                .width(Length::Fill),
                ui::with_icon(g::SPARKLES, "Open AI Studio")
                    .on_press(Message::LaunchApp("/usr/local/bin/vetra-ai-studio".into(), vec![])),
            ]
            .align_y(Alignment::Center),
        )
        .spacing(10);
        column![ui::panel_header("Local AI", self.state(state.into()), Message::Dismiss), ui::gutter(body)]
            .spacing(12)
            .into()
    }

    pub fn view_clip(&self) -> Element<'_, Message> {
        let list: Element<'_, Message> = if self.loading {
            waiting("Reading the clipboard...")
        } else if self.clipboard_history.is_empty() {
            ui::empty(g::CLIPBOARD, "Nothing copied yet", "Everything you copy is kept here, so that you can use it again.")
        } else {
            let mut list = column![].spacing(6);
            for item in &self.clipboard_history {
                let pinned = item.pinned;
                let picture = item.image_path().map(|p| image(p).height(Length::Fixed(54.0)));
                let mut actions = row![].spacing(0).align_y(Alignment::Center);
                if item.looks_like_error {
                    actions = actions.push(ui::ghost("Explain").on_press(Message::ExplainClip(item.text.clone())));
                }
                actions = actions
                    .push(ui::named(
                        button(container(ui::icon(g::PIN, 17.0).color(if pinned { ACCENT } else { TEXT_SECONDARY })).center(32))
                            .padding(0)
                            .style(ghost_style)
                            .on_press(Message::PinClip(item.clone(), !pinned)),
                        if pinned { "Do not keep" } else { "Keep" },
                    ))
                    .push(ui::icon_danger(g::TRASH, "Delete", Some(Message::DeleteClip(item.clone()))));
                list = list.push(
                    container(
                        row![
                            button(
                                row![]
                                    .push_maybe(picture)
                                    .push(ui::body(&item.preview).color(TEXT_PRIMARY))
                                    .spacing(10)
                                    .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([9, 11])
                            .style(|t, s| list_row_style(t, s, false))
                            .on_press(Message::CopyEntry(item.clone())),
                            actions,
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding { right: 6.0, ..Padding::ZERO })
                    .style(card_style),
                );
            }
            ui::scroll(list).into()
        };
        let (clear, clear_msg) = self.guarded(
            "clear-clipboard",
            "Clear",
            "Press again to delete everything that is not kept.",
            Message::ClearClipboard,
        );
        let full = !self.clipboard_history.is_empty();
        column![
            ui::panel_header(
                "Clipboard",
                self.state(if full { "Press an entry to copy it again.".into() } else { String::new() }),
                Message::Dismiss
            ),
            container(list).height(Length::Fill),
        ]
        .push_maybe(full.then(|| ui::gutter(row![horizontal_space(), ui::danger(clear).on_press(clear_msg)])))
        .spacing(12)
        .into()
    }

    // ─── Control center ───

    pub fn view_quick_settings(&self) -> Element<'_, Message> {
        let c = &self.sys_controls;
        let tile = |glyph: char, name: &'static str, state: String, on: bool, act: Message| {
            button(
                row![
                    ui::icon(glyph, 19.0).color(if on { ACCENT } else { TEXT_SECONDARY }),
                    column![ui::one_line(name).font(MEDIUM).color(TEXT_PRIMARY), ui::one_line(state).size(CAPTION).color(TEXT_MUTED).color(TEXT_SECONDARY)].spacing(1),
                ]
                .spacing(11)
                .align_y(Alignment::Center),
            )
            .width(Length::FillPortion(1))
            .padding([9, 12])
            .style(move |t, s| button::Style { border: iced::Border { radius: R_CARD.into(), ..choice_style(t, s, on).border }, ..choice_style(t, s, on) })
            .on_press(act)
        };
        let on_off = |on: bool| if on { "On".to_string() } else { "Off".to_string() };
        let focus = c.focus_remaining.is_some();
        let tiles = column![
            row![
                tile(g::BELL_OFF, "Do not disturb", on_off(c.dnd), c.dnd, Message::ToggleDnd),
                tile(g::MOON, "Night light", on_off(c.night_light), c.night_light, Message::ToggleNightLight),
            ]
            .spacing(8),
            row![
                tile(
                    g::CLOCK,
                    "Focus",
                    c.focus_remaining.clone().map_or("25 minutes".into(), |t| format!("{t} left")),
                    focus,
                    Message::ToggleFocus
                ),
                tile(g::BLUETOOTH, "Bluetooth", "Devices".into(), false, Message::LaunchApp("blueman-manager".into(), vec![])),
            ]
            .spacing(8),
        ]
        .spacing(8);

        let percent = |n: u8| ui::hint(format!("{n}%")).width(Length::Fixed(36.0)).align_x(Alignment::End);
        let sliders = ui::card(
            column![
                row![
                    ui::icon_button(
                        if c.muted { g::VOLUME_OFF } else { g::VOLUME },
                        if c.muted { "Turn the sound on" } else { "Mute" },
                        Some(Message::ToggleMute)
                    ),
                    slider(0..=150, c.volume_percent, Message::VolumeSlide).style(slider_style),
                    percent(c.volume_percent),
                    ui::icon_button(g::CHEVRON_RIGHT, "Sound settings", Some(Message::SwitchPanelMode("settings:sound".into()))),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    ui::named(ui::icon_face(g::SUN), "Brightness"),
                    slider(5..=100, c.brightness_percent.max(5), Message::BrightnessSlide).style(slider_style),
                    percent(c.brightness_percent),
                    Space::with_width(32),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(2),
        )
        .padding([6, 8]);

        let mut middle = column![tiles, sliders].spacing(12);
        if let Some(np) = &c.now_playing {
            middle = middle.push(
                ui::card(
                    row![
                        column![ui::one_line(&np.title).font(MEDIUM).color(TEXT_PRIMARY), ui::one_line(&np.artist).size(CAPTION).color(TEXT_MUTED)].spacing(1).width(Length::Fill),
                        ui::icon_button(g::SKIP_BACK, "Previous", Some(Message::MediaAction("previous".into()))),
                        ui::icon_button(
                            if np.playing { g::PAUSE } else { g::PLAY },
                            if np.playing { "Pause" } else { "Play" },
                            Some(Message::MediaAction("play-pause".into()))
                        ),
                        ui::icon_button(g::SKIP_NEXT, "Next", Some(Message::MediaAction("next".into()))),
                    ]
                    .spacing(2)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12]),
            );
        }
        middle = middle.push(self.view_wifi()).push(
            column![ui::section("Power mode"), self.power_modes()].spacing(8),
        );

        let gpu = match &self.snapshot.gpu {
            Some(gpu) => format!("{}, {} °C", shorten(&gpu.name, 24), gpu.temp_c),
            None => vibe_core::telemetry::graphics_maker().into(),
        };
        let load = format!(
            "Processor {:.0}% · Memory {:.1} of {:.0} GB",
            self.snapshot.cpu_percent,
            self.snapshot.used_ram_mb as f32 / 1024.0,
            self.snapshot.total_ram_mb as f32 / 1024.0
        );
        middle = middle.push(
            ui::card(
                row![
                    column![ui::hint(load).color(TEXT_SECONDARY), ui::hint(gpu)].spacing(2).width(Length::Fill),
                    ui::icon_button(g::CPU, "Task manager", Some(Message::LaunchApp("alacritty".into(), vec!["-e".into(), "btm".into()]))),
                ]
                .align_y(Alignment::Center),
            )
            .padding([8, 12]),
        );

        let (restart, restart_msg) = self.guarded(
            "reboot",
            "Restart",
            "Unsaved work will be lost. Press again to restart.",
            Message::SystemPower("reboot".into()),
        );
        let (off, off_msg) = self.guarded(
            "poweroff",
            "Shut down",
            "Unsaved work will be lost. Press again to shut down.",
            Message::SystemPower("poweroff".into()),
        );
        let battery = c.battery.as_ref().map(|b| {
            format!("Battery {}%{}", b.percent, if b.charging { ", charging" } else { "" })
        });
        column![
            ui::panel_header("Control center", self.state(battery.unwrap_or_default()), Message::Dismiss),
            ui::scroll(middle),
            ui::gutter(row![
                ui::icon_button(g::SLIDERS, "Settings", Some(Message::SwitchPanelMode("settings".into()))),
                ui::icon_button(g::LOCK, "Lock", Some(Message::LockScreen)),
            ]
            .push_maybe(
                self.update_status
                    .has_any_update()
                    .then(|| ui::icon_button(g::DOWNLOAD, "An update is available", Some(Message::SwitchPanelMode("update".into()))))
            )
            .push(horizontal_space())
            .push(ui::ghost(restart).on_press(restart_msg))
            .push(ui::danger(off).on_press(off_msg))
            .spacing(4)
            .align_y(Alignment::Center)),
        ]
        .spacing(12)
        .into()
    }

    pub fn power_modes(&self) -> Element<'_, Message> {
        let now = self.sys_controls.power_profile.as_str();
        ui::segmented(
            [("Save power", "power-saver"), ("Balanced", "balanced"), ("Fast", "performance")]
                .map(|(name, id)| (name, now == id, Message::SetPowerProfile(id.into()))),
        )
    }

    /// The networks in reach, and the password question for a new one.
    pub fn view_wifi(&self) -> Element<'_, Message> {
        let c = &self.sys_controls;
        let head = row![
            ui::section(c.active_wifi.as_ref().map_or("Wi-Fi: not connected".to_string(), |n| format!("Wi-Fi: {n}")))
                .width(Length::Fill),
            ui::icon_button(g::REFRESH, "Look for networks", Some(Message::RescanWifi)),
            ui::icon_button(g::SLIDERS, "Network settings", Some(Message::LaunchApp("nm-connection-editor".into(), vec![]))),
        ]
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = if let Some(ssid) = &self.wifi_prompt_ssid {
            ui::card(
                column![
                    ui::label(format!("Password for {ssid}")),
                    ui::field("Password", &self.wifi_password)
                        .secure(true)
                        .on_input(Message::WifiPassChanged)
                        .on_submit(Message::SubmitWifiConnect),
                    row![
                        horizontal_space(),
                        ui::secondary("Cancel").on_press(Message::CancelWifiPass),
                        ui::primary("Connect")
                            .on_press_maybe((!self.wifi_password.is_empty()).then_some(Message::SubmitWifiConnect)),
                    ]
                    .spacing(8),
                ]
                .spacing(10),
            )
            .into()
        } else if self.loading {
            waiting("Looking for networks...")
        } else if c.networks.is_empty() {
            ui::card(ui::hint("No network in reach. Press the arrow above to look again.")).into()
        } else {
            let mut list = column![].spacing(2);
            for net in &c.networks {
                let active = net.active;
                let locked = !net.security.trim().is_empty() && net.security.trim() != "--";
                list = list.push(
                    button(
                        row![
                            ui::icon(g::WIFI, 16.0).color(if active { ACCENT } else { TEXT_MUTED }),
                            ui::one_line(&net.ssid).size(BODY).font(if active { MEDIUM } else { INTER }),
                        ]
                        .push_maybe(locked.then(|| ui::icon(g::LOCK, 13.0).color(TEXT_MUTED)))
                        .push(ui::hint(if active { "Connected".to_string() } else { net.signal.clone() }))
                        .spacing(9)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(|t, s| list_row_style(t, s, false))
                    .on_press(Message::SelectWifi(net.ssid.clone(), net.security.clone())),
                );
            }
            ui::card(list).padding(4).into()
        };
        column![head, body].spacing(4).into()
    }
}

#[cfg(test)]
mod tests {
    use super::step_line;

    #[test]
    fn arrow_keys_go_round_the_list() {
        assert_eq!(step_line(0, 1, 3), 1);
        assert_eq!(step_line(2, 1, 3), 0);
        assert_eq!(step_line(0, -1, 3), 2);
        assert_eq!(step_line(9, 1, 3), 0, "the list became shorter");
        assert_eq!(step_line(0, 1, 0), 0);
    }
}
