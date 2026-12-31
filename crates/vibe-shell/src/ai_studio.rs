mod jarvis_orb;
mod theme;

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, text_input, Space,
};
use iced::{window, Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use jarvis_orb::{JarvisOrb, OrbMode};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use theme::{
    badge_chip_style, bento_card_style, composer_card_style, danger_close_style, ghost_pill_style,
    glass_input_style, pill_button_style, primary_cta_style, segmented_item_style,
    segmented_tray_style, sidebar_row_style, slim_scroll_style, ACCENT_AMBER, ACCENT_EMERALD,
    ACCENT_SKY, ACCENT_VIOLET, BG_CANVAS, BG_SIDEBAR, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use vibe_core::agent::{
    apply_staged_file, apply_staged_files, default_workspace, delete_session, discard_staged_file,
    discard_staged_files, list_running_servers, list_staged_files, load_all_sessions, new_session,
    run_chat_turn, save_session, staged_diff, stop_agent_server, AgentMode, ChatSession,
    RunningServer, StagedFile,
};
use vibe_core::ai_monitor::{sample_ai_radar, AiRadarSnapshot};
use vibe_core::clipboard::copy_to_clipboard;
use vibe_core::diff::DiffLine;
use vibe_core::harness::{
    list_harness_models, load_harness_config, save_harness_config, AiHarnessConfig,
    HarnessModelOption,
};
use vibe_core::jarvis::{
    check_microphone, fix_microphone, launch_jarvis_hud, launch_jarvis_terminal, listen_once,
    load_jarvis_config, read_jarvis_live_state, save_jarvis_config, speak_async, stop_speaking,
    JarvisConfig, ListenResult, MicStatus, VOICE_PRESETS,
};
use vibe_core::memory::{
    delete_memory, ensure_vault, list_memories, open_vault_in_obsidian, remember, vault_stats,
    MemoryNote, VaultStats,
};
use vibe_core::turn::{run_in_turn, TurnHandle};
use vibe_core::sandbox::refused_folders;
use vibe_core::usage::{over_limit, usage_summary};

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vetra-ai-studio");
    let settings = window::Settings {
        size: iced::Size::new(1180.0, 740.0),
        min_size: Some(iced::Size::new(880.0, 560.0)),
        position: window::Position::Centered,
        decorations: true,
        resizable: true,
        ..window::Settings::default()
    };

    iced::application(
        "Vetra AI Studio · Multi-Model Harness, J.A.R.V.I.S. & Obsidian Memory",
        AiStudio::update,
        AiStudio::view,
    )
    .theme(|_| Theme::Dark)
    .subscription(AiStudio::subscription)
    .window(settings)
    .run_with(AiStudio::new)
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
                let _ = tx.send(f());
            });
            rx.await.ok()
        },
        |val| val,
    )
    .then(|val| val.map_or_else(Task::none, Task::done))
}

fn launch(cmd: &str, args: &[&str]) -> Result<(), String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{cmd} could not start: {e}"))?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn load_env(ws: String) -> Task<Message> {
    spawn_bg(move || {
        let staged = list_staged_files(&ws);
        Message::LoadedEnv(
            sample_ai_radar(),
            list_running_servers(),
            ws,
            staged,
            check_microphone(),
        )
    })
}

fn slim_scroll<'a>(content: impl Into<Element<'a, Message>>) -> scrollable::Scrollable<'a, Message> {
    scrollable(content)
        .style(slim_scroll_style)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(5)
                .scroller_width(5)
                .margin(2),
        ))
}

#[derive(Debug, Clone)]
enum Message {
    /// The String is the workspace that the staged files belong to
    LoadedEnv(AiRadarSnapshot, Vec<RunningServer>, String, Vec<StagedFile>, MicStatus),
    /// First press of a button that cannot be undone: (what it is, what to tell the person)
    Arm(String, String),
    RefreshEnv,
    ToggleHarnessView,
    ToggleJarvisView,
    ToggleMemoryView,
    OrbTick,
    NewSession,
    SelectSession(String),
    DeleteSession(String),
    SetMode(AgentMode),
    ToggleStaging,
    ApplyStaging,
    DiscardStaging,
    PreviewStaged(String),
    ApplyStagedFile(String),
    DiscardStagedFile(String),
    SelectHarnessModel(String, String), // (provider_short, model_id)
    WorkspaceChanged(String),
    OpenWorkspace,
    InputChanged(String),
    SendPrompt,
    StopTurn,
    QuickPrompt(String),
    TurnFinished(ChatSession, Vec<RunningServer>, Vec<StagedFile>),
    PullModel(String),
    OpenUrl(String),
    StopServer(u16),
    ServerStopped(String, Vec<RunningServer>),
    CopyText(String),
    // Jarvis Voice Mode
    StartVoiceListen,
    VoiceListenDone(ListenResult),
    SpeakText(String),
    StopVoice,
    ToggleAutoSpeak,
    SetJarvisVoice(String),
    SetJarvisRate(String),
    SetSpokenLanguage(&'static str),
    GetBetterHearing,
    BetterHearingDone(Result<(), String>),
    TestJarvisVoice,
    CheckMic,
    FixMic,
    MicStatusUpdated(MicStatus),
    LaunchJarvisTerminal(bool), // hands_free
    LaunchJarvisHud(bool),      // hands_free
    // Obsidian Memory Vault
    MemoryCategoryChanged(String),
    MemorySearchChanged(String),
    MemoryTitleChanged(String),
    MemoryFactChanged(String),
    MemoryNewCategoryChanged(String),
    SaveMemoryNote,
    DeleteMemoryNote(String),
    OpenObsidianVault,
    // Harness account fields
    AnthropicKeyChanged(String),
    AnthropicModelChanged(String),
    GeminiKeyChanged(String),
    GeminiModelChanged(String),
    OpenAiKeyChanged(String),
    OpenAiModelChanged(String),
    OpenRouterKeyChanged(String),
    OpenRouterModelChanged(String),
    CustomUrlChanged(String),
    CustomKeyChanged(String),
    CustomModelChanged(String),
    SetAdvisorProvider(String),
    ToggleSandbox,
    SandboxExtraChanged(String),
    TokenLimitChanged(String),
    SaveHarness,
    CliLogin(String),
}

struct AiStudio {
    sessions: Vec<ChatSession>,
    active_id: String,
    harness: AiHarnessConfig,
    harness_models: Vec<HarnessModelOption>,
    show_harness: bool,
    show_jarvis: bool,
    show_memory: bool,
    jarvis: JarvisConfig,
    /// The more accurate speech model: here, on its way, or not here
    better_hearing: Option<bool>,
    mic_status: MicStatus,
    listening: bool,
    orb_phase: f32,
    orb_level: f32,
    // Obsidian Memory Vault state
    vault_stats: VaultStats,
    memories: Vec<MemoryNote>,
    mem_cat_filter: String,
    mem_search: String,
    mem_new_cat: String,
    mem_new_title: String,
    mem_new_fact: String,
    ai_radar: AiRadarSnapshot,
    servers: Vec<RunningServer>,
    staged_files: Vec<StagedFile>,
    /// The staged file being looked at, and what it changes
    preview: Option<(String, Result<Vec<DiffLine>, String>)>,
    input: String,
    busy: bool,
    turn: TurnHandle,
    /// Text and step of the running answer
    live: (String, String),
    usage_line: String,
    armed: Option<String>,
    status_note: String,
}

impl AiStudio {
    fn new() -> (Self, Task<Message>) {
        let _ = ensure_vault();
        let harness = load_harness_config();
        let jarvis = load_jarvis_config();
        let vault_stats = vault_stats();
        let memories = list_memories(None);
        let mut sessions = load_all_sessions();
        if sessions.is_empty() {
            let s = new_session(
                "qwen2.5-coder:3b".into(),
                AgentMode::Agentic,
                Some(default_workspace()),
            );
            sessions.push(s);
        }
        let active_id = sessions[0].id.clone();
        let ws = sessions[0].workspace.clone();
        let staged = list_staged_files(&ws);
        let harness_models = list_harness_models(&harness, &[]);

        let mut state = Self {
            sessions,
            active_id,
            harness,
            harness_models,
            show_harness: false,
            show_jarvis: false,
            show_memory: false,
            jarvis,
            better_hearing: vibe_core::jarvis::has_better_hearing().then_some(true),
            mic_status: MicStatus::default(),
            listening: false,
            orb_phase: 0.0,
            orb_level: 0.14,
            vault_stats,
            memories,
            mem_cat_filter: "All".into(),
            mem_search: String::new(),
            mem_new_cat: "Knowledge".into(),
            mem_new_title: String::new(),
            mem_new_fact: String::new(),
            ai_radar: AiRadarSnapshot::default(),
            servers: list_running_servers(),
            staged_files: staged,
            preview: None,
            input: String::new(),
            busy: false,
            turn: TurnHandle::new(""),
            live: Default::default(),
            usage_line: String::new(),
            armed: None,
            status_note: "Scanning Ollama, AI Harness, Jarvis Mic & Obsidian Memory Vault...".into(),
        };

        state.refresh_usage();
        let init = load_env(ws);
        (state, init)
    }

    fn refresh_usage(&mut self) {
        let (month, chat) = usage_summary(&self.active_id);
        self.usage_line = format!("Cloud use · this chat: {} · this month: {}", chat.describe(), month.describe());
    }

