//! What AI Studio shows: chats, Jarvis, memory, models and accounts. The work is in ai_studio.rs.

use super::*;
use iced::widget::{button, column, container, horizontal_space, row, text, text_input, Space};
use ui::glyphs as g;
use ui::Pick;

const SIDEBAR: f32 = 248.0;
const MODES: [(AgentMode, &str, &str); 4] = [
    (AgentMode::Chat, "Chat", "Only talks. Changes nothing on this computer."),
    (AgentMode::Agentic, "Agent", "Writes files, runs commands and starts servers in the folder."),
    (AgentMode::Advisor, "Plan first", "A strong model makes the plan, then the chosen model builds it."),
    (AgentMode::MultiAgent, "Team", "One plans, one builds, one checks."),
];
const LOCAL_MODELS: [(&str, &str, &str); 3] = [
    ("qwen2.5-coder:1.5b", "Qwen, small", "Quick answers, also on older computers."),
    ("qwen2.5-coder:3b", "Qwen, medium", "A good start for most computers."),
    ("qwen2.5-coder:7b", "Qwen, large", "Better answers. Needs a graphics card with about 6 GB."),
];
const CATEGORIES: [&str; 6] = ["Profile", "Preferences", "Projects", "Knowledge", "People", "Daily"];
const PACES: [(&str, &str); 4] = [("Calm", "-4%"), ("Normal", "+0%"), ("Lively", "+6%"), ("Fast", "+14%")];

fn mode_name(mode: &AgentMode) -> &'static str {
    MODES.iter().find(|m| m.0 == *mode).map_or("Chat", |m| m.1)
}

fn picks<'a>(items: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<Pick> {
    items.into_iter().map(|(id, name)| Pick { id: id.into(), name: name.into() }).collect()
}

/// A field with its name above it.
fn named_field<'a>(
    name: &'a str,
    example: &str,
    value: &str,
    secret: bool,
    share: u16,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    column![ui::hint(name).color(TEXT_SECONDARY), ui::framed(ui::field(example, value).secure(secret).on_input(on_input))]
        .spacing(5)
        .width(Length::FillPortion(share))
        .into()
}

