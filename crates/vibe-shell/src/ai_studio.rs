mod glyphs;
mod jarvis_orb;
mod theme;
mod ui;
#[path = "studio_view.rs"]
mod view;

use iced::{window, Alignment, Element, Length, Padding, Subscription, Task, Theme};
use jarvis_orb::{JarvisOrb, OrbMode};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use theme::*;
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
    load_jarvis_config, read_jarvis_live_state, change_jarvis_config, speak_async, stop_speaking,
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
        platform_specific: ui::window_named("vetra-ai-studio"),
        ..window::Settings::default()
    };

    iced::application("AI Studio", AiStudio::update, AiStudio::view)
    .theme(|_| Theme::Dark)
    .subscription(AiStudio::subscription)
    .window(settings)
    .font(ICON_FONT)
    .default_font(INTER)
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
    /// What Jarvis calls the person
    SetAddress(String),
    SetCity(String),
    /// Which model talks: "auto" or "same"
    SetTalkModel(String),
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
    orb_pace: f32,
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
            orb_pace: 1.0,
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
            status_note: "Looking for models...".into(),
        };

        state.refresh_usage();
        let init = load_env(ws);
        (state, init)
    }

    fn refresh_usage(&mut self) {
        let (month, chat) = usage_summary(&self.active_id);
        self.usage_line = format!("Online models. This chat: {}. This month: {}.", chat.describe(), month.describe());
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

    fn change_jarvis(&mut self, change: impl FnOnce(&mut JarvisConfig)) -> Result<(), String> {
        let (now, saved) = change_jarvis_config(change);
        self.jarvis = now;
        saved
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
                self.status_note = if self.harness_models.is_empty() {
                    "Choose a model first: open Models and accounts.".into()
                } else {
                    String::new()
                };
            }
            Message::RefreshEnv => {
                let ws = self
                    .active_session()
                    .map(|s| s.workspace.clone())
                    .unwrap_or_else(default_workspace);
                self.status_note = "Looking for models...".into();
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
                    // Jarvis itself may have changed it: "call me boss"
                    self.jarvis = load_jarvis_config();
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
                let live = read_jarvis_live_state();
                jarvis_orb::advance(&mut self.orb_phase, &mut self.orb_pace, OrbMode::from_str(&live.mode), 0.033);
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
                        "The AI asks before it changes your files.".into()
                    } else {
                        "The AI changes the files in the folder directly.".into()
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
                            self.status_note = format!("Changes taken: {n}");
                        }
                        Err(e) => {
                            self.refresh_staged(&ws);
                            self.status_note = format!("Not all changes were taken: {e}");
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
                    self.status_note = "The changes were thrown away.".into();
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
                        Ok(()) => format!("{rel} is changed."),
                        Err(e) => format!("{rel} was not changed: {e}"),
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
                        Ok(()) => format!("The change of {rel} was thrown away."),
                        Err(e) => format!("The change of {rel} is still there: {e}"),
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
                    self.status_note = format!("{model} answers from now on.");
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
                    AgentMode::Agentic => format!("{} is working...", sess.model),
                    AgentMode::Advisor => "Making the plan, then building it...".into(),
                    AgentMode::MultiAgent => "The team is working: plan, build, check...".into(),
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
                        "Files with changes that wait for you: {}",
                        self.staged_files.len()
                    )
                } else if self.jarvis.enabled && self.jarvis.auto_speak {
                    "Reading the answer aloud.".into()
                } else {
                    String::new()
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
                self.status_note = "Speak now. It stops when you pause.".into();
                return spawn_bg(|| Message::VoiceListenDone(listen_once()));
            }
            Message::VoiceListenDone(res) => {
                self.listening = false;
                if res.ok && !res.text.trim().is_empty() {
                    self.input = res.text.trim().to_string();
                    self.status_note = format!("Heard: {}", self.input);
                    return self.update(Message::SendPrompt);
                } else {
                    self.status_note = if res.error.is_empty() {
                        "Nothing was heard. Open Jarvis and press Repair next to the microphone.".into()
                    } else {
                        res.error
                    };
                }
            }
            Message::SpeakText(txt) => {
                speak_async(&txt, &self.jarvis.voice, &self.jarvis.rate);
                self.status_note = "Reading aloud...".into();
            }
            Message::StopVoice => {
                stop_speaking();
                self.status_note = "Stopped reading.".into();
            }
            Message::ToggleAutoSpeak => {
                let on = !self.jarvis.auto_speak;
                let _ = self.change_jarvis(|c| c.auto_speak = on);
                self.status_note = if self.jarvis.auto_speak {
                    "Answers are read aloud.".into()
                } else {
                    "Answers are not read aloud any more.".into()
                };
            }
            Message::SetJarvisVoice(v) => {
                let _ = self.change_jarvis(|c| c.voice = v);
                self.status_note = "Voice changed.".into();
            }
            Message::SetJarvisRate(r) => {
                let _ = self.change_jarvis(|c| c.rate = r);
                self.status_note = "Pace changed.".into();
            }
            Message::SetAddress(name) => {
                self.status_note = match self.change_jarvis(|c| c.set_address(&name)) {
                    Ok(()) => "Jarvis will remember that.".into(),
                    Err(e) => format!("This could not be saved: {e}"),
                };
            }
            Message::SetTalkModel(choice) => {
                self.status_note = match self.change_jarvis(|c| c.set_talk_model(&choice)) {
                    Ok(()) => "Jarvis uses it from the next question on.".into(),
                    Err(e) => format!("This could not be saved: {e}"),
                };
            }
            Message::SetCity(city) => {
                // As it is typed, so that a space at the end does not disappear
                let saved = self.change_jarvis(|c| {
                    c.extra.insert("city".into(), city.into());
                });
                if let Err(e) = saved {
                    self.status_note = format!("The city could not be saved: {e}");
                }
            }
            Message::SetSpokenLanguage(language) => {
                self.status_note = match self.change_jarvis(|c| c.set_language(language)) {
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
                self.status_note = "This is how it sounds.".into();
            }
            Message::CheckMic => {
                self.status_note = "Checking the microphone...".into();
                return spawn_bg(|| Message::MicStatusUpdated(check_microphone()));
            }
            Message::FixMic => {
                self.status_note = "Turning the microphone on and setting its volume...".into();
                return spawn_bg(|| Message::MicStatusUpdated(fix_microphone()));
            }
            Message::MicStatusUpdated(mic) => {
                self.status_note = if mic.ready { "The microphone works.".into() } else { "The microphone is not ready.".into() };
                self.mic_status = mic;
            }
            Message::LaunchJarvisTerminal(hands_free) => {
                let ws = self
                    .active_session()
                    .map(|s| s.workspace.clone())
                    .unwrap_or_else(default_workspace);
                launch_jarvis_terminal(&ws, hands_free);
                self.status_note = if hands_free {
                    "Jarvis listens in the terminal.".into()
                } else {
                    "Jarvis is open in the terminal.".into()
                };
            }
            Message::LaunchJarvisHud(hands_free) => {
                launch_jarvis_hud(hands_free);
                self.status_note = if hands_free {
                    "Jarvis keeps listening. Say \"Jarvis\" first.".into()
                } else {
                    "Jarvis is open.".into()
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
                            self.status_note = format!("Remembered: {}", note.title);
                        }
                        Err(e) => self.status_note = format!("Not saved: {e}"),
                    }
                }
            }
            Message::DeleteMemoryNote(rel) => match delete_memory(&rel) {
                Ok(_) => {
                    self.vault_stats = vault_stats();
                    self.memories = list_memories(None);
                    self.status_note = "The note is deleted.".into();
                }
                Err(e) => self.status_note = e,
            },
            Message::OpenObsidianVault => {
                self.status_note = open_vault_in_obsidian();
            }
            Message::PullModel(model) => {
                self.status_note = match launch("alacritty", &["-e", "/usr/local/bin/vetra-ollama-chat", "pull", &model]) {
                    Ok(()) => "The download runs in its own window. Press Look again when it is done.".into(),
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
                    Ok(_) => "Copied.".into(),
                    Err(e) => format!("Not copied: {e}"),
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
                    "The AI stays in its folder. Press Save to keep this.".into()
                } else {
                    "The AI can reach all your files. Press Save to keep this.".into()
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
                    self.status_note = "Saved.".into();
                    let refused = refused_folders(&self.harness.sandbox_extra);
                    if !refused.is_empty() {
                        self.status_note = format!("Saved, but the AI does not get these: {}.", refused.join("; "));
                    }
                }
                Err(e) => self.status_note = format!("Not saved: {e}"),
            },
            Message::CliLogin(cli) => {
                let cmd_str = match cli.as_str() {
                    "claude" => "claude /login || claude; read -r -p 'Done. Press Enter to close.'",
                    "gemini" => "gemini; read -r -p 'Done. Press Enter to close.'",
                    "codex" => "codex login || codex; read -r -p 'Done. Press Enter to close.'",
                    _ => "opencode; read -r -p 'Done. Press Enter to close.'",
                };
                let _ = Command::new("alacritty")
                    .args(["-e", "bash", "-c", cmd_str])
                    .spawn();
                self.status_note = "Sign in in the window that opened.".into();
            }
        }
        Task::none()
    }
}