    /// Reads the staged files again after one of them was applied or thrown away.
    fn refresh_staged(&mut self, workspace: &str) {
        self.staged_files = list_staged_files(workspace);
        self.preview = None;
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.show_jarvis || self.listening || self.busy {
            iced::time::every(Duration::from_millis(33)).map(|_| Message::OrbTick)
        } else {
            Subscription::none()
        }
    }

    /// For buttons that cannot be undone: the first press asks, the second one acts.
    fn guarded(&self, what: &str, label: &'static str, note: &str, act: Message) -> (&'static str, Message) {
        if self.armed.as_deref() == Some(what) {
            ("Sure?", act)
        } else {
            (label, Message::Arm(what.into(), note.into()))
        }
    }

    fn active_session(&self) -> Option<&ChatSession> {
        self.sessions.iter().find(|s| s.id == self.active_id)
    }

    fn active_session_mut(&mut self) -> Option<&mut ChatSession> {
        self.sessions.iter_mut().find(|s| s.id == self.active_id)
    }

    fn rebuild_model_options(&mut self) {
        let local_names: Vec<String> = self
            .ai_radar
            .ollama_models
            .iter()
            .map(|m| m.name.clone())
            .collect();
        self.harness_models = list_harness_models(&self.harness, &local_names);
    }