impl AiStudio {
    pub fn view(&self) -> Element<'_, Message> {
        let Some(active) = self.active_session() else {
            return container(ui::empty(g::MESSAGE, "Opening AI Studio...", "")).style(canvas_style).into();
        };
        let page: Element<'_, Message> = if self.show_harness {
            self.view_accounts()
        } else if self.show_jarvis {
            self.view_jarvis()
        } else if self.show_memory {
            self.view_memory()
        } else {
            self.view_chat(active)
        };
        container(row![self.view_sidebar(), container(page).width(Length::Fill)].spacing(14))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(12)
            .style(canvas_style)
            .into()
    }

    /// A button in the form of a bin that asks once more before it deletes.
    fn bin<'a>(&self, what: &str, name: &'a str, note: &str, act: Message) -> Element<'a, Message> {
        if self.armed.as_deref() == Some(what) {
            ui::danger("Press again").on_press(act).into()
        } else {
            ui::icon_danger(g::TRASH, name, Some(Message::Arm(what.into(), note.into())))
        }
    }

    fn view_sidebar(&self) -> Element<'_, Message> {
        let in_chat = !self.show_harness && !self.show_jarvis && !self.show_memory;
        let heading = |name| container(ui::section(name)).padding(Padding { top: 10.0, bottom: 4.0, left: 10.0, right: 0.0 });

        let mut chats = column![].spacing(1);
        for s in &self.sessions {
            let here = in_chat && s.id == self.active_id;
            let bin = self.bin(
                &format!("chat-{}", s.id),
                "Delete this chat",
                "This deletes the chat for good. Press again to delete it.",
                Message::DeleteSession(s.id.clone()),
            );
            chats = chats.push(
                row![
                    container(ui::nav(g::MESSAGE, s.title.as_str(), here, Message::SelectSession(s.id.clone()))).width(Length::Fill),
                    bin,
                ]
                .align_y(Alignment::Center),
            );
        }

        let servers = (!self.servers.is_empty()).then(|| {
            let mut list = column![heading("Servers")].spacing(1);
            for srv in &self.servers {
                list = list.push(
                    row![
                        container(ui::status(SUCCESS, format!("Port {}", srv.port))).padding([0, 10]).width(Length::Fill),
                        ui::icon_button(g::EXTERNAL, "Open in the browser", Some(Message::OpenUrl(srv.url.clone()))),
                        ui::icon_danger(g::STOP, "End this server", Some(Message::StopServer(srv.port))),
                    ]
                    .align_y(Alignment::Center),
                );
            }
            list
        });

        container(
            column![
                row![
                    container(ui::title("AI Studio")).padding([0, 10]).width(Length::Fill),
                    ui::with_icon(g::PLUS, "New chat").on_press_maybe((!self.busy && !self.listening).then_some(Message::NewSession)),
                ]
                .align_y(Alignment::Center),
                Space::with_height(8),
                ui::nav(g::MIC, "Jarvis", self.show_jarvis, Message::ToggleJarvisView),
                ui::nav(g::DATABASE, "Memory", self.show_memory, Message::ToggleMemoryView),
                ui::nav(g::KEY, "Models and accounts", self.show_harness, Message::ToggleHarnessView),
                heading("Chats"),
                ui::scroll(chats),
            ]
            .push_maybe(servers)
            .spacing(1),
        )
        .width(Length::Fixed(SIDEBAR))
        .height(Length::Fill)
        .padding(Padding { right: 6.0, ..Padding::new(10.0) })
        .style(rail_style)
        .into()
    }

    fn note(&self) -> Option<Element<'_, Message>> {
        (!self.status_note.is_empty()).then(|| ui::hint(self.status_note.as_str()).into())
    }

    /// Name of the page, what happened last, and what one can do with the whole page.
    fn page<'a>(&'a self, name: &'a str, end: Option<Element<'a, Message>>, content: Element<'a, Message>) -> Element<'a, Message> {
        column![
            ui::gutter(
                row![column![ui::display(name)].push_maybe(self.note()).spacing(3).width(Length::Fill)]
                    .push_maybe(end)
                    .spacing(12)
                    .align_y(Alignment::Center)
            ),
            content,
        ]
        .spacing(16)
        .padding(Padding { top: 6.0, left: 6.0, ..Padding::ZERO })
        .into()
    }

    // ─── Models and accounts ───

    fn view_accounts(&self) -> Element<'_, Message> {
        let h = &self.harness;
        let sign_in = |name: &'static str, about: &'static str, id: &'static str| {
            ui::setting(name, about, ui::secondary("Sign in").on_press(Message::CliLogin(id.into())))
        };
        let subscriptions = vec![
            sign_in("Claude Code", "With your Claude plan", "claude"),
            sign_in("Gemini", "With your Google account", "gemini"),
            sign_in("Codex", "With your ChatGPT plan", "codex"),
            sign_in("OpenCode", "Choose the service in its own window", "opencode"),
        ];

        let mut local: Vec<Element<'_, Message>> = LOCAL_MODELS
            .iter()
            .map(|(id, name, about)| {
                let here = self.ai_radar.ollama_models.iter().any(|m| m.name == *id);
                let end: Element<'_, Message> = if here {
                    ui::status(SUCCESS, "On this computer")
                } else {
                    ui::with_icon(g::DOWNLOAD, "Download").on_press(Message::PullModel((*id).into())).into()
                };
                ui::setting(*name, *about, end)
            })
            .collect();
        local.push(ui::setting(
            "Look again",
            "After a download, or when a model is missing in the list",
            ui::with_icon(g::REFRESH, "Look again").on_press(Message::RefreshEnv),
        ));

        let advisor = if h.advisor_provider.is_empty() { "auto" } else { h.advisor_provider.as_str() };
        let advisors = ui::select(
            picks([
                ("auto", "The strongest one I have"),
                ("anthropic", "Claude"),
                ("gemini", "Gemini"),
                ("openai", "OpenAI"),
                ("openrouter", "OpenRouter"),
                ("claude-cli", "Claude Code"),
                ("ollama", "On this computer"),
            ]),
            advisor,
            "Choose",
            |p| Message::SetAdvisorProvider(p.id),
        );

        let key_row = |name: &'static str,
                       start: &'static str,
                       key: &str,
                       on_key: fn(String) -> Message,
                       model: &str,
                       on_model: fn(String) -> Message|
         -> Element<'_, Message> {
            row![
                named_field(name, start, key, true, 2, on_key),
                named_field("Model", "Name of the model", model, false, 1, on_model),
            ]
            .spacing(10)
            .into()
        };
        let keys = vec![
            key_row("Claude (Anthropic)", "sk-ant-...", &h.anthropic_key, Message::AnthropicKeyChanged, &h.anthropic_model, Message::AnthropicModelChanged),
            key_row("Gemini (Google)", "AIza...", &h.gemini_key, Message::GeminiKeyChanged, &h.gemini_model, Message::GeminiModelChanged),
            key_row("OpenAI", "sk-...", &h.openai_key, Message::OpenAiKeyChanged, &h.openai_model, Message::OpenAiModelChanged),
            key_row("OpenRouter", "sk-or-...", &h.openrouter_key, Message::OpenRouterKeyChanged, &h.openrouter_model, Message::OpenRouterModelChanged),
            row![
                named_field("Another service, its address", "https://api.example.com/v1", &h.custom_base_url, false, 2, Message::CustomUrlChanged),
                named_field("Key", "", &h.custom_key, true, 1, Message::CustomKeyChanged),
                named_field("Model", "Name of the model", &h.custom_model, false, 1, Message::CustomModelChanged),
            ]
            .spacing(10)
            .into(),
        ];

        let limit = match h.monthly_token_limit {
            0 => String::new(),
            n => n.to_string(),
        };
        let safety = vec![
            ui::setting(
                "Keep the AI inside its folder",
                if h.agent_sandbox {
                    "Its commands can change only the project folder. Your other files stay hidden."
                } else {
                    "Off: its commands can read and change everything you can."
                },
                ui::switch(h.agent_sandbox, Message::ToggleSandbox),
            ),
            row![
                named_field("More folders it may use, separated by commas", "~/Documents/designs", &h.sandbox_extra, false, 2, Message::SandboxExtraChanged),
                named_field("Tokens a month for online models", "No limit", &limit, false, 1, Message::TokenLimitChanged),
            ]
            .spacing(10)
            .into(),
            ui::hint(self.usage_line.as_str()).into(),
        ];

        let content = ui::scroll(
            column![
                ui::titled("Sign in with a plan you already pay for", subscriptions),
                ui::titled("Models on this computer", local),
                ui::titled(
                    "Second opinion",
                    vec![ui::setting("Who plans and checks", "Used by the ways of working \"Plan first\" and \"Team\"", advisors)]
                ),
                column![
                    ui::titled("Keys for online models", keys),
                    ui::hint("Kept on this computer, where only you can read them. Claude Code, Aider and VS Code get them too."),
                ]
                .spacing(8),
                ui::titled("Safety and limits", safety),
            ]
            .spacing(22),
        );
        self.page("Models and accounts", Some(ui::primary("Save").on_press(Message::SaveHarness).into()), content.into())
    }

    // ─── Jarvis ───

    fn view_jarvis(&self) -> Element<'_, Message> {
        let orb_mode = if self.listening {
            OrbMode::Listening
        } else if self.busy {
            OrbMode::Thinking
        } else {
            OrbMode::from_str(&read_jarvis_live_state().mode)
        };
        let hello = ui::card(
            row![
                JarvisOrb::view(self.orb_phase, self.orb_level, orb_mode, 150.0),
                column![
                    ui::title("Talk to your computer"),
                    text("It controls the computer, keeps reminders, answers questions and builds things. Ask it: what can you do?").size(BODY).color(TEXT_SECONDARY),
                    row![
                        ui::primary("Open Jarvis").on_press(Message::LaunchJarvisHud(false)),
                        ui::secondary("Keep listening").on_press(Message::LaunchJarvisHud(true)),
                        ui::secondary("Speak into the chat").on_press(Message::StartVoiceListen),
                    ]
                    .spacing(8),
                    row![ui::keys("Win + J"), ui::hint("opens Jarvis from anywhere")].spacing(8).align_y(Alignment::Center),
                ]
                .spacing(12)
                .width(Length::Fill),
            ]
            .spacing(18)
            .align_y(Alignment::Center),
        );

        let mic = &self.mic_status;
        let about_mic = if mic.detail.is_empty() { "Not checked yet" } else { mic.detail.as_str() };
        let hearing: Element<'_, Message> = match self.better_hearing {
            Some(true) => ui::status(SUCCESS, "In use"),
            Some(false) => ui::status(ACCENT, "Downloading..."),
            None => ui::with_icon(g::DOWNLOAD, "Download").on_press(Message::GetBetterHearing).into(),
        };
        let listening = vec![
            ui::setting(
                "Microphone",
                about_mic,
                row![
                    ui::status(if mic.ready { SUCCESS } else { WARNING }, if mic.ready { "Ready" } else { "Not ready" }),
                    ui::secondary("Check").on_press(Message::CheckMic),
                    ui::secondary("Repair").on_press(Message::FixMic),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ),
            ui::setting(
                "I speak",
                "The right language makes it hear better",
                ui::select(picks(vibe_core::jarvis::SPOKEN_LANGUAGES), self.jarvis.language(), "Choose", |p| {
                    let known = vibe_core::jarvis::SPOKEN_LANGUAGES.iter().find(|(code, _)| *code == p.id);
                    Message::SetSpokenLanguage(known.map_or("auto", |(code, _)| code))
                }),
            ),
            ui::setting("More accurate hearing", "A bigger speech model, 490 MB. It is about as quick.", hearing),
        ];

        let pace = PACES.iter().map(|(name, rate)| (*name, self.jarvis.rate == *rate, Message::SetJarvisRate((*rate).into())));
        let speaking = vec![
            ui::setting(
                "Voice",
                "",
                row![
                    ui::select(picks(VOICE_PRESETS.iter().copied()), &self.jarvis.voice, "Choose", |p| Message::SetJarvisVoice(p.id)),
                    ui::with_icon(g::PLAY, "Listen").on_press(Message::TestJarvisVoice),
                    ui::icon_button(g::STOP, "Stop speaking", Some(Message::StopVoice)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ),
            ui::setting("Pace", "", container(ui::segmented(pace)).width(Length::Fixed(340.0))),
            ui::setting(
                "Read answers aloud",
                "Also the answers in the chat",
                ui::switch(self.jarvis.auto_speak, Message::ToggleAutoSpeak),
            ),
        ];
        let mut names: Vec<(String, String)> =
            [("", "Nothing"), ("sir", "Sir"), ("ma'am", "Ma'am"), ("boss", "Boss")].map(|(id, n)| (id.to_string(), n.to_string())).into();
        let address = self.jarvis.address();
        if !names.iter().any(|(id, _)| id == address) {
            names.push((address.into(), address.into()));
        }
        let mut talkers = vec![("auto", "The quickest"), ("same", "The same as for work")];
        if !talkers.iter().any(|(id, _)| *id == self.jarvis.talk_model()) {
            talkers.push((self.jarvis.talk_model(), self.jarvis.talk_model()));
        }
        let manner = vec![
            ui::setting(
                "Model for conversation",
                "A small model talks, the one of the chat does the work. It never goes to a provider that you have not chosen.",
                ui::select(picks(talkers.into_iter()), self.jarvis.talk_model(), "Choose", |p| Message::SetTalkModel(p.id)),
            ),
            ui::setting(
                "It calls you",
                "For another name, say: call me, and the name",
                ui::select(picks(names.iter().map(|(a, b)| (a.as_str(), b.as_str()))), address, "Choose", |p| Message::SetAddress(p.id)),
            ),
            ui::setting(
                "Your city",
                "For the weather in the morning briefing. The name of the city goes to open-meteo.com.",
                container(ui::framed(ui::field("Not set", self.jarvis.extra.get("city").and_then(|c| c.as_str()).unwrap_or("")).on_input(Message::SetCity)))
                    .width(Length::Fixed(220.0)),
            ),
        ];
        let more = vec![ui::setting(
            "Jarvis in the terminal",
            "The same helper in a text window",
            ui::secondary("Open").on_press(Message::LaunchJarvisTerminal(false)),
        )];
        let content = ui::scroll(
            column![hello, ui::titled("Hearing", listening), ui::titled("Speaking", speaking), ui::titled("You", manner), ui::titled("More", more)].spacing(22),
        );
        self.page("Jarvis", None, content.into())
    }

    // ─── Memory ───

    fn view_memory(&self) -> Element<'_, Message> {
        let add = ui::card(
            column![
                ui::label("Something the AI should always know"),
                row![
                    ui::field("Name", &self.mem_new_title).on_input(Message::MemoryTitleChanged).width(Length::FillPortion(1)),
                    ui::field("For example: my website is built with Laravel", &self.mem_new_fact)
                        .on_input(Message::MemoryFactChanged)
                        .on_submit(Message::SaveMemoryNote)
                        .width(Length::FillPortion(2)),
                    ui::select(
                        picks(CATEGORIES[..5].iter().map(|c| (*c, *c))),
                        &self.mem_new_cat,
                        "Kind",
                        |p| Message::MemoryNewCategoryChanged(p.id)
                    ),
                    ui::primary("Remember")
                        .on_press_maybe((!self.mem_new_fact.trim().is_empty()).then_some(Message::SaveMemoryNote)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        );

        let q = self.mem_search.to_lowercase();
        let all = self.mem_cat_filter.eq_ignore_ascii_case("All");
        let notes: Vec<Element<'_, Message>> = self
            .memories
            .iter()
            .filter(|n| all || n.category.eq_ignore_ascii_case(&self.mem_cat_filter))
            .filter(|n| q.is_empty() || n.title.to_lowercase().contains(&q) || n.content.to_lowercase().contains(&q))
            .map(|n| {
                let protected = matches!(n.rel_path.as_str(), "00-Profile.md" | "01-Preferences.md");
                let bin = (!protected).then(|| {
                    self.bin(
                        &format!("note-{}", n.rel_path),
                        "Delete this note",
                        "This deletes the note for good. Press again to delete it.",
                        Message::DeleteMemoryNote(n.rel_path.clone()),
                    )
                });
                let mut about = n.updated.clone();
                for t in &n.tags {
                    about += &format!("  #{t}");
                }
                row![column![
                    row![ui::label(n.title.as_str()), ui::badge(n.category.as_str())].spacing(8).align_y(Alignment::Center),
                    text(&n.preview).size(BODY).color(TEXT_SECONDARY),
                    ui::hint(about),
                ]
                .spacing(4)
                .width(Length::Fill)]
                .push_maybe(bin)
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
            })
            .collect();
        let list: Element<'_, Message> = if !notes.is_empty() {
            ui::group(notes)
        } else if q.is_empty() && all {
            ui::empty(g::DATABASE, "Nothing remembered yet", "Write something above, or tell Jarvis: \"remember that ...\"")
        } else {
            ui::empty(g::SEARCH, "Nothing found", "Try another word, or show all kinds.")
        };

        let mut kinds = picks([("All", "All kinds")]);
        kinds.extend(picks(CATEGORIES.iter().map(|c| (*c, *c))));
        let content = column![
            ui::gutter(add),
            ui::gutter(
                row![
                    ui::section(format!("{} notes", self.vault_stats.total_notes)),
                    horizontal_space(),
                    ui::field("Search the notes", &self.mem_search).on_input(Message::MemorySearchChanged).width(Length::Fixed(240.0)),
                    ui::select(kinds, &self.mem_cat_filter, "All kinds", |p| Message::MemoryCategoryChanged(p.id)),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
            ),
            ui::scroll(list),
        ]
        .spacing(14);
        let open = ui::with_icon(g::EXTERNAL, "Open in Obsidian").on_press(Message::OpenObsidianVault);
        self.page("Memory", Some(open.into()), content.into())
    }

    // ─── Chat ───

    fn view_chat<'a>(&'a self, active: &'a ChatSession) -> Element<'a, Message> {
        let head = container(
            row![
                column![ui::one_line(active.title.as_str()).size(TITLE).font(SEMIBOLD).color(TEXT_PRIMARY)].push_maybe(self.note()).spacing(2).width(Length::Fill),
                container(ui::framed(ui::field("Folder", &active.workspace).on_input(Message::WorkspaceChanged))).width(Length::Fixed(250.0)),
                ui::icon_button(g::FOLDER, "Open the folder of this chat", Some(Message::OpenWorkspace)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding { top: 4.0, left: 6.0, ..Padding::ZERO });

        let feed: Element<'_, Message> =
            if active.messages.is_empty() && !self.busy { self.view_start(active) } else { self.view_feed(active) };
        column![head, container(feed).height(Length::Fill)]
            .push_maybe((!self.staged_files.is_empty()).then(|| self.view_waiting()))
            .push_maybe(self.preview.as_ref().map(|(rel, diff)| view_diff(rel, diff)))
            .push(self.view_composer(active))
            .spacing(12)
            .into()
    }

    fn view_start<'a>(&'a self, active: &'a ChatSession) -> Element<'a, Message> {
        let idea = |glyph, words: &'static str, message: Message| {
            button(
                row![ui::icon(glyph, 18.0).color(ACCENT), text(words).size(BODY).width(Length::Fill)]
                    .spacing(11)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([13, 14])
            .style(secondary_style)
            .on_press(message)
        };
        let how = MODES.iter().find(|m| m.0 == active.mode).map_or("", |m| m.2);
        let no_model = self.harness_models.is_empty().then(|| {
            ui::card(ui::setting(
                "There is no model yet",
                "Download one to this computer, or sign in to a service.",
                ui::primary("Choose a model").on_press(Message::ToggleHarnessView),
            ))
        });
        container(
            column![ui::display("What do you want to make?"), text(how).size(BODY).color(TEXT_SECONDARY), Space::with_height(10)]
                .push_maybe(no_model)
                .push(row![
                    idea(g::GLOBE, "Make a dark web page and show it", Message::QuickPrompt(
                        "Create a modern dark portfolio site in index.html inspired by React Bits SpotlightCard and ShinyText, start a server on port 8080, and open it in Chromium.".into(),
                    )),
                    idea(g::SERVER, "Build a small web service in Python", Message::QuickPrompt(
                        "Design, write, and review a clean Python JSON API server in api.py with /health and /tasks endpoints, then start it on port 8000.".into(),
                    )),
                ].spacing(8))
                .push(row![
                    idea(g::FOLDER, "Explain the files in this folder", Message::QuickPrompt(
                        "List all files in my active workspace and summarize the architecture and next steps.".into(),
                    )),
                    idea(g::MIC, "Talk to Jarvis", Message::ToggleJarvisView),
                ].spacing(8))
                .spacing(8)
                .align_x(Alignment::Center)
                .max_width(660.0),
        )
        .center(Length::Fill)
        .padding(20)
        .into()
    }

    fn view_feed<'a>(&'a self, active: &'a ChatSession) -> Element<'a, Message> {
        let mut feed = column![].spacing(20).padding(Padding { left: 6.0, ..Padding::ZERO });
        for msg in &active.messages {
            if msg.role == "user" {
                let bubble = container(column![
                    text(&msg.content).size(14).color(TEXT_PRIMARY),
                    ui::hint(msg.timestamp.as_str()),
                ].spacing(4))
                .padding([10, 14])
                .max_width(620)
                .style(card_style);
                feed = feed.push(container(bubble).align_right(Length::Fill));
                continue;
            }
            let mut answer = column![].spacing(8).max_width(780);
            for t in &msg.tools_used {
                let (glyph, color, state) = if t.ok { (g::CHECK, SUCCESS, "Done") } else { (g::WARNING, DANGER, "Failed") };
                let output = (!t.output.trim().is_empty())
                    .then(|| text(&t.output).size(CAPTION).font(MONO).color(TEXT_MUTED).wrapping(text::Wrapping::WordOrGlyph));
                answer = answer.push(
                    container(
                        column![row![
                            ui::icon(glyph, 15.0).color(color),
                            text(state).size(CAPTION).font(MEDIUM).color(color),
                            text(&t.tool).size(CAPTION).font(MEDIUM).color(TEXT_PRIMARY),
                            ui::one_line(&t.target).size(CAPTION).color(TEXT_SECONDARY),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)]
                        .push_maybe(output)
                        .spacing(6),
                    )
                    .width(Length::Fill)
                    .padding([9, 12])
                    .style(card_style),
                );
            }
            let part = match msg.role.as_str() {
                "advisor" | "architect" => Some("Plan"),
                "reviewer" => Some("Check"),
                _ => None,
            };
            answer = answer
                .push(
                    row![ui::hint(msg.model.as_deref().unwrap_or("Vetra AI")).font(MEDIUM).color(TEXT_SECONDARY)]
                        .push_maybe(part.map(|p| ui::badge_in(ACCENT, p)))
                        .push(ui::hint(msg.timestamp.as_str()))
                        .spacing(8)
                        .align_y(Alignment::Center),
                )
                .push(text(&msg.content).size(14).line_height(1.45).color(TEXT_PRIMARY))
                .push(row![
                    ui::icon_button(g::COPY, "Copy", Some(Message::CopyText(msg.content.clone()))),
                    ui::icon_button(g::VOLUME, "Read aloud", Some(Message::SpeakText(msg.content.clone()))),
                ]);
            feed = feed.push(answer);
        }
        if self.busy {
            let (written, step) = &self.live;
            let step = if step.is_empty() { self.status_note.as_str() } else { step.as_str() };
            let mut answer = column![ui::status(ACCENT, step.to_string())].spacing(8).max_width(780);
            // The end is what is new; laying out a very long text 30 times a second is slow
            let skip = written.chars().count().saturating_sub(2400);
            let tail: String = written.chars().skip(skip).collect();
            if !tail.trim().is_empty() {
                answer = answer.push(text(tail).size(14).line_height(1.45).color(TEXT_PRIMARY));
            }
            feed = feed.push(answer);
        }
        ui::scroll(feed).anchor_bottom().into()
    }

    /// Changes that the agent made and that nobody has agreed to yet.
    fn view_waiting(&self) -> Element<'_, Message> {
        let n = self.staged_files.len();
        let mut files = column![].spacing(2);
        for f in &self.staged_files {
            let rel = f.rel_path.clone();
            let open = self.preview.as_ref().is_some_and(|(p, _)| *p == rel);
            let bin = self.bin(
                &format!("discard:{rel}"),
                "Throw this change away",
                "This throws the change of this file away. Press again to do it.",
                Message::DiscardStagedFile(rel.clone()),
            );
            files = files.push(
                row![
                    ui::badge(if f.is_new { "New" } else { "Changed" }),
                    ui::one_line(&f.rel_path).size(BODY).color(TEXT_PRIMARY),
                    ui::icon_button(
                        if open { g::EYE_OFF } else { g::EYE },
                        if open { "Hide the change" } else { "Look at the change" },
                        Some(Message::PreviewStaged(rel.clone()))
                    ),
                    ui::icon_button(g::CHECK, "Take this change", Some(Message::ApplyStagedFile(rel))),
                    bin,
                ]
                .spacing(4)
                .height(Length::Fixed(34.0))
                .align_y(Alignment::Center),
            );
        }
        let all = if self.armed.as_deref() == Some("discard-staging") {
            ui::danger("Press again").on_press(Message::DiscardStaging)
        } else {
            ui::danger("Throw all away").on_press(Message::Arm(
                "discard-staging".into(),
                "This throws all changes away. Press again to do it.".into(),
            ))
        };
        container(
            column![
                ui::gutter(
                    row![
                        ui::label(if n == 1 { "1 change waits for you".into() } else { format!("{n} changes wait for you") }),
                        horizontal_space(),
                        all,
                        ui::primary("Take all").on_press(Message::ApplyStaging),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                ),
                ui::scroll(files).height(Length::Fixed(n.min(4) as f32 * 36.0)),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding(Padding { right: 4.0, ..Padding::new(12.0) })
        .style(tinted_card_style(WARNING))
        .into()
    }

    fn view_composer<'a>(&'a self, active: &'a ChatSession) -> Element<'a, Message> {
        let modes = ui::select(picks(MODES.iter().map(|m| (m.1, m.1))), mode_name(&active.mode), "Chat", |p| {
            Message::SetMode(MODES.iter().find(|m| m.1 == p.id).map_or(AgentMode::Chat, |m| m.0.clone()))
        });
        let id = |provider: &str, model: &str| format!("{provider}\n{model}");
        let models = self
            .harness_models
            .iter()
            .map(|m| Pick { id: id(m.provider.short(), &m.model_id), name: m.display.clone() })
            .collect();
        let models = ui::select(models, &id(&active.provider, &active.model), &active.model, |p| {
            let (provider, model) = p.id.split_once('\n').unwrap_or(("ollama", &p.id));
            Message::SelectHarnessModel(provider.into(), model.into())
        });
        let review = active.staging_enabled;
        let send: Element<'_, Message> = if self.busy {
            ui::danger(if self.turn.is_stopped() { "Stopping..." } else { "Stop" }).on_press(Message::StopTurn).into()
        } else {
            let ready = !self.input.trim().is_empty() && !self.listening;
            ui::primary("Send").on_press_maybe(ready.then_some(Message::SendPrompt)).into()
        };
        let mic = button(ui::icon_face(g::MIC))
            .padding(0)
            .style(move |t, s| choice_style(t, s, self.listening))
            .on_press(Message::StartVoiceListen);
        let hint = if self.listening { "Speak now..." } else { "Write what you want" };
        container(
            column![
                text_input(hint, &self.input)
                    .on_input(Message::InputChanged)
                    .on_submit(Message::SendPrompt)
                    .style(bare_input_style)
                    .padding([8, 8])
                    .size(15),
                row![
                    modes,
                    models,
                    ui::named(ui::choice("Ask before changes", review).on_press(Message::ToggleStaging), "You see each change before it reaches your files"),
                    horizontal_space(),
                    ui::named(mic, if self.listening { "Listening" } else { "Speak instead of typing" }),
                    ui::icon_button(
                        if self.jarvis.auto_speak { g::VOLUME } else { g::VOLUME_OFF },
                        if self.jarvis.auto_speak { "Answers are read aloud" } else { "Read answers aloud" },
                        Some(Message::ToggleAutoSpeak)
                    ),
                    ui::icon_button(g::STOP, "Stop speaking", Some(Message::StopVoice)),
                    send,
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                container(ui::hint(self.usage_line.as_str())).padding([0, 8]),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding(10)
        .style(composer_card_style)
        .into()
    }
}

/// Removed lines in red, added ones in green, with what surrounds them.
fn view_diff<'a>(rel: &'a str, diff: &'a Result<Vec<DiffLine>, String>) -> Element<'a, Message> {
    const MAX_LINES: usize = 600;
    let mut lines = column![].spacing(1).width(Length::Fill);
    match diff {
        Err(why) => lines = lines.push(ui::hint(why.as_str())),
        Ok(list) if list.is_empty() => lines = lines.push(ui::hint("Nothing changes: the file is the same as now.")),
        Ok(list) => {
            for line in list.iter().take(MAX_LINES) {
                let (shown, color) = match line {
                    DiffLine::Same(l) => (format!("  {l}"), TEXT_SECONDARY),
                    DiffLine::Removed(l) => (format!("- {l}"), DANGER),
                    DiffLine::Added(l) => (format!("+ {l}"), SUCCESS),
                    DiffLine::Skipped(n) => (format!("  ... the same for {n} lines"), TEXT_MUTED),
                };
                lines = lines.push(text(shown).size(CAPTION).color(color).font(MONO));
            }
            if list.len() > MAX_LINES {
                lines = lines.push(ui::hint(format!("{} more lines. Open the file to see them.", list.len() - MAX_LINES)));
            }
        }
    }
    container(column![ui::label(rel), ui::scroll(lines).height(Length::Fixed(230.0))].spacing(8))
        .width(Length::Fill)
        .padding(Padding { right: 4.0, ..Padding::new(12.0) })
        .style(card_style)
        .into()
}
