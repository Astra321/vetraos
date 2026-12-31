mod jarvis_orb;
mod theme;

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, text_input, Space,
};
use iced::{window, Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use jarvis_orb::{JarvisOrb, OrbMode};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use theme::{
    badge_chip_style, bento_card_style, danger_close_style, glass_input_style, pill_button_style,
    slim_scroll_style, ACCENT_AMBER, ACCENT_SKY, ACCENT_VIOLET, BG_CANVAS,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use vibe_core::agent::{
    default_workspace, load_all_sessions, new_session, run_chat_turn, AgentMode, ChatSession,
};
use vibe_core::jarvis::{
    check_microphone, fix_microphone, listen_once, listen_quietly, load_jarvis_config, read_jarvis_live_state,
    spoken_to_jarvis, stop_speaking, write_jarvis_live_state, JarvisConfig, JarvisLiveState,
    ListenResult, MicStatus,
};
use vibe_core::turn::{run_in_turn, TurnHandle};
use vibe_core::memory::{
    build_memory_context, ensure_vault, open_vault_in_obsidian, remember, vault_stats, VaultStats,
};

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vetra-jarvis-hud");
    let hands_free = std::env::args().any(|a| a == "--hands-free");
    let settings = window::Settings {
        size: iced::Size::new(470.0, 620.0),
        min_size: Some(iced::Size::new(400.0, 520.0)),
        position: window::Position::Centered,
        decorations: true,
        resizable: true,
        ..window::Settings::default()
    };

    iced::application(
        "Vetra J.A.R.V.I.S. · Neural Voice & Obsidian Memory HUD",
        JarvisHud::update,
        JarvisHud::view,
    )
    .theme(|_| Theme::Dark)
    .subscription(JarvisHud::subscription)
    .window(settings)
    .run_with(move || JarvisHud::new(hands_free))
}

fn spawn_bg<T, F>(f: F, on_panic: T) -> Task<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            thread::spawn(move || {
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
                    .unwrap_or(on_panic);
                let _ = tx.send(res);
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

/// After an answer, a follow-up question needs no "Jarvis" for this long.
const FOLLOW_UP: Duration = Duration::from_secs(12);

/// Starts the next round of hands-free mode after a short pause.
fn listen_again(after_ms: u64) -> Task<Message> {
    spawn_bg(
        move || {
            thread::sleep(Duration::from_millis(after_ms));
            Message::AutoListen
        },
        Message::StopSpeech,
    )
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    StopTurn,
    LoadedInit(MicStatus, VaultStats),
    StartListen,
    /// The next round of hands-free mode; does nothing when it was turned off in the meantime
    AutoListen,
    ListenDone(ListenResult),
    SpeechDone(Result<(), String>),
    ToggleHandsFree,
    ToggleSwarm,
    InputChanged(String),
    SubmitPrompt,
    TurnDone(ChatSession, Vec<String>, VaultStats),
    TurnError(String),
    StopSpeech,
    FixMic,
    MicUpdated(MicStatus),
    QuickRememberChanged(String),
    SaveQuickMemory,
    OpenObsidianVault,
    OpenAiStudio,
}

struct JarvisHud {
    phase: f32,
    orb_mode: OrbMode,
    audio_level: f32,
    hands_free: bool,
    swarm_mode: bool,
    jarvis_cfg: JarvisConfig,
    mic: MicStatus,
    vault: VaultStats,
    session: ChatSession,
    recalled_memories: Vec<String>,
    last_heard: String,
    last_reply: String,
    status_line: String,
    input: String,
    quick_mem: String,
    busy: bool,
    mic_fixing: bool,
    /// Set by Mute: what the running recording hears must not be acted on
    discard_recording: bool,
    turn: TurnHandle,
    /// An AI answer is being worked on, as opposed to listening
    answering: bool,
    /// Until then hands-free mode takes everything as meant for Jarvis
    follow_up_until: Option<Instant>,
    /// The running recording may be taken without the name: it was started by hand or follows an answer
    addressed: bool,
    consecutive_listen_errors: u8,
}

impl JarvisHud {
    fn new(hands_free: bool) -> (Self, Task<Message>) {
        let _ = ensure_vault();
        let jarvis_cfg = load_jarvis_config();
        let mut sessions = load_all_sessions();
        let session = if let Some(existing) = sessions.drain(..).find(|s| s.title.starts_with("Jarvis")) {
            existing
        } else {
            let mut s = new_session(
                "qwen2.5-coder:3b".into(),
                AgentMode::Agentic,
                Some(default_workspace()),
            );
            s.title = "Jarvis · Live Voice Session".into();
            let _ = vibe_core::agent::save_session(&s);
            s
        };

        let hud = Self {
            phase: 0.0,
            orb_mode: OrbMode::Idle,
            audio_level: 0.12,
            hands_free,
            swarm_mode: false,
            jarvis_cfg,
            mic: MicStatus::default(),
            vault: VaultStats::default(),
            session,
            recalled_memories: Vec::new(),
            last_heard: String::new(),
            last_reply: "Vetra J.A.R.V.I.S. standing by. Click Speak, type a command, or turn on Hands-Free mode.".into(),
            status_line: "Initializing PipeWire Mic & Obsidian Memory Vault...".into(),
            input: String::new(),
            quick_mem: String::new(),
            busy: false,
            mic_fixing: false,
            discard_recording: false,
            turn: TurnHandle::new(""),
            answering: false,
            follow_up_until: None,
            addressed: false,
            consecutive_listen_errors: 0,
        };

        let init = spawn_bg(
            || Message::LoadedInit(check_microphone(), vault_stats()),
            Message::LoadedInit(MicStatus::default(), VaultStats::default()),
        );
        (hud, init)
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::time::every(Duration::from_millis(30)).map(|_| Message::Tick)
    }

    /// `addressed`: what is heard is meant for Jarvis even without its name.
    fn start_listening(&mut self, addressed: bool) -> Task<Message> {
        self.busy = true;
        self.addressed = addressed;
        self.discard_recording = false;
        self.orb_mode = OrbMode::Listening;
        self.status_line = if addressed {
            "Listening on PipeWire Mic... speak naturally (auto-stops on pause)".into()
        } else {
            format!("Hands-free: waiting for \"{}\"", self.jarvis_cfg.wake_word)
        };
        write_jarvis_live_state(&JarvisLiveState {
            mode: "listening".into(),
            level: 0.25,
            ..Default::default()
        });
        spawn_bg(
            move || {
                vibe_core::jarvis::stop_speaking_sync();
                Message::ListenDone(if addressed { listen_once() } else { listen_quietly() })
            },
            Message::ListenDone(ListenResult {
                ok: false,
                text: String::new(),
                error: "Voice capture worker crashed.".into(),
                duration_ms: 0,
            }),
        )
    }

    fn dispatch_prompt(&mut self, prompt: String) -> Task<Message> {
        let clean = prompt.trim().to_string();
        if clean.is_empty() || self.busy {
            return Task::none();
        }
        self.busy = true;
        self.answering = true;
        self.turn = TurnHandle::new(&self.session.id);
        self.last_heard = clean.clone();
        self.orb_mode = if self.swarm_mode {
            OrbMode::Building
        } else {
            OrbMode::Thinking
        };
        let (_ctx, recalled) = build_memory_context(&clean);
        self.recalled_memories = recalled.clone();
        self.status_line = format!(
            "{} · {} memory note(s) recalled",
            if self.swarm_mode {
                "3-Agent Swarm building"
            } else {
                "Orchestrating AI Harness & Tools"
            },
            recalled.len()
        );

        let mut sess = self.session.clone();
        sess.mode = if self.swarm_mode {
            AgentMode::MultiAgent
        } else {
            AgentMode::Agentic
        };
        write_jarvis_live_state(&JarvisLiveState {
            mode: if self.swarm_mode { "building" } else { "thinking" }.into(),
            level: 0.45,
            heard: clean.clone(),
            reply: String::new(),
            model: sess.model.clone(),
            active_tool: String::new(),
            memories: recalled.clone(),
        });

        let turn = self.turn.clone();
        spawn_bg(
            move || {
                let updated = run_in_turn(&turn, || run_chat_turn(sess, clean));
                Message::TurnDone(updated, recalled, vault_stats())
            },
            Message::TurnError("AI turn crashed unexpectedly (error logged to telemetry).".into()),
        )
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Tick => {
                self.phase = (self.phase + 0.045) % 628.0;
                if self.answering {
                    let (written, step) = self.turn.progress();
                    if !step.is_empty() && !self.turn.is_stopped() {
                        self.status_line = step;
                    }
                    let skip = written.chars().count().saturating_sub(700);
                    let tail: String = written.chars().skip(skip).collect();
                    if !tail.trim().is_empty() {
                        self.last_reply = tail;
                    }
                }
                if self.orb_mode == OrbMode::Listening || self.orb_mode == OrbMode::Speaking {
                    let live = read_jarvis_live_state();
                    let safe_lvl = if live.level.is_finite() {
                        live.level.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    if self.orb_mode == OrbMode::Speaking {
                        let synth = 0.30 + 0.32 * (self.phase * 5.0).sin().abs();
                        self.audio_level = self.audio_level * 0.55 + synth.max(safe_lvl) * 0.45;
                    } else if safe_lvl > 0.01 {
                        self.audio_level = self.audio_level * 0.55 + safe_lvl * 0.45;
                    }
                } else {
                    self.audio_level = self.audio_level * 0.85 + 0.10 * 0.15;
                }
            }
            Message::LoadedInit(mic, vault) => {
                self.mic = mic;
                self.vault = vault;
                self.status_line = format!(
                    "Mic: {} · Vault: {} notes in ~/VetraMemory",
                    if self.mic.ready { "LIVE" } else { "Check" },
                    self.vault.total_notes
                );
                if self.hands_free {
                    return self.update(Message::AutoListen);
                }
            }
            Message::AutoListen => {
                if self.hands_free && !self.busy {
                    return self.start_listening(self.follow_up_until.is_some_and(|t| Instant::now() < t));
                }
            }
            Message::StopTurn => {
                if self.answering {
                    self.turn.stop();
                    self.status_line = "Stopping...".into();
                }
            }
            Message::StartListen => {
                if !self.busy {
                    return self.start_listening(true);
                }
            }
            Message::ListenDone(res) => {
                self.busy = false;
                if std::mem::take(&mut self.discard_recording) {
                    self.orb_mode = OrbMode::Idle;
                    self.status_line = "Muted · what was recorded was thrown away".into();
                    write_jarvis_live_state(&JarvisLiveState {
                        mode: "idle".into(),
                        level: 0.0,
                        ..Default::default()
                    });
                    return Task::none();
                }
                if res.ok && !res.text.trim().is_empty() {
                    self.consecutive_listen_errors = 0;
                    let heard = res.text.trim().to_string();
                    let norm = heard
                        .to_lowercase()
                        .trim_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace())
                        .to_string();
                    if norm.contains("stop listening") || norm == "cancel" {
                        self.hands_free = false;
                        self.orb_mode = OrbMode::Idle;
                        self.status_line = "Hands-free paused.".into();
                        return Task::none();
                    }
                    let request = match spoken_to_jarvis(&heard, &self.jarvis_cfg.wake_word) {
                        Some(rest) => rest,
                        None if self.addressed || !self.hands_free => heard,
                        None => {
                            // Other people talking: neither kept nor sent anywhere
                            self.orb_mode = OrbMode::Idle;
                            return listen_again(300);
                        }
                    };
                    self.follow_up_until = None;
                    if request.trim().is_empty() {
                        self.follow_up_until = Some(Instant::now() + FOLLOW_UP);
                        self.orb_mode = OrbMode::Idle;
                        self.status_line = "Yes? I am listening.".into();
                        return if self.hands_free { listen_again(50) } else { Task::none() };
                    }
                    return self.dispatch_prompt(request);
                } else {
                    self.orb_mode = OrbMode::Idle;
                    write_jarvis_live_state(&JarvisLiveState {
                        mode: "idle".into(),
                        level: 0.0,
                        ..Default::default()
                    });
                    let err_txt = if res.error.is_empty() {
                        "No voice heard — click Fix Mic if needed.".into()
                    } else {
                        res.error
                    };
                    self.status_line = err_txt.clone();
                    // Silence and voices from a television are normal while waiting for the name
                    let silence = ["No voice", "No speech", "Could not catch", "did not understand"].iter().any(|s| err_txt.contains(s));
                    if self.hands_free && silence {
                        self.consecutive_listen_errors = 0;
                        return listen_again(300);
                    }
                    if self.hands_free {
                        self.consecutive_listen_errors = self.consecutive_listen_errors.saturating_add(1);
                        let fatal = err_txt.contains("unavailable")
                            || err_txt.contains("not installed")
                            || err_txt.contains("recorder found");
                        if fatal || self.consecutive_listen_errors >= 3 {
                            self.hands_free = false;
                            self.status_line = format!("Hands-Free paused: {err_txt}");
                        } else {
                            // Cool down briefly instead of spinning in a tight fork-loop
                            return listen_again(900);
                        }
                    }
                }
            }
            Message::SpeechDone(_) if self.busy => {} // a new turn already started
            Message::SpeechDone(res) => {
                self.orb_mode = OrbMode::Idle;
                write_jarvis_live_state(&JarvisLiveState {
                    mode: "idle".into(),
                    level: 0.0,
                    ..Default::default()
                });
                if let Err(e) = res {
                    self.status_line = format!("TTS note: {e}");
                }
                self.follow_up_until = Some(Instant::now() + FOLLOW_UP);
                if self.hands_free && !self.busy {
                    return listen_again(450);
                }
            }
            Message::ToggleHandsFree => {
                self.hands_free = !self.hands_free;
                self.consecutive_listen_errors = 0;
                if self.hands_free && !self.busy {
                    return self.update(Message::AutoListen);
                } else if !self.hands_free {
                    self.discard_recording = self.orb_mode == OrbMode::Listening;
                    self.status_line = "Hands-Free OFF · Push-to-Talk ready".into();
                }
            }
            Message::ToggleSwarm => {
                self.swarm_mode = !self.swarm_mode;
                self.status_line = if self.swarm_mode {
                    "3-Agent Swarm ON (Architect -> Builder -> Reviewer)".into()
                } else {
                    "Fast Agentic Mode ON (All Tools + Memory)".into()
                };
            }
            Message::InputChanged(v) => self.input = v,
            Message::SubmitPrompt => {
                if self.busy || self.input.trim().is_empty() {
                    return Task::none();
                }
                let text = std::mem::take(&mut self.input);
                return self.dispatch_prompt(text);
            }
            Message::TurnError(e) => {
                self.busy = false;
                self.answering = false;
                self.orb_mode = OrbMode::Idle;
                self.status_line = e;
                write_jarvis_live_state(&JarvisLiveState {
                    mode: "idle".into(),
                    level: 0.0,
                    ..Default::default()
                });
            }
            Message::TurnDone(updated, recalled, vault) => {
                self.busy = false;
                self.answering = false;
                self.vault = vault;
                self.recalled_memories = recalled;
                let reply = updated
                    .messages
                    .iter()
                    .rev()
                    .find(|m| m.role != "user")
                    .map(|m| m.content.clone())
                    .unwrap_or_else(|| "Done.".into());
                let tools_n: usize = updated
                    .messages
                    .last()
                    .map(|m| m.tools_used.len())
                    .unwrap_or(0);
                self.session = updated;
                self.last_reply = reply.clone();
                if self.turn.is_stopped() {
                    // Whoever presses Stop does not want to hear it either
                    return self.update(Message::SpeechDone(Ok(())));
                }
                self.orb_mode = OrbMode::Speaking;
                self.status_line = format!(
                    "Speaking via {} · {} tool(s) · {} memories",
                    self.jarvis_cfg.voice, tools_n, self.vault.total_notes
                );
                let voice = self.jarvis_cfg.voice.clone();
                let rate = self.jarvis_cfg.rate.clone();
                return spawn_bg(
                    move || Message::SpeechDone(vibe_core::jarvis::speak_blocking(&reply, &voice, &rate)),
                    Message::SpeechDone(Err("Speech worker crashed.".into())),
                );
            }
            Message::StopSpeech => {
                stop_speaking();
                self.hands_free = false;
                self.discard_recording = self.orb_mode == OrbMode::Listening;
                if self.orb_mode == OrbMode::Speaking {
                    self.orb_mode = OrbMode::Idle;
                }
                self.status_line = if self.discard_recording {
                    "Muted · this recording will be thrown away".into()
                } else {
                    "Speech muted · Standing by".into()
                };
            }
            Message::FixMic => {
                if self.mic_fixing || self.orb_mode == OrbMode::Listening {
                    return Task::none();
                }
                self.mic_fixing = true;
                self.status_line = "Auto-fixing PipeWire microphone gain & mute...".into();
                return spawn_bg(
                    || Message::MicUpdated(fix_microphone()),
                    Message::MicUpdated(MicStatus::default()),
                );
            }
            Message::MicUpdated(mic) => {
                self.mic_fixing = false;
                self.status_line = format!("Mic: {}", mic.detail);
                self.mic = mic;
            }
            Message::QuickRememberChanged(v) => self.quick_mem = v,
            Message::SaveQuickMemory => {
                let fact = self.quick_mem.trim().to_string();
                if !fact.is_empty() {
                    let title: String = fact.split_whitespace().take(4).collect::<Vec<_>>().join(" ");
                    match remember("Knowledge", &title, &fact, &["jarvis".into()]) {
                        Ok(note) => {
                            self.quick_mem.clear();
                            self.vault = vault_stats();
                            self.status_line = format!("Saved to Obsidian Vault: [[{}]]", note.title);
                        }
                        Err(e) => self.status_line = format!("Memory save error: {e}"),
                    }
                }
            }
            Message::OpenObsidianVault => {
                self.status_line = open_vault_in_obsidian();
            }
            Message::OpenAiStudio => {
                if let Ok(mut child) = Command::new("/usr/local/bin/vetra-ai-studio")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    thread::spawn(move || { let _ = child.wait(); });
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let mode_col = self.orb_mode.accent();

        let top_bar = row![
            column![
                text("Vetra J.A.R.V.I.S.").size(15).color(TEXT_PRIMARY),
                text(format!(
                    "{} · {} Vault Notes",
                    self.orb_mode.label(),
                    self.vault.total_notes
                ))
                .size(10)
                .color(mode_col),
            ]
            .spacing(1),
            horizontal_space(),
            button(text("Vault").size(10))
                .padding([5, 9])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::OpenObsidianVault),
            button(text("AI Studio").size(10))
                .padding([5, 9])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::OpenAiStudio),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Frameless 60 FPS GPU Holographic Arc-Reactor Orb floating directly on OLED Obsidian
        let orb_stage = container(
            column![
                JarvisOrb::view(self.phase, self.audio_level, self.orb_mode, 215.0),
                text(&self.status_line).size(11).color(TEXT_SECONDARY),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([6, 10])
        .center_x(Length::Fill);

        // Action Controls Row
        let controls = row![
            button(
                container(
                    text(if self.answering {
                        "Stop"
                    } else if self.orb_mode == OrbMode::Listening {
                        "Listening..."
                    } else {
                        "Speak"
                    })
                    .size(12)
                )
                .center_x(Length::Fill),
            )
            .width(Length::FillPortion(2))
            .padding([9, 10])
            .style(|t, s| pill_button_style(t, s, true))
            .on_press(if self.answering { Message::StopTurn } else { Message::StartListen }),
            button(
                container(
                    text(if self.hands_free {
                        "Hands-Free: ON"
                    } else {
                        "Hands-Free"
                    })
                    .size(10)
                )
                .center_x(Length::Fill),
            )
            .width(Length::FillPortion(2))
            .padding([9, 8])
            .style(|t, s| pill_button_style(t, s, self.hands_free))
            .on_press(Message::ToggleHandsFree),
            button(
                container(
                    text(if self.swarm_mode { "Swarm: ON" } else { "Swarm" })
                        .size(10)
                        .color(if self.swarm_mode { ACCENT_AMBER } else { TEXT_SECONDARY })
                )
                .center_x(Length::Fill),
            )
            .width(Length::FillPortion(1))
            .padding([9, 6])
            .style(|t, s| pill_button_style(t, s, self.swarm_mode))
            .on_press(Message::ToggleSwarm),
            button(text("Mute").size(10))
                .padding([9, 9])
                .style(danger_close_style)
                .on_press(Message::StopSpeech),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Recalled Obsidian Memory Chips
        let mut mem_row = row![text("Memory:").size(10).color(ACCENT_VIOLET)].spacing(5);
        if self.recalled_memories.is_empty() {
            mem_row = mem_row.push(
                text("~/VetraMemory ready (Obsidian Vault)")
                    .size(10)
                    .color(TEXT_MUTED),
            );
        } else {
            for title in self.recalled_memories.iter().take(3) {
                mem_row = mem_row.push(
                    container(text(format!("[[{title}]]")).size(9).color(ACCENT_SKY))
                        .padding([2, 7])
                        .style(badge_chip_style),
                );
            }
        }

        // Transcript & Reply Card
        let mut transcript = column![].spacing(6);
        if !self.last_heard.is_empty() {
            transcript = transcript.push(
                text(format!("You: {}", self.last_heard))
                    .size(11)
                    .color(ACCENT_SKY),
            );
        }
        transcript = transcript.push(
            text(&self.last_reply)
                .size(12)
                .color(TEXT_PRIMARY),
        );

        let transcript_card = container(
            scrollable(transcript)
                .style(slim_scroll_style)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10)
        .style(bento_card_style);

        // Quick Remember to Obsidian Vault Bar
        let mem_input = row![
            text_input("Remember permanently in ~/VetraMemory...", &self.quick_mem)
                .on_input(Message::QuickRememberChanged)
                .on_submit(Message::SaveQuickMemory)
                .style(glass_input_style)
                .padding([7, 10])
                .size(11),
            button(text("+ Remember").size(10))
                .padding([7, 10])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::SaveQuickMemory),
            button(text(if self.mic.ready { "Mic OK" } else { "Fix Mic" }).size(10))
            .padding([7, 9])
            .style(|t, s| pill_button_style(t, s, !self.mic.ready))
            .on_press(Message::FixMic),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Command Input Bar
        let cmd_bar = row![
            text_input("Type or speak any build command...", &self.input)
                .on_input(Message::InputChanged)
                .on_submit(Message::SubmitPrompt)
                .style(glass_input_style)
                .padding([9, 11])
                .size(12),
            button(text(if self.busy { "..." } else { "Run" }).size(11))
                .padding([9, 14])
                .style(|t, s| pill_button_style(t, s, !self.busy))
                .on_press(Message::SubmitPrompt),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        container(
            column![
                top_bar,
                orb_stage,
                controls,
                mem_row.align_y(Alignment::Center),
                transcript_card,
                mem_input,
                cmd_bar,
                Space::with_height(2),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(14)
        .style(|_| container::Style {
            background: Some(Background::Color(BG_CANVAS)),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
                width: 1.0,
                radius: 14.0.into(),
            },
            ..Default::default()
        })
        .into()
    }
}