    fn best_local_model(&self) -> String {
        self.ai_radar
            .active_local_model
            .clone()
            .or_else(|| {
                self.ai_radar
                    .ollama_models
                    .iter()
                    .find(|m| m.name.to_ascii_lowercase().contains("qwen"))
                    .map(|m| m.name.clone())
            })
            .or_else(|| self.ai_radar.ollama_models.first().map(|m| m.name.clone()))
            .unwrap_or_else(|| "qwen2.5-coder:3b".into())
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        let armed = if matches!(msg, Message::OrbTick) { None } else { self.armed.take() };
        match msg {
            Message::Arm(what, note) => {
                self.armed = Some(what);
                self.status_note = note;
            }
            Message::LoadedEnv(radar, servers, ws, staged, mic) => {
                self.ai_radar = radar;
                self.servers = servers;
                // The person may have opened another chat while this was loading
                if self.active_session().map(|s| &s.workspace) == Some(&ws) {
                    self.staged_files = staged;
                }
                self.mic_status = mic;
                self.rebuild_model_options();
                let best = self.best_local_model();
                let installed: Vec<String> = self
                    .ai_radar
                    .ollama_models
                    .iter()
                    .map(|m| m.name.clone())
                    .collect();
                if let Some(sess) = self.active_session_mut() {
                    if sess.provider == "ollama"
                        && !installed.is_empty()
                        && !installed.iter().any(|m| m == &sess.model)
                    {
                        sess.model = best;
                        let _ = save_session(sess);
                    }
                }
                self.status_note = format!(
                    "Harness ready · {} target(s) · Ollama {} · Mic {}",
                    self.harness_models.len(),
                    if self.ai_radar.ollama_online {
                        "ONLINE"
                    } else {
                        "standby"
                    },
                    if self.mic_status.ready {
                        "LIVE"
                    } else {
                        "check"
                    }
                );
            }
            Message::RefreshEnv => {
                let ws = self
                    .active_session()
                    .map(|s| s.workspace.clone())
                    .unwrap_or_else(default_workspace);
                self.status_note = "Refreshing models, accounts, mic & staged files...".into();
                return load_env(ws);
            }
            Message::ToggleHarnessView => {
                self.show_harness = !self.show_harness;
                if self.show_harness {
                    self.show_jarvis = false;
                    self.show_memory = false;
                }
            }
            Message::ToggleJarvisView => {
                self.show_jarvis = !self.show_jarvis;
                if self.show_jarvis {
                    self.show_harness = false;
                    self.show_memory = false;
                }
            }
            Message::ToggleMemoryView => {
                self.show_memory = !self.show_memory;
                if self.show_memory {
                    self.show_harness = false;
                    self.show_jarvis = false;
                    self.vault_stats = vault_stats();
                    self.memories = list_memories(None);
                }
            }
            Message::OrbTick => {
                if self.busy {
                    self.live = self.turn.progress();
                }
                self.orb_phase = (self.orb_phase + 0.05) % 628.0;
                let live = read_jarvis_live_state();
                let lvl = if live.level.is_finite() { live.level.clamp(0.0, 1.0) } else { 0.0 };
                if lvl > 0.01 {
                    self.orb_level = self.orb_level * 0.55 + lvl * 0.45;
                } else {
                    self.orb_level = self.orb_level * 0.85 + 0.14 * 0.15;
                }
            }
            Message::NewSession => {
                if self.busy || self.listening {
                    return Task::none();
                }
                let (prov, model, mode, ws, stg) = self
                    .active_session()
                    .map(|s| {
                        (
                            s.provider.clone(),
                            s.model.clone(),
                            s.mode.clone(),
                            s.workspace.clone(),
                            s.staging_enabled,
                        )
                    })
                    .unwrap_or_else(|| {
                        (
                            "ollama".into(),
                            self.best_local_model(),
                            AgentMode::Agentic,
                            default_workspace(),
                            false,
                        )
                    });
                let mut sess = new_session(model, mode, Some(ws.clone()));
                sess.provider = prov;
                sess.staging_enabled = stg;
                let _ = save_session(&sess);
                self.active_id = sess.id.clone();
                self.sessions.insert(0, sess);
                self.refresh_staged(&ws);
                self.refresh_usage();
                self.show_harness = false;
                self.show_jarvis = false;
                self.show_memory = false;
                self.input.clear();
            }
            Message::SelectSession(id) => {
                // While Jarvis listens too: the spoken command belongs to the chat it was started in
                if !self.busy && !self.listening {
                    self.active_id = id;
                    self.show_harness = false;
                    self.show_jarvis = false;
                    self.show_memory = false;
                    if let Some(ws) = self.active_session().map(|s| s.workspace.clone()) {
                        self.refresh_staged(&ws);
                    }
                    self.refresh_usage();
                }
            }
            Message::DeleteSession(id) => {
                if self.busy || self.listening {
                    return Task::none();
                }
                delete_session(&id);
                self.sessions.retain(|s| s.id != id);
                if self.sessions.is_empty() {
                    let s = new_session(
                        self.best_local_model(),
                        AgentMode::Agentic,
                        Some(default_workspace()),
                    );
                    self.active_id = s.id.clone();
                    self.sessions.push(s);
                } else if self.active_id == id {
                    self.active_id = self.sessions[0].id.clone();
                }
                if let Some(ws) = self.active_session().map(|s| s.workspace.clone()) {
                    self.refresh_staged(&ws);
                }
                self.refresh_usage();
            }
            Message::SetMode(mode) => {
                if self.busy {
                    return Task::none();
                }
                if let Some(sess) = self.active_session_mut() {
                    sess.mode = mode;
                    let _ = save_session(sess);
                }
                self.show_harness = false;
                self.show_jarvis = false;
                self.show_memory = false;
            }
            Message::ToggleStaging => {
                if self.busy {
                    return Task::none();
                }
                if let Some(sess) = self.active_session_mut() {
                    sess.staging_enabled = !sess.staging_enabled;
                    let on = sess.staging_enabled;
                    let _ = save_session(sess);
                    self.status_note = if on {
                        "Staging ON — agent writes wait for your review before they reach the project.".into()
                    } else {
                        "Staging OFF — agent writes directly to workspace.".into()
                    };
                }
            }
            Message::ApplyStaging => {
                if self.busy {
                    return Task::none();
                }
                if let Some(ws) = self.active_session().map(|s| s.workspace.clone()) {
                    match apply_staged_files(&ws) {
                        Ok(n) => {
                            self.staged_files.clear();
                            self.preview = None;
                            self.status_note = format!("Applied {n} staged file(s) to {ws}");
                        }
                        Err(e) => {
                            self.refresh_staged(&ws);
                            self.status_note = format!("Staging apply error: {e}");
                        }
                    }
                }
            }
            Message::DiscardStaging => {
                if self.busy {
                    return Task::none();
                }
                if let Some(ws) = self.active_session().map(|s| s.workspace.clone()) {
                    discard_staged_files(&ws);
                    self.staged_files.clear();
                    self.preview = None;
                    self.status_note = "Discarded the staged changes.".into();
                }
            }
            Message::PreviewStaged(rel) => {
                if self.preview.as_ref().is_some_and(|(open, _)| *open == rel) {
                    self.preview = None;
                } else if let Some(s) = self.active_session() {
                    let diff = staged_diff(&s.workspace, &rel);
                    self.preview = Some((rel, diff));
                }
            }
            Message::ApplyStagedFile(rel) => {
                if self.busy {
                    return Task::none();
                }
                if let Some(ws) = self.active_session().map(|s| s.workspace.clone()) {
                    self.status_note = match apply_staged_file(&ws, &rel) {
                        Ok(()) => format!("Applied {rel}"),
                        Err(e) => format!("Could not apply {rel}: {e}"),
                    };
                    self.refresh_staged(&ws);
                }
            }
            Message::DiscardStagedFile(rel) => {
                if self.busy {
                    return Task::none();
                }
                if let Some(ws) = self.active_session().map(|s| s.workspace.clone()) {
                    self.status_note = match discard_staged_file(&ws, &rel) {
                        Ok(()) => format!("Discarded the staged change of {rel}"),
                        Err(e) => format!("Could not discard {rel}: {e}"),
                    };
                    self.refresh_staged(&ws);
                }
            }
            Message::SelectHarnessModel(prov, model) => {
                if self.busy {
                    return Task::none();
                }
                if let Some(sess) = self.active_session_mut() {
                    sess.provider = prov.clone();
                    sess.model = model.clone();
                    let _ = save_session(sess);
                    self.status_note = format!("Selected {prov} · {model}");
                }
            }
            Message::WorkspaceChanged(ws) => {
                if self.busy {
                    return Task::none();
                }
                // Keep typing instantaneous: update in-memory only (persisted when prompt runs or mode changes)
                if let Some(sess) = self.active_session_mut() {
                    sess.workspace = ws.clone();
                }
                // Apply and Discard act on the folder in this field, so the list has to show that one
                self.refresh_staged(&ws);
            }
            Message::OpenWorkspace => {
                if let Some(sess) = self.active_session() {
                    if let Ok(mut child) = Command::new("/usr/local/bin/vetra-files-launch")
                        .arg(&sess.workspace)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                    {
                        thread::spawn(move || { let _ = child.wait(); });
                    }
                }
            }
            Message::InputChanged(val) => self.input = val,
            Message::QuickPrompt(prompt) => {
                if self.busy || self.listening {
                    return Task::none();
                }
                self.input = prompt;
                self.show_harness = false;
                self.show_jarvis = false;
                self.show_memory = false;
                return self.update(Message::SendPrompt);
            }
            Message::SendPrompt => {
                let prompt = self.input.trim().to_string();
                if prompt.is_empty() || self.busy || self.listening {
                    return Task::none();
                }
                if let Some(sess) = self.active_session() {
                    let _ = save_session(sess);
                }
                let Some(sess) = self.active_session().cloned() else {
                    return Task::none();
                };
                let may_use_cloud = sess.provider != "ollama"
                    || matches!(sess.mode, AgentMode::Advisor | AgentMode::MultiAgent);
                if may_use_cloud && armed.as_deref() != Some("over-limit") {
                    if let Some(used) = over_limit(self.harness.monthly_token_limit) {
                        self.armed = Some("over-limit".into());
                        self.status_note = format!(
                            "Your monthly limit is reached: {used} of {} tokens. Press Send again to go on anyway.",
                            self.harness.monthly_token_limit
                        );
                        return Task::none();
                    }
                }
                self.input.clear();
                self.busy = true;
                self.turn = TurnHandle::new(&sess.id);
                if armed.as_deref() == Some("over-limit") {
                    self.turn.allow_beyond_limit();
                }
                self.live = Default::default();
                self.show_harness = false;
                self.show_jarvis = false;
                self.show_memory = false;
                self.status_note = match sess.mode {
                    AgentMode::Chat => format!("Thinking with {}...", sess.model),
                    AgentMode::Agentic => format!("Agent ({}) executing tools...", sess.model),
                    AgentMode::Advisor => "Stage 1: Advisor planning -> Stage 2: Executor building...".into(),
                    AgentMode::MultiAgent => "Swarm active: Architect -> Builder -> Reviewer...".into(),
                };
                let turn = self.turn.clone();
                return spawn_bg(move || {
                    let ws = sess.workspace.clone();
                    let updated = run_in_turn(&turn, || run_chat_turn(sess, prompt));
                    Message::TurnFinished(
                        updated,
                        list_running_servers(),
                        list_staged_files(&ws),
                    )
                });
            }
            Message::StopTurn => {
                if self.busy {
                    self.turn.stop();
                    self.status_note = "Stopping...".into();
                }
            }
            Message::TurnFinished(updated, servers, staged) => {
                self.busy = false;
                self.preview = None;
                self.live = Default::default();
                let stopped = self.turn.is_stopped();
                self.servers = servers;
                self.staged_files = staged;
                let spoken_reply = updated
                    .messages
                    .iter()
                    .rev()
                    .find(|m| m.role != "user")
                    .map(|m| m.content.clone());
                if let Some(slot) = self.sessions.iter_mut().find(|s| s.id == updated.id) {
                    *slot = updated;
                } else {
                    self.active_id = updated.id.clone();
                    self.sessions.insert(0, updated);
                }
                self.refresh_usage();
                if self.jarvis.enabled && self.jarvis.auto_speak && !stopped {
                    if let Some(reply) = spoken_reply {
                        speak_async(&reply, &self.jarvis.voice, &self.jarvis.rate);
                    }
                }
                self.status_note = if stopped {
                    "Stopped. What was already done is in the chat.".into()
                } else if !self.staged_files.is_empty() {
                    format!(
                        "{} file(s) staged — press View to see each change.",
                        self.staged_files.len()
                    )
                } else if self.jarvis.enabled && self.jarvis.auto_speak {
                    "Jarvis speaking via EdgeTTS · Session saved".into()
                } else {
                    "Session saved to ~/.vibeos/ai-sessions/".into()
                };
            }
            Message::StartVoiceListen => {
                if self.listening || self.busy {
                    return Task::none();
                }
                stop_speaking();
                self.listening = true;
                self.show_harness = false;
                self.show_jarvis = false;
                self.show_memory = false;
                self.status_note = "Jarvis listening... speak your command (auto-stops when you pause)".into();
                return spawn_bg(|| Message::VoiceListenDone(listen_once()));
            }
            Message::VoiceListenDone(res) => {
                self.listening = false;
                if res.ok && !res.text.trim().is_empty() {
                    self.input = res.text.trim().to_string();
                    self.status_note = format!("Jarvis heard: \"{}\"", self.input);
                    return self.update(Message::SendPrompt);
                } else {
                    self.status_note = if res.error.is_empty() {
                        "No voice detected — open Jarvis tab and click Fix Mic.".into()
                    } else {
                        res.error
                    };
                }
            }
            Message::SpeakText(txt) => {
                speak_async(&txt, &self.jarvis.voice, &self.jarvis.rate);
                self.status_note = format!("Jarvis speaking ({})...", self.jarvis.voice);
            }
            Message::StopVoice => {
                stop_speaking();
                self.status_note = "Jarvis speech stopped.".into();
            }
            Message::ToggleAutoSpeak => {
                self.jarvis.auto_speak = !self.jarvis.auto_speak;
                let _ = save_jarvis_config(&self.jarvis);
                self.status_note = if self.jarvis.auto_speak {
                    "Jarvis Auto-Speak ON (smooth streaming EdgeTTS)".into()
                } else {
                    "Jarvis Auto-Speak OFF (click Speak on any reply)".into()
                };
            }
            Message::SetJarvisVoice(v) => {
                self.jarvis.voice = v.clone();
                let _ = save_jarvis_config(&self.jarvis);
                self.status_note = format!("Jarvis voice set to {v}");
            }
            Message::SetJarvisRate(r) => {
                self.jarvis.rate = r.clone();
                let _ = save_jarvis_config(&self.jarvis);
                self.status_note = format!("Jarvis speech pace set to {r}");
            }
            Message::SetSpokenLanguage(language) => {
                self.jarvis.set_language(language);
                self.status_note = match save_jarvis_config(&self.jarvis) {
                    Ok(()) => "Jarvis uses this language from the next sentence on.".into(),
                    Err(e) => format!("The language could not be saved: {e}"),
                };
            }
            Message::GetBetterHearing => {
                self.better_hearing = Some(false);
                self.status_note = "Downloading the more accurate speech model (about 490 MB)...".into();
                return spawn_bg(|| Message::BetterHearingDone(vibe_core::jarvis::get_better_hearing()));
            }
            Message::BetterHearingDone(res) => {
                self.better_hearing = vibe_core::jarvis::has_better_hearing().then_some(true);
                self.status_note = match res {
                    Ok(()) => "Jarvis now uses the more accurate speech model.".into(),
                    Err(e) => format!("The speech model could not be downloaded: {e}"),
                };
            }
            Message::TestJarvisVoice => {
                speak_async(
                    "Vetra Jarvis online. All local and cloud AI models are synced and ready to build.",
                    &self.jarvis.voice,
                    &self.jarvis.rate,
                );
                self.status_note = format!("Testing {} via EdgeTTS...", self.jarvis.voice);
            }
            Message::CheckMic => {
                self.status_note = "Checking PipeWire microphone & capture stream...".into();
                return spawn_bg(|| Message::MicStatusUpdated(check_microphone()));
            }
            Message::FixMic => {
                self.status_note = "Unmuting PipeWire/ALSA mic and setting 85% capture gain...".into();
                return spawn_bg(|| Message::MicStatusUpdated(fix_microphone()));
            }
            Message::MicStatusUpdated(mic) => {
                self.status_note = format!("Mic: {}", mic.detail);
                self.mic_status = mic;
            }
            Message::LaunchJarvisTerminal(hands_free) => {
                let ws = self
                    .active_session()
                    .map(|s| s.workspace.clone())
                    .unwrap_or_else(default_workspace);
                launch_jarvis_terminal(&ws, hands_free);
                self.status_note = if hands_free {
                    "Launched Hands-Free Jarvis Terminal ('Say Jarvis ...')".into()
                } else {
                    "Launched Push-to-Talk Jarvis Terminal".into()
                };
            }
            Message::LaunchJarvisHud(hands_free) => {
                launch_jarvis_hud(hands_free);
                self.status_note = if hands_free {
                    "Launched Floating Jarvis Arc-Reactor HUD (Hands-Free)".into()
                } else {
                    "Launched Floating Jarvis Arc-Reactor HUD (Win+J)".into()
                };
            }
            Message::MemoryCategoryChanged(cat) => self.mem_cat_filter = cat,
            Message::MemorySearchChanged(q) => self.mem_search = q,
            Message::MemoryTitleChanged(t) => self.mem_new_title = t,
            Message::MemoryFactChanged(f) => self.mem_new_fact = f,
            Message::MemoryNewCategoryChanged(c) => self.mem_new_cat = c,
            Message::SaveMemoryNote => {
                let fact = self.mem_new_fact.trim().to_string();
                if !fact.is_empty() {
                    let title = if self.mem_new_title.trim().is_empty() {
                        fact.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
                    } else {
                        self.mem_new_title.trim().to_string()
                    };
                    match remember(&self.mem_new_cat, &title, &fact, &["vetra".into()]) {
                        Ok(note) => {
                            self.mem_new_title.clear();
                            self.mem_new_fact.clear();
                            self.vault_stats = vault_stats();
                            self.memories = list_memories(None);
                            self.status_note = format!("Saved [[{}]] to ~/VetraMemory/{}", note.title, note.rel_path);
                        }
                        Err(e) => self.status_note = format!("Memory save error: {e}"),
                    }
                }
            }
            Message::DeleteMemoryNote(rel) => match delete_memory(&rel) {
                Ok(_) => {
                    self.vault_stats = vault_stats();
                    self.memories = list_memories(None);
                    self.status_note = format!("Deleted {rel} from ~/VetraMemory");
                }
                Err(e) => self.status_note = e,
            },
            Message::OpenObsidianVault => {
                self.status_note = open_vault_in_obsidian();
            }
            Message::PullModel(model) => {
                self.status_note = match launch("alacritty", &["-e", "/usr/local/bin/vetra-ollama-chat", "pull", &model]) {
                    Ok(()) => format!("Pulling {model} — click Refresh when done."),
                    Err(e) => e,
                };
            }
            Message::OpenUrl(url) => {
                if let Err(e) = launch("chromium", &["--ozone-platform-hint=auto", &url]) {
                    self.status_note = e;
                }
            }
            Message::StopServer(port) => {
                self.status_note = format!("Stopping the server on port {port}...");
                return spawn_bg(move || {
                    let note = stop_agent_server(port);
                    Message::ServerStopped(note, list_running_servers())
                });
            }
            Message::ServerStopped(note, servers) => {
                self.status_note = note;
                self.servers = servers;
            }
            Message::CopyText(txt) => {
                self.status_note = match copy_to_clipboard(&txt) {
                    Ok(_) => "Copied to clipboard".into(),
                    Err(e) => format!("Clipboard error: {e}"),
                };
            }
            // Harness config mutations
            Message::AnthropicKeyChanged(v) => self.harness.anthropic_key = v,
            Message::AnthropicModelChanged(v) => self.harness.anthropic_model = v,
            Message::GeminiKeyChanged(v) => self.harness.gemini_key = v,
            Message::GeminiModelChanged(v) => self.harness.gemini_model = v,
            Message::OpenAiKeyChanged(v) => self.harness.openai_key = v,
            Message::OpenAiModelChanged(v) => self.harness.openai_model = v,
            Message::OpenRouterKeyChanged(v) => self.harness.openrouter_key = v,
            Message::OpenRouterModelChanged(v) => self.harness.openrouter_model = v,
            Message::CustomUrlChanged(v) => self.harness.custom_base_url = v,
            Message::CustomKeyChanged(v) => self.harness.custom_key = v,
            Message::CustomModelChanged(v) => self.harness.custom_model = v,
            Message::SetAdvisorProvider(v) => self.harness.advisor_provider = v,
            Message::ToggleSandbox => {
                self.harness.agent_sandbox = !self.harness.agent_sandbox;
                self.status_note = if self.harness.agent_sandbox {
                    "Sandbox on: AI commands see only their project. Press Save to keep this.".into()
                } else {
                    "Sandbox off: AI commands can read and change everything you can. Press Save to keep this.".into()
                };
            }
            Message::SandboxExtraChanged(v) => self.harness.sandbox_extra = v,
            Message::TokenLimitChanged(v) => {
                let digits: String = v.chars().filter(char::is_ascii_digit).take(12).collect();
                self.harness.monthly_token_limit = digits.parse().unwrap_or(0);
            }
            Message::SaveHarness => match save_harness_config(&self.harness) {
                Ok(_) => {
                    self.rebuild_model_options();
                    self.status_note = format!(
                        "Saved & synced AI Harness across VetraOS ({} models active)!",
                        self.harness_models.len()
                    );
                    let refused = refused_folders(&self.harness.sandbox_extra);
                    if !refused.is_empty() {
                        self.status_note = format!("Saved, but the AI does not get these: {}.", refused.join("; "));
                    }
                }
                Err(e) => self.status_note = format!("Save failed: {e}"),
            },
            Message::CliLogin(cli) => {
                let cmd_str = match cli.as_str() {
                    "claude" => "claude /login || claude; read -r -p 'Done! Press Enter...'",
                    "gemini" => "gemini; read -r -p 'Done! Press Enter...'",
                    "codex" => "codex login || codex; read -r -p 'Done! Press Enter...'",
                    _ => "opencode; read -r -p 'Done! Press Enter...'",
                };
                let _ = Command::new("alacritty")
                    .args(["-e", "bash", "-c", cmd_str])
                    .spawn();
                self.status_note = format!("Opened {cli} account login terminal.");
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(active) = self.active_session() else {
            return container(text("Loading Vetra AI Studio...")).into();
        };

        // ─── LEFT SIDEBAR (Mobbin v0 / Claude clean recessed rail) ───
        let header = row![
            column![
                text("Vetra AI").size(15).color(TEXT_PRIMARY),
                text("Universal Harness").size(10).color(TEXT_MUTED),
            ]
            .spacing(1),
            horizontal_space(),
            button(text("+ New").size(11))
                .padding([6, 11])
                .style(primary_cta_style)
                .on_press(Message::NewSession),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let nav_link = |lbl: &'static str, active_nav: bool, msg: Message| {
            button(text(lbl).size(12))
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |t, s| sidebar_row_style(t, s, active_nav))
                .on_press(msg)
        };

        let primary_nav = column![
            nav_link("J.A.R.V.I.S. Voice", self.show_jarvis, Message::ToggleJarvisView),
            nav_link("Memory Vault", self.show_memory, Message::ToggleMemoryView),
            nav_link("AI Accounts & Keys", self.show_harness, Message::ToggleHarnessView),
        ]
        .spacing(2);

        let mode_btn = |lbl: &'static str, m: AgentMode| {
            let on = active.mode == m;
            button(container(text(lbl).size(10)).center_x(Length::Fill))
                .width(Length::FillPortion(1))
                .padding([6, 4])
                .style(move |t, s| segmented_item_style(t, s, on))
                .on_press(Message::SetMode(m))
        };

        let mode_bar = container(
            row![
                mode_btn("Chat", AgentMode::Chat),
                mode_btn("Agent", AgentMode::Agentic),
                mode_btn("Advisor", AgentMode::Advisor),
                mode_btn("Swarm", AgentMode::MultiAgent),
            ]
            .spacing(2),
        )
        .width(Length::Fill)
        .padding(3)
        .style(segmented_tray_style);

        // Borderless Harness Models list (Mobbin Claude / Twenty flat row style)
        let mut model_chips = column![].spacing(2);
        if self.harness_models.is_empty() {
            model_chips = model_chips.push(
                text("Pull a local Qwen model below or connect Claude/Gemini/OpenAI.")
                    .size(10)
                    .color(TEXT_MUTED),
            );
        } else {
            for opt in &self.harness_models {
                let pshort = opt.provider.short().to_string();
                let selected = active.provider == pshort && active.model == opt.model_id;
                let dot_col = if pshort == "ollama" {
                    ACCENT_EMERALD
                } else {
                    ACCENT_VIOLET
                };
                model_chips = model_chips.push(
                    button(
                        row![
                            container(Space::with_width(6))
                                .width(Length::Fixed(6.0))
                                .height(Length::Fixed(6.0))
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(dot_col)),
                                    border: Border {
                                        radius: 999.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                            text(&opt.display).size(11).width(Length::Fill),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([6, 9])
                    .style(move |t, s| sidebar_row_style(t, s, selected))
                    .on_press(Message::SelectHarnessModel(pshort, opt.model_id.clone())),
                );
            }
        }

        let models_section = column![
            row![
                text("MODELS").size(9).color(TEXT_MUTED),
                horizontal_space(),
                button(text("Refresh").size(9))
                    .padding([2, 6])
                    .style(|t, s| ghost_pill_style(t, s, false))
                    .on_press(Message::RefreshEnv),
            ]
            .align_y(Alignment::Center),
            slim_scroll(model_chips).height(Length::Fixed(92.0)),
            row![
                button(container(text("Qwen 1.5B").size(9)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([4, 3])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::PullModel("qwen2.5-coder:1.5b".into())),
                button(container(text("Qwen 3B").size(9)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([4, 3])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::PullModel("qwen2.5-coder:3b".into())),
                button(container(text("Qwen 7B").size(9)).center_x(Length::Fill))
                    .width(Length::FillPortion(1))
                    .padding([4, 3])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::PullModel("qwen2.5-coder:7b".into())),
            ]
            .spacing(4),
        ]
        .spacing(5);

        let ws_section = column![
            row![
                text("WORKSPACE").size(9).color(TEXT_MUTED),
                horizontal_space(),
                button(text("Open").size(9))
                    .padding([2, 6])
                    .style(|t, s| ghost_pill_style(t, s, false))
                    .on_press(Message::OpenWorkspace),
            ]
            .align_y(Alignment::Center),
            text_input("/home/vibe/Projects", &active.workspace)
                .on_input(Message::WorkspaceChanged)
                .style(glass_input_style)
                .padding([6, 9])
                .size(11),
        ]
        .spacing(4);

        let mut sess_col = column![].spacing(2);
        for s in &self.sessions {
            let is_cur = s.id == self.active_id && !self.show_harness && !self.show_jarvis && !self.show_memory;
            let (badge, bcol) = match s.mode {
                AgentMode::Chat => ("CH", ACCENT_SKY),
                AgentMode::Agentic => ("AG", ACCENT_EMERALD),
                AgentMode::Advisor => ("AD", ACCENT_VIOLET),
                AgentMode::MultiAgent => ("SW", ACCENT_AMBER),
            };
            sess_col = sess_col.push(
                row![
                    button(
                        column![
                            row![
                                text(&s.title).size(11).width(Length::Fill),
                                text(badge).size(9).color(bcol),
                            ]
                            .spacing(4),
                            text(format!("{} · {} msgs", s.updated_at, s.messages.len()))
                                .size(9)
                                .color(TEXT_MUTED),
                        ]
                        .spacing(1),
                    )
                    .width(Length::Fill)
                    .padding([6, 9])
                    .style(move |t, st| sidebar_row_style(t, st, is_cur))
                    .on_press(Message::SelectSession(s.id.clone())),
                    {
                        let (label, msg) = self.guarded(
                            &format!("chat-{}", s.id),
                            "×",
                            "This deletes the chat for good. Press again to delete it.",
                            Message::DeleteSession(s.id.clone()),
                        );
                        button(text(label).size(11))
                            .padding([4, 6])
                            .style(|t, s| ghost_pill_style(t, s, false))
                            .on_press(msg)
                    },
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            );
        }

        let mut srv_col = column![].spacing(4);
        if self.servers.is_empty() {
            srv_col = srv_col.push(text("No live servers").size(10).color(TEXT_MUTED));
        } else {
            for srv in &self.servers {
                srv_col = srv_col.push(
                    row![
                        text(format!(":{}", srv.port))
                            .size(11)
                            .color(ACCENT_EMERALD)
                            .width(Length::Fill),
                        button(text("Open").size(9))
                            .padding([3, 8])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::OpenUrl(srv.url.clone())),
                        button(text("Stop").size(9))
                            .padding([3, 7])
                            .style(danger_close_style)
                            .on_press(Message::StopServer(srv.port)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
        }

        let sidebar = container(
            column![
                header,
                primary_nav,
                mode_bar,
                models_section,
                ws_section,
                text("RECENT CHATS").size(9).color(TEXT_MUTED),
                slim_scroll(sess_col).height(Length::Fill),
                column![text("LIVE SERVERS").size(9).color(TEXT_MUTED), srv_col].spacing(4),
            ]
            .spacing(10),
        )
        .width(Length::Fixed(272.0))
        .height(Length::Fill)
        .padding([14, 12])
        .style(|_| container::Style {
            background: Some(Background::Color(BG_SIDEBAR)),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                width: 1.0,
                radius: 14.0.into(),
            },
            ..Default::default()
        });

        let right_pane: Element<'_, Message> = if self.show_harness {
            self.view_harness_accounts()
        } else if self.show_jarvis {
            self.view_jarvis_studio()
        } else if self.show_memory {
            self.view_memory_vault()
        } else {
            self.view_chat_pane(active)
        };

        container(row![sidebar, right_pane].spacing(14))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(12)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_CANVAS)),
                ..Default::default()
            })
            .into()
    }

    fn view_harness_accounts(&self) -> Element<'_, Message> {
        let adv_pill = |lbl: &'static str, key: &'static str| {
            let active = self.harness.advisor_provider == key
                || (key == "auto" && self.harness.advisor_provider.is_empty());
            button(text(lbl).size(10))
                .padding([5, 10])
                .style(move |t, s| pill_button_style(t, s, active))
                .on_press(Message::SetAdvisorProvider(key.into()))
        };

        let content = column![
            container(
                column![
                    text("Subscription CLI Accounts (Zero API Fees — Uses Your Existing Logins)")
                        .size(12)
                        .color(ACCENT_EMERALD),
                    row![
                        button(text("Login Claude Code").size(11))
                            .padding([7, 12])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::CliLogin("claude".into())),
                        button(text("Login Gemini CLI").size(11))
                            .padding([7, 12])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::CliLogin("gemini".into())),
                        button(text("Login Codex CLI").size(11))
                            .padding([7, 12])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::CliLogin("codex".into())),
                        button(text("Setup OpenCode").size(11))
                            .padding([7, 12])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::CliLogin("opencode".into())),
                    ]
                    .spacing(7),
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            container(
                column![
                    text("Advisor / Architect / Reviewer Provider (Used in Advisor & Swarm Modes)")
                        .size(12)
                        .color(ACCENT_VIOLET),
                    row![
                        adv_pill("Auto Strongest", "auto"),
                        adv_pill("Claude", "anthropic"),
                        adv_pill("Gemini", "gemini"),
                        adv_pill("OpenAI", "openai"),
                        adv_pill("OpenRouter", "openrouter"),
                        adv_pill("Claude CLI", "claude-cli"),
                        adv_pill("Local Ollama", "ollama"),
                    ]
                    .spacing(5),
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            container(
                column![
                    text("API Keys (Saved chmod 600 & Synced Across VetraOS, Claude Code, Aider & VS Code)")
                        .size(12)
                        .color(ACCENT_SKY),
                    row![
                        column![
                            text("Anthropic Claude API Key").size(10).color(TEXT_SECONDARY),
                            text_input("sk-ant-...", &self.harness.anthropic_key)
                                .on_input(Message::AnthropicKeyChanged)
                                .secure(true)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(2)),
                        column![
                            text("Model").size(10).color(TEXT_SECONDARY),
                            text_input("claude-sonnet-4-20250514", &self.harness.anthropic_model)
                                .on_input(Message::AnthropicModelChanged)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                    ]
                    .spacing(8),
                    row![
                        column![
                            text("Google Gemini API Key").size(10).color(TEXT_SECONDARY),
                            text_input("AIza...", &self.harness.gemini_key)
                                .on_input(Message::GeminiKeyChanged)
                                .secure(true)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(2)),
                        column![
                            text("Model").size(10).color(TEXT_SECONDARY),
                            text_input("gemini-2.5-flash", &self.harness.gemini_model)
                                .on_input(Message::GeminiModelChanged)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                    ]
                    .spacing(8),
                    row![
                        column![
                            text("OpenAI API Key").size(10).color(TEXT_SECONDARY),
                            text_input("sk-...", &self.harness.openai_key)
                                .on_input(Message::OpenAiKeyChanged)
                                .secure(true)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(2)),
                        column![
                            text("Model").size(10).color(TEXT_SECONDARY),
                            text_input("gpt-4.1-mini", &self.harness.openai_model)
                                .on_input(Message::OpenAiModelChanged)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                    ]
                    .spacing(8),
                    row![
                        column![
                            text("OpenRouter API Key (200+ Models)").size(10).color(TEXT_SECONDARY),
                            text_input("sk-or-...", &self.harness.openrouter_key)
                                .on_input(Message::OpenRouterKeyChanged)
                                .secure(true)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(2)),
                        column![
                            text("Model").size(10).color(TEXT_SECONDARY),
                            text_input("anthropic/claude-sonnet-4", &self.harness.openrouter_model)
                                .on_input(Message::OpenRouterModelChanged)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                    ]
                    .spacing(8),
                    row![
                        column![
                            text("Custom OpenAI Base URL (Groq / DeepSeek / vLLM)").size(10).color(TEXT_SECONDARY),
                            text_input("https://api.groq.com/openai/v1", &self.harness.custom_base_url)
                                .on_input(Message::CustomUrlChanged)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(2)),
                        column![
                            text("Key").size(10).color(TEXT_SECONDARY),
                            text_input("gsk_...", &self.harness.custom_key)
                                .on_input(Message::CustomKeyChanged)
                                .secure(true)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                        column![
                            text("Model").size(10).color(TEXT_SECONDARY),
                            text_input("llama-3.3-70b-versatile", &self.harness.custom_model)
                                .on_input(Message::CustomModelChanged)
                                .style(glass_input_style)
                                .padding([6, 9])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                    ]
                    .spacing(8),
                ]
                .spacing(9),
            )
            .width(Length::Fill)
            .padding(12)
            .style(bento_card_style),
            self.view_ai_limits(),
        ]
        .spacing(10);

        column![
            container(
                row![
                    column![
                        text("AI Accounts & Multi-Model Harness").size(15).color(TEXT_PRIMARY),
                        text(&self.status_note).size(10).color(ACCENT_SKY),
                    ]
                    .spacing(2),
                    horizontal_space(),
                    button(text("Back to Chat").size(11))
                        .padding([6, 12])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::ToggleHarnessView),
                    button(text("Save & Sync Harness").size(11))
                        .padding([6, 14])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::SaveHarness),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(bento_card_style),
            slim_scroll(content).height(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// What the AI may touch, and how much it may use.
    fn view_ai_limits(&self) -> Element<'_, Message> {
        let on = self.harness.agent_sandbox;
        let limit = match self.harness.monthly_token_limit {
            0 => String::new(),
            n => n.to_string(),
        };
        container(
            column![
                text("Safety and limits").size(12).color(ACCENT_EMERALD),
                row![
                    button(text(if on { "Command sandbox: ON" } else { "Command sandbox: OFF" }).size(11))
                        .padding([7, 12])
                        .style(move |t, s| pill_button_style(t, s, on))
                        .on_press(Message::ToggleSandbox),
                    text(if on {
                        "Commands of the AI can change only the project folder. Your other files stay hidden."
                    } else {
                        "Commands of the AI can read and change everything you can."
                    })
                    .size(10)
                    .color(if on { TEXT_SECONDARY } else { ACCENT_AMBER }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    column![
                        text("More folders for the AI (separate them with commas)").size(10).color(TEXT_SECONDARY),
                        text_input("~/Documents/designs", &self.harness.sandbox_extra)
                            .on_input(Message::SandboxExtraChanged)
                            .style(glass_input_style)
                            .padding([6, 9])
                            .size(11),
                    ]
                    .spacing(3)
                    .width(Length::FillPortion(2)),
                    column![
                        text("Monthly token limit for cloud models").size(10).color(TEXT_SECONDARY),
                        text_input("No limit", &limit)
                            .on_input(Message::TokenLimitChanged)
                            .style(glass_input_style)
                            .padding([6, 9])
                            .size(11),
                    ]
                    .spacing(3)
                    .width(Length::FillPortion(1)),
                ]
                .spacing(8),
                text(&self.usage_line).size(10).color(TEXT_MUTED),
            ]
            .spacing(9),
        )
        .width(Length::Fill)
        .padding(12)
        .style(bento_card_style)
        .into()
    }

    fn view_jarvis_studio(&self) -> Element<'_, Message> {
        let mut voice_grid = column![].spacing(6);
        for chunk in VOICE_PRESETS.chunks(2) {
            let mut r = row![].spacing(6);
            for (vid, label) in chunk {
                let selected = self.jarvis.voice == *vid;
                r = r.push(
                    button(
                        column![
                            text(*label).size(11).color(TEXT_PRIMARY),
                            text(*vid).size(9).color(TEXT_MUTED),
                        ]
                        .spacing(2),
                    )
                    .width(Length::FillPortion(1))
                    .padding([8, 10])
                    .style(move |t, s| pill_button_style(t, s, selected))
                    .on_press(Message::SetJarvisVoice((*vid).to_string())),
                );
            }
            voice_grid = voice_grid.push(r);
        }

        let rate_pill = |lbl: &'static str, val: &'static str| {
            let on = self.jarvis.rate == val;
            button(text(lbl).size(10))
                .padding([5, 10])
                .style(move |t, s| pill_button_style(t, s, on))
                .on_press(Message::SetJarvisRate(val.into()))
        };

        let mut spoken = row![text("I speak").size(11).color(TEXT_SECONDARY)]
            .spacing(6)
            .align_y(Alignment::Center);
        for (code, name) in vibe_core::jarvis::SPOKEN_LANGUAGES {
            let on = self.jarvis.language() == code;
            spoken = spoken.push(
                button(text(name).size(10))
                    .padding([5, 10])
                    .style(move |t, s| pill_button_style(t, s, on))
                    .on_press(Message::SetSpokenLanguage(code)),
            );
        }

        let hearing: Element<'_, Message> = match self.better_hearing {
            Some(true) => text("More accurate speech model: on").size(10).color(TEXT_MUTED).into(),
            Some(false) => text("Downloading the more accurate speech model...").size(10).color(TEXT_MUTED).into(),
            None => button(text("Get the more accurate speech model (490 MB)").size(10))
                .padding([5, 10])
                .style(|t, s| pill_button_style(t, s, false))
                .on_press(Message::GetBetterHearing)
                .into(),
        };

        let mic_col = if self.mic_status.ready {
            ACCENT_EMERALD
        } else {
            ACCENT_AMBER
        };

        let orb_mode = if self.listening {
            OrbMode::Listening
        } else if self.busy {
            OrbMode::Thinking
        } else {
            let live = read_jarvis_live_state();
            OrbMode::from_str(&live.mode)
        };

        let content = column![
            container(
                row![
                    JarvisOrb::view(self.orb_phase, self.orb_level, orb_mode, 150.0),
                    column![
                        text("J.A.R.V.I.S. Holographic Voice & Multi-Model Mode (Win + J)")
                            .size(13)
                            .color(ACCENT_SKY),
                        text("Real-time 60 FPS Arc-Reactor visualization synced to PipeWire Mic, EdgeTTS neural voice, and your Obsidian Memory Vault (~/VetraMemory).")
                            .size(11)
                            .color(TEXT_SECONDARY),
                        row![
                            button(text("Open Floating Jarvis HUD").size(11))
                                .padding([8, 14])
                                .style(|t, s| pill_button_style(t, s, true))
                                .on_press(Message::LaunchJarvisHud(false)),
                            button(text("Hands-Free HUD").size(11))
                                .padding([8, 12])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::LaunchJarvisHud(true)),
                            button(text("Speak in Chat").size(11))
                                .padding([8, 12])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::StartVoiceListen),
                            button(text("Terminal CLI").size(11))
                                .padding([8, 10])
                                .style(|t, s| pill_button_style(t, s, false))
                                .on_press(Message::LaunchJarvisTerminal(false)),
                        ]
                        .spacing(6),
                    ]
                    .spacing(8)
                    .width(Length::Fill),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(14)
            .style(bento_card_style),
            container(
                column![
                    row![
                        text("PipeWire Microphone Diagnostics & Auto-Fix")
                            .size(12)
                            .color(mic_col),
                        horizontal_space(),
                        text(if self.mic_status.ready { "READY" } else { "NEEDS CHECK" })
                            .size(10)
                            .color(mic_col),
                    ]
                    .align_y(Alignment::Center),
                    text(if self.mic_status.detail.is_empty() {
                        "Click Check Mic to probe PipeWire/WirePlumber input."
                    } else {
                        &self.mic_status.detail
                    })
                    .size(11)
                    .color(TEXT_SECONDARY),
                    row![
                        button(text("Fix Mic (Auto-Unmute & 85% Gain)").size(11))
                            .padding([7, 12])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::FixMic),
                        button(text("Check Mic").size(11))
                            .padding([7, 12])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::CheckMic),
                    ]
                    .spacing(8),
                    spoken,
                    hearing,
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .padding(14)
            .style(bento_card_style),
            container(
                column![
                    row![
                        text("EdgeTTS Neural Voice (Streaming · Smooth & Non-Robotic)")
                            .size(12)
                            .color(ACCENT_VIOLET),
                        horizontal_space(),
                        button(text(if self.jarvis.auto_speak { "Auto-Speak: ON" } else { "Auto-Speak: OFF" }).size(10))
                            .padding([4, 10])
                            .style(|t, s| pill_button_style(t, s, self.jarvis.auto_speak))
                            .on_press(Message::ToggleAutoSpeak),
                        button(text("Test Voice").size(10))
                            .padding([4, 10])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::TestJarvisVoice),
                        button(text("Stop").size(10))
                            .padding([4, 9])
                            .style(danger_close_style)
                            .on_press(Message::StopVoice),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    voice_grid,
                    row![
                        text("Pace:").size(10).color(TEXT_SECONDARY),
                        rate_pill("Calm (-4%)", "-4%"),
                        rate_pill("Normal (+0%)", "+0%"),
                        rate_pill("Smooth (+6%)", "+6%"),
                        rate_pill("Brisk (+14%)", "+14%"),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                ]
                .spacing(10),
            )
            .width(Length::Fill)
            .padding(14)
            .style(bento_card_style),
        ]
        .spacing(10);

        column![
            container(
                row![
                    column![
                        text("J.A.R.V.I.S. Neural Voice Studio").size(15).color(TEXT_PRIMARY),
                        text(&self.status_note).size(10).color(ACCENT_SKY),
                    ]
                    .spacing(2),
                    horizontal_space(),
                    button(text("Back to Chat").size(11))
                        .padding([6, 12])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::ToggleJarvisView),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(bento_card_style),
            slim_scroll(content).height(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_memory_vault(&self) -> Element<'_, Message> {
        let cat_pill = |lbl: &'static str| {
            let on = self.mem_cat_filter.eq_ignore_ascii_case(lbl);
            button(text(lbl).size(10))
                .padding([4, 9])
                .style(move |t, s| pill_button_style(t, s, on))
                .on_press(Message::MemoryCategoryChanged(lbl.into()))
        };
        let new_cat_pill = |lbl: &'static str| {
            let on = self.mem_new_cat.eq_ignore_ascii_case(lbl);
            button(text(lbl).size(9))
                .padding([4, 8])
                .style(move |t, s| pill_button_style(t, s, on))
                .on_press(Message::MemoryNewCategoryChanged(lbl.into()))
        };

        let q = self.mem_search.to_lowercase();
        let mut notes_list = column![].spacing(8);
        let mut shown = 0usize;
        for note in &self.memories {
            if !self.mem_cat_filter.eq_ignore_ascii_case("All")
                && !note.category.eq_ignore_ascii_case(&self.mem_cat_filter)
            {
                continue;
            }
            if !q.is_empty()
                && !note.title.to_lowercase().contains(&q)
                && !note.content.to_lowercase().contains(&q)
            {
                continue;
            }
            shown += 1;
            let cat_col = match note.category.as_str() {
                "Profile" => ACCENT_SKY,
                "Preferences" => ACCENT_VIOLET,
                "Projects" => ACCENT_EMERALD,
                "Daily" => ACCENT_AMBER,
                _ => TEXT_SECONDARY,
            };
            let tags_str = note
                .tags
                .iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" ");
            let protected = matches!(note.rel_path.as_str(), "00-Profile.md" | "01-Preferences.md");
            let mut hdr = row![
                text(format!("[[{}]]", note.title)).size(12).color(TEXT_PRIMARY),
                container(text(&note.category).size(9).color(cat_col))
                    .padding([2, 7])
                    .style(badge_chip_style),
                text(tags_str).size(9).color(TEXT_MUTED),
                horizontal_space(),
                text(&note.updated).size(9).color(TEXT_MUTED),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            if !protected {
                hdr = hdr.push(
                    {
                        let (label, msg) = self.guarded(
                            &format!("note-{}", note.rel_path),
                            "x",
                            "This deletes the note for good. Press again to delete it.",
                            Message::DeleteMemoryNote(note.rel_path.clone()),
                        );
                        button(text(label).size(9))
                            .padding([2, 6])
                            .style(danger_close_style)
                            .on_press(msg)
                    },
                );
            }

            notes_list = notes_list.push(
                container(
                    column![
                        hdr,
                        text(&note.preview).size(11).color(TEXT_SECONDARY),
                    ]
                    .spacing(4),
                )
                .width(Length::Fill)
                .padding([9, 12])
                .style(bento_card_style),
            );
        }
        if shown == 0 {
            notes_list = notes_list.push(
                text("No matching notes in ~/VetraMemory yet — add a permanent memory above or tell Jarvis 'remember that ...'.")
                    .size(11)
                    .color(TEXT_MUTED),
            );
        }

        let add_card = container(
            column![
                row![
                    text("Add Long-Term Memory (Shared by Jarvis, Local Ollama, Claude, Gemini & Obsidian)")
                        .size(11)
                        .color(ACCENT_EMERALD),
                    horizontal_space(),
                    new_cat_pill("Profile"),
                    new_cat_pill("Preferences"),
                    new_cat_pill("Projects"),
                    new_cat_pill("Knowledge"),
                    new_cat_pill("People"),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
                row![
                    text_input("Title (e.g. NAWA Website)", &self.mem_new_title)
                        .on_input(Message::MemoryTitleChanged)
                        .style(glass_input_style)
                        .padding([7, 10])
                        .size(11)
                        .width(Length::FillPortion(1)),
                    text_input("Permanent fact, rule, or project decision to remember...", &self.mem_new_fact)
                        .on_input(Message::MemoryFactChanged)
                        .on_submit(Message::SaveMemoryNote)
                        .style(glass_input_style)
                        .padding([7, 10])
                        .size(11)
                        .width(Length::FillPortion(2)),
                    button(text("+ Remember").size(11))
                        .padding([7, 12])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::SaveMemoryNote),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding(12)
        .style(bento_card_style);

        column![
            container(
                row![
                    column![
                        text("Obsidian Long-Term Memory Vault (~/VetraMemory)").size(15).color(TEXT_PRIMARY),
                        text(format!(
                            "{} notes · {} projects · {} knowledge · {} daily logs · Auto-recalled on every AI turn",
                            self.vault_stats.total_notes,
                            self.vault_stats.projects,
                            self.vault_stats.knowledge,
                            self.vault_stats.daily_logs
                        ))
                        .size(10)
                        .color(ACCENT_VIOLET),
                    ]
                    .spacing(2),
                    horizontal_space(),
                    button(text("Open in Obsidian").size(11))
                        .padding([6, 12])
                        .style(|t, s| pill_button_style(t, s, true))
                        .on_press(Message::OpenObsidianVault),
                    button(text("Back to Chat").size(11))
                        .padding([6, 12])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::ToggleMemoryView),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(bento_card_style),
            add_card,
            row![
                cat_pill("All"),
                cat_pill("Profile"),
                cat_pill("Preferences"),
                cat_pill("Projects"),
                cat_pill("Knowledge"),
                cat_pill("People"),
                cat_pill("Daily"),
                text_input("Search memories...", &self.mem_search)
                    .on_input(Message::MemorySearchChanged)
                    .style(glass_input_style)
                    .padding([5, 10])
                    .size(11),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            slim_scroll(notes_list).height(Length::Fill),
        ]
        .spacing(9)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_chat_pane<'a>(&'a self, active: &'a ChatSession) -> Element<'a, Message> {
        let (mode_lbl, mode_col) = match active.mode {
            AgentMode::Chat => ("CHAT MODE", ACCENT_SKY),
            AgentMode::Agentic => ("AGENTIC · Files + Shell + Servers", ACCENT_EMERALD),
            AgentMode::Advisor => ("ADVISOR · Frontier Plan -> Local Exec", ACCENT_VIOLET),
            AgentMode::MultiAgent => ("SWARM · Architect -> Builder -> Reviewer", ACCENT_AMBER),
        };

        let top_bar = container(
            row![
                column![
                    text(&active.title).size(14).color(TEXT_PRIMARY),
                    text(&self.status_note).size(10).color(TEXT_SECONDARY),
                ]
                .spacing(2),
                horizontal_space(),
                container(text(mode_lbl).size(10).color(mode_col))
                    .padding([4, 10])
                    .style(badge_chip_style),
                container(
                    text(format!("{} · {}", active.provider, active.model))
                        .size(10)
                        .color(ACCENT_SKY),
                )
                .padding([4, 10])
                .style(badge_chip_style),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 14])
        .style(bento_card_style);

        let chat_feed: Element<'_, Message> = if active.messages.is_empty() {
            let starters = column![
                Space::with_height(Length::Fixed(24.0)),
                text("What do you want to build?").size(26).color(TEXT_PRIMARY),
                text("Local GPU Ollama + Claude, Gemini, OpenAI & Obsidian Memory Vault — ready to write files, run servers, and ship.")
                    .size(12)
                    .color(TEXT_SECONDARY),
                Space::with_height(Length::Fixed(18.0)),
                row![
                    button(text("Build a dark landing page & preview on :8080").size(11))
                        .width(Length::FillPortion(1))
                        .padding([12, 14])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::QuickPrompt(
                            "Create a modern dark portfolio site in index.html inspired by React Bits SpotlightCard and ShinyText, start a server on port 8080, and open it in Chromium.".into(),
                        )),
                    button(text("Swarm: Architect + Build + Review a FastAPI server").size(11))
                        .width(Length::FillPortion(1))
                        .padding([12, 14])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::QuickPrompt(
                            "Design, write, and review a clean Python JSON API server in api.py with /health and /tasks endpoints, then start it on port 8000.".into(),
                        )),
                ]
                .spacing(10),
                row![
                    button(text("Audit my workspace files & suggest improvements").size(11))
                        .width(Length::FillPortion(1))
                        .padding([12, 14])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::QuickPrompt(
                            "List all files in my active workspace and summarize the architecture and next steps.".into(),
                        )),
                    button(text("Open J.A.R.V.I.S. Voice Mode & Memory Vault").size(11))
                        .width(Length::FillPortion(1))
                        .padding([12, 14])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::ToggleJarvisView),
                ]
                .spacing(10),
            ]
            .spacing(10)
            .align_x(Alignment::Center)
            .max_width(680.0);

            container(starters)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(24)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into()
        } else {
            let mut feed = column![].spacing(14).padding([8, 12]);
            for msg in &active.messages {
                if msg.role == "user" {
                    let bubble = container(
                        column![
                            row![
                                text("You").size(10).color(TEXT_MUTED),
                                horizontal_space(),
                                text(&msg.timestamp).size(9).color(TEXT_MUTED),
                            ],
                            text(&msg.content).size(13).color(TEXT_PRIMARY),
                        ]
                        .spacing(5),
                    )
                    .padding([11, 15])
                    .width(Length::FillPortion(3))
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.085))),
                        border: Border {
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.11),
                            width: 1.0,
                            radius: 15.0.into(),
                        },
                        ..Default::default()
                    });
                    feed = feed.push(
                        row![Space::with_width(Length::FillPortion(1)), bubble].width(Length::Fill),
                    );
                } else {
                    let mut left_col = column![].spacing(6);
                    for t in &msg.tools_used {
                        let pill_col = if t.ok {
                            ACCENT_EMERALD
                        } else {
                            Color::from_rgb(0.96, 0.38, 0.40)
                        };
                        left_col = left_col.push(
                            container(
                                column![
                                    row![
                                        text(if t.ok { "OK" } else { "ERR" })
                                            .size(9)
                                            .color(pill_col),
                                        text(&t.tool).size(10).color(ACCENT_AMBER),
                                        text(&t.target).size(10).color(TEXT_SECONDARY),
                                    ]
                                    .spacing(7)
                                    .align_y(Alignment::Center),
                                    text(&t.output).size(10).color(TEXT_MUTED),
                                ]
                                .spacing(4),
                            )
                            .width(Length::Fill)
                            .padding([8, 11])
                            .style(|_| container::Style {
                                background: Some(Background::Color(Color::from_rgba(
                                    0.055, 0.055, 0.068, 0.94,
                                ))),
                                border: Border {
                                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                                    width: 1.0,
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            }),
                        );
                    }

                    let (role_col, border_col) = match msg.role.as_str() {
                        "advisor" | "architect" => (
                            ACCENT_VIOLET,
                            Color::from_rgba(0.68, 0.55, 0.98, 0.28),
                        ),
                        "reviewer" => (
                            ACCENT_AMBER,
                            Color::from_rgba(0.96, 0.74, 0.28, 0.28),
                        ),
                        _ => (
                            TEXT_SECONDARY,
                            Color::from_rgba(1.0, 1.0, 1.0, 0.075),
                        ),
                    };
                    let model_lbl = msg.model.as_deref().unwrap_or("Vetra AI");
                    left_col = left_col.push(
                        container(
                            column![
                                row![
                                    text(model_lbl).size(10).color(role_col),
                                    text(&msg.timestamp).size(9).color(TEXT_MUTED),
                                    horizontal_space(),
                                    button(text("Speak").size(9))
                                        .padding([2, 7])
                                        .style(|t, s| ghost_pill_style(t, s, false))
                                        .on_press(Message::SpeakText(msg.content.clone())),
                                    button(text("Copy").size(9))
                                        .padding([2, 7])
                                        .style(|t, s| ghost_pill_style(t, s, false))
                                        .on_press(Message::CopyText(msg.content.clone())),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                                text(&msg.content).size(13).color(TEXT_PRIMARY),
                            ]
                            .spacing(7),
                        )
                        .width(Length::Fill)
                        .padding([12, 16])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(Color::from_rgba(
                                0.078, 0.078, 0.092, 0.88,
                            ))),
                            border: Border {
                                color: border_col,
                                width: 1.0,
                                radius: 14.0.into(),
                            },
                            ..Default::default()
                        }),
                    );

                    feed = feed.push(
                        row![
                            left_col.width(Length::FillPortion(4)),
                            Space::with_width(Length::FillPortion(1)),
                        ]
                        .width(Length::Fill),
                    );
                }
            }

            if self.busy {
                let (written, step) = &self.live;
                let step = if step.is_empty() { self.status_note.as_str() } else { step.as_str() };
                let mut bubble = column![text(step.to_string()).size(11).color(ACCENT_SKY)].spacing(6);
                // The end is what is new; laying out a very long text 30 times a second is slow
                let skip = written.chars().count().saturating_sub(2400);
                let tail: String = written.chars().skip(skip).collect();
                if !tail.trim().is_empty() {
                    bubble = bubble.push(text(tail).size(13).color(TEXT_PRIMARY));
                }
                feed = feed.push(container(bubble).padding([8, 12]).style(badge_chip_style));
            }

            slim_scroll(feed).height(Length::Fill).anchor_bottom().into()
        };

        let mut pane = column![top_bar, chat_feed].spacing(10);

        // Staging approval tray (appears when the agent has staged files)
        if !self.staged_files.is_empty() {
            let mut files = column![].spacing(3);
            for f in &self.staged_files {
                let rel = f.rel_path.clone();
                let open = self.preview.as_ref().is_some_and(|(p, _)| *p == rel);
                files = files.push(
                    row![
                        text(format!("{} {}", if f.is_new { "new" } else { "changed" }, f.rel_path))
                            .size(11)
                            .color(TEXT_SECONDARY)
                            .width(Length::Fill),
                        button(text(if open { "Hide" } else { "View" }).size(10))
                            .padding([3, 9])
                            .style(move |t, s| ghost_pill_style(t, s, open))
                            .on_press(Message::PreviewStaged(rel.clone())),
                        button(text("Apply").size(10))
                            .padding([3, 9])
                            .style(|t, s| ghost_pill_style(t, s, true))
                            .on_press(Message::ApplyStagedFile(rel.clone())),
                        {
                            let (label, msg) = self.guarded(
                                &format!("discard:{rel}"),
                                "Discard",
                                "This throws away the staged change of this file. Press again to discard it.",
                                Message::DiscardStagedFile(rel.clone()),
                            );
                            button(text(label).size(10))
                                .padding([3, 9])
                                .style(|t, s| ghost_pill_style(t, s, false))
                                .on_press(msg)
                        },
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
            let listed = Length::Fixed(self.staged_files.len().min(4) as f32 * 26.0);
            let tray = container(
                column![
                    row![
                        column![
                            text(format!(
                                "Staging Preview ({} file(s) waiting for you)",
                                self.staged_files.len()
                            ))
                            .size(11)
                            .color(ACCENT_AMBER),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text("Apply All").size(11))
                            .padding([6, 12])
                            .style(|t, s| pill_button_style(t, s, true))
                            .on_press(Message::ApplyStaging),
                        {
                            let (label, msg) = self.guarded(
                                "discard-staging",
                                "Discard",
                                "This throws away all staged changes. Press again to discard them.",
                                Message::DiscardStaging,
                            );
                            button(text(label).size(11))
                                .padding([6, 10])
                                .style(danger_close_style)
                                .on_press(msg)
                        },
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    slim_scroll(files).height(listed),
                ]
                .spacing(6),
            );
            pane = pane.push(
                tray.width(Length::Fill)
                .padding([8, 12])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.18, 0.13, 0.04, 0.75))),
                    border: Border {
                        color: Color::from_rgba(0.98, 0.76, 0.28, 0.45),
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        if let Some((rel, diff)) = &self.preview {
            pane = pane.push(view_diff(rel, diff));
        }

        let composer_placeholder = format!(
            "Prompt {} ({:?}) in {}...",
            active.model, active.mode, active.workspace
        );

        // v0 / Claude Mobbin-inspired 2-row elevated composer card
        let stg_on = active.staging_enabled;
        let composer = container(
            column![
                text_input(&composer_placeholder, &self.input)
                    .on_input(Message::InputChanged)
                    .on_submit(Message::SendPrompt)
                    .style(glass_input_style)
                    .padding([11, 13])
                    .size(13),
                row![
                    button(
                        text(if self.listening {
                            "● Listening..."
                        } else {
                            "Mic"
                        })
                        .size(11)
                        .color(if self.listening {
                            ACCENT_EMERALD
                        } else {
                            TEXT_SECONDARY
                        })
                    )
                    .padding([6, 11])
                    .style(|t, s| ghost_pill_style(t, s, self.listening))
                    .on_press(Message::StartVoiceListen),
                    button(
                        text(if self.jarvis.auto_speak { "Voice: ON" } else { "Voice: OFF" })
                            .size(10)
                            .color(if self.jarvis.auto_speak {
                                ACCENT_EMERALD
                            } else {
                                TEXT_MUTED
                            })
                    )
                    .padding([6, 10])
                    .style(|t, s| ghost_pill_style(t, s, self.jarvis.auto_speak))
                    .on_press(Message::ToggleAutoSpeak),
                    button(
                        text(if stg_on { "Staging: SAFE" } else { "Staging: OFF" })
                            .size(10)
                            .color(if stg_on { ACCENT_AMBER } else { TEXT_MUTED })
                    )
                    .padding([6, 10])
                    .style(move |t, s| ghost_pill_style(t, s, stg_on))
                    .on_press(Message::ToggleStaging),
                    button(text("Mute").size(10).color(TEXT_MUTED))
                        .padding([6, 9])
                        .style(|t, s| ghost_pill_style(t, s, false))
                        .on_press(Message::StopVoice),
                    horizontal_space(),
                    if self.busy {
                        button(text(if self.turn.is_stopped() { "Stopping..." } else { "Stop" }).size(12))
                            .padding([7, 16])
                            .style(danger_close_style)
                            .on_press(Message::StopTurn)
                    } else {
                        button(text("Send ↑").size(12))
                            .padding([7, 16])
                            .style(primary_cta_style)
                            .on_press(Message::SendPrompt)
                    },
                ]
                .spacing(4)
                .align_y(Alignment::Center),
                text(&self.usage_line).size(9).color(TEXT_MUTED),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(composer_card_style);

        pane.push(composer)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// Removed lines in red, added ones in green, with what surrounds them.
fn view_diff<'a>(rel: &'a str, diff: &'a Result<Vec<DiffLine>, String>) -> Element<'a, Message> {
    const MAX_LINES: usize = 600;
    let red = Color::from_rgb(0.98, 0.52, 0.52);
    let mut lines = column![].spacing(1).width(Length::Fill);
    match diff {
        Err(why) => lines = lines.push(text(why).size(11).color(TEXT_SECONDARY)),
        Ok(list) if list.is_empty() => {
            lines = lines.push(text("The staged file is the same as the present one.").size(11).color(TEXT_SECONDARY));
        }
        Ok(list) => {
            for line in list.iter().take(MAX_LINES) {
                let (shown, color) = match line {
                    DiffLine::Same(l) => (format!("  {l}"), TEXT_SECONDARY),
                    DiffLine::Removed(l) => (format!("- {l}"), red),
                    DiffLine::Added(l) => (format!("+ {l}"), ACCENT_EMERALD),
                    DiffLine::Skipped(n) => (format!("  ... {n} unchanged line(s)"), TEXT_MUTED),
                };
                lines = lines.push(text(shown).size(11).color(color).font(iced::Font::MONOSPACE));
            }
            if list.len() > MAX_LINES {
                let more = format!("{} more line(s). Open the file to see them.", list.len() - MAX_LINES);
                lines = lines.push(text(more).size(11).color(ACCENT_AMBER));
            }
        }
    }
    container(column![text(rel).size(11).color(ACCENT_AMBER), slim_scroll(lines).height(Length::Fixed(240.0))].spacing(6))
        .width(Length::Fill)
        .padding([10, 12])
        .style(bento_card_style)
        .into()
}
