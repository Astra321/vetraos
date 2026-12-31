mod glyphs;
mod jarvis_orb;
mod theme;
mod ui;
#[path = "hud_view.rs"]
mod view;

use iced::{window, Alignment, Element, Length, Padding, Subscription, Task, Theme};
use jarvis_orb::{JarvisOrb, OrbMode};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use theme::*;
use vibe_core::agent::{
    default_workspace, load_all_sessions, new_session, record_command, record_forgotten, run_chat_turn, run_jarvis_turn, run_screen_turn,
    AgentMode, ChatSession,
};
use vibe_core::apps::{default_apps, discover_desktop_apps, discover_windows_exes, AppEntry};
use vibe_core::commands::{self, Condition, Intent, PowerAction, Watch};
use vibe_core::jarvis::{
    check_microphone, fix_microphone, listen_once, listen_quietly, load_jarvis_config, read_jarvis_live_state,
    spoken_to_jarvis, stop_speaking, write_jarvis_live_state, JarvisConfig, JarvisLiveState,
    ListenResult, MicStatus,
};
use vibe_core::talk;
use vibe_core::turn::{run_in_turn, TurnHandle};
use vibe_core::voice::{self, Speech};
use vibe_core::memory::{
    build_memory_context, ensure_vault, open_vault_in_obsidian, remember, vault_stats, VaultStats,
};

/// The value after `name` on the command line
fn option(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

/// Right after login the program that shows notifications may still be starting
fn notify(text: &str) {
    for _ in 0..20 {
        if Command::new("notify-send").args(["-a", "Jarvis", "-u", "critical", "Reminder", text]).status().is_ok_and(|s| s.success()) {
            return;
        }
        thread::sleep(Duration::from_millis(500));
    }
}

/// After login: sets the reminders again, and tells what was due while the computer was off
fn restore_reminders() {
    let Some(missed) = commands::restore_reminders() else { return };
    notify(&missed);
    let cfg = load_jarvis_config();
    if let Err(e) = vibe_core::jarvis::speak_blocking(&commands::addressed(&missed, cfg.address()), &cfg.voice, &cfg.rate) {
        vibe_core::diagnostics::log_warn("jarvis-voice", "REMINDER_NOT_SPOKEN", &e, "");
    }
}

/// A reminder is due. systemd starts this, so it also works when the window is closed.
fn deliver_reminder(text: &str) {
    notify(text);
    if let Some(id) = option("--id") {
        commands::reminder_done(&id);
    }
    let cfg = load_jarvis_config();
    let said = if text.starts_with("The timer for") || text == "It is time" { format!("{text}.") } else { format!("A reminder. {text}.") };
    let said = commands::addressed(&said, cfg.address());
    if let Err(e) = vibe_core::jarvis::speak_blocking(&said, &cfg.voice, &cfg.rate) {
        // The notification stays on the screen, so the reminder is not lost
        vibe_core::diagnostics::log_warn("jarvis-voice", "REMINDER_NOT_SPOKEN", &e, "");
    }
}

/// For Jarvis in the terminal: the same requests, answered as one line of JSON
fn answer_for_terminal(said: &str, from_model: bool) {
    let answer = match commands::understand(said, &programs()) {
        _ if from_model => {
            let a = commands::carry_out_for_model(said, &programs());
            serde_json::json!({ "handled": true, "ok": a.ok, "reply": a.reply })
        }
        Some(all) if !matches!(all[0], Intent::LookAtScreen(_)) => {
            let a = commands::carry_out(&all);
            if all.iter().any(Intent::for_the_diary) {
                vibe_core::memory::log_daily_interaction("Jarvis", said, &a.reply, "itself");
            }
            serde_json::json!({ "handled": true, "ok": a.ok, "reply": a.reply })
        }
        _ => serde_json::json!({ "handled": false }),
    };
    println!("{answer}");
}

fn programs() -> Vec<AppEntry> {
    let mut all = default_apps();
    all.extend(discover_desktop_apps());
    all.extend(discover_windows_exes());
    all
}

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vetra-jarvis-hud");
    if let Some(text) = option("--remind") {
        deliver_reminder(&text);
        return Ok(());
    }
    if std::env::args().any(|a| a == "--restore-reminders") {
        restore_reminders();
        return Ok(());
    }
    // For Jarvis in the terminal: what it remembers, for a question
    if let Some(question) = option("--recall") {
        let now = chrono::Local::now().naive_local();
        println!("{}", serde_json::json!({ "summary": vibe_core::lookback::summary(now), "about": vibe_core::lookback::about(&question, now) }));
        return Ok(());
    }
    for (name, from_model) in [("--do", false), ("--do-for-model", true)] {
        if let Some(said) = option(name) {
            answer_for_terminal(&said, from_model);
            return Ok(());
        }
    }
    let hands_free = std::env::args().any(|a| a == "--hands-free");
    let settings = window::Settings {
        size: WINDOW,
        min_size: Some(iced::Size::new(400.0, 520.0)),
        position: window::Position::Centered,
        decorations: true,
        resizable: true,
        platform_specific: ui::window_named("vetra-jarvis-hud"),
        ..window::Settings::default()
    };

    iced::application("Jarvis", JarvisHud::update, JarvisHud::view)
    .theme(|_| Theme::Dark)
    .subscription(JarvisHud::subscription)
    .window(settings)
    .font(ICON_FONT)
    .default_font(INTER)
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
    Resized(iced::Size),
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
    /// How the computer is doing, every two seconds
    Vitals(Condition),
    /// Asked for by voice or in writing; happens only after a press
    AskPower(PowerAction, String),
    ConfirmPower,
    KeepOn,
    PowerFailed(String),
    /// "Stop", "never mind"
    Quieted,
    /// Keeps the written sentence for good
    Remember,
    OpenObsidianVault,
    OpenAiStudio,
}

/// A question about switching off disappears after this long
const POWER_QUESTION: Duration = Duration::from_secs(30);

const WINDOW: iced::Size = iced::Size::new(500.0, 700.0);

struct JarvisHud {
    window: iced::Size,
    phase: f32,
    pace: f32,
    last_tick: Instant,
    vitals: Condition,
    watch: Arc<Mutex<Watch>>,
    /// Problems that were already mentioned, without their numbers
    mentioned: Vec<String>,
    /// A problem Jarvis will speak about as soon as nobody is talking
    to_mention: Option<String>,
    power: Option<(PowerAction, Instant)>,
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
    busy: bool,
    mic_fixing: bool,
    /// Set by Mute: what the running recording hears must not be acted on
    discard_recording: bool,
    turn: TurnHandle,
    /// The answer is spoken with this while it is still being written
    speech: Arc<Mutex<Option<Speech>>>,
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
        let session = if let Some(existing) = sessions.drain(..).find(|s| s.title == "Jarvis" || s.title.starts_with("Jarvis ·")) {
            // Its name until version 2.8.1 was longer
            vibe_core::agent::ChatSession { title: "Jarvis".into(), ..existing }
        } else {
            let mut s = new_session(
                "qwen2.5-coder:3b".into(),
                AgentMode::Agentic,
                Some(default_workspace()),
            );
            s.title = "Jarvis".into();
            let _ = vibe_core::agent::save_session(&s);
            s
        };

        let hello = format!("{}. How can I help?", commands::greeting(chrono::Timelike::hour(&chrono::Local::now())));
        let last_reply = commands::addressed(&hello, jarvis_cfg.address());

        let hud = Self {
            window: WINDOW,
            phase: 0.0,
            pace: 1.0,
            last_tick: Instant::now(),
            vitals: Condition::default(),
            watch: Arc::default(),
            mentioned: Vec::new(),
            to_mention: None,
            power: None,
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
            last_reply,
            status_line: "One moment...".into(),
            input: String::new(),
            busy: false,
            mic_fixing: false,
            discard_recording: false,
            turn: TurnHandle::new(""),
            speech: Arc::default(),
            answering: false,
            follow_up_until: None,
            addressed: false,
            consecutive_listen_errors: 0,
        };

        let init = spawn_bg(
            || Message::LoadedInit(check_microphone(), vault_stats()),
            Message::LoadedInit(MicStatus::default(), VaultStats::default()),
        );
        // Everything that takes seconds happens before the first question, not after it
        let session = hud.session.clone();
        thread::spawn(move || {
            voice::keep();
            voice::prepare(&[vibe_core::agent::ONE_MOMENT]);
        });
        thread::spawn(move || talk::warm_up(&session, talk::SELDOM));
        // The load is the difference between two looks
        let first_look = hud.look(400);
        (hud, Task::batch([init, first_look]))
    }

    /// Reads the numbers next to the hologram
    fn look(&self, after_ms: u64) -> Task<Message> {
        let watch = Arc::clone(&self.watch);
        spawn_bg(
            move || {
                thread::sleep(Duration::from_millis(after_ms));
                Message::Vitals(watch.lock().unwrap_or_else(|e| e.into_inner()).look())
            },
            Message::Vitals(Condition::default()),
        )
    }

    /// Speaks `words` and returns to rest
    fn speak(&mut self, words: String) -> Task<Message> {
        self.orb_mode = OrbMode::Speaking;
        self.status_line = String::new();
        spawn_bg(
            move || {
                // Voice and pace may have been changed in AI Studio in the meantime
                let cfg = load_jarvis_config();
                Message::SpeechDone(vibe_core::jarvis::speak_blocking(&words, &cfg.voice, &cfg.rate))
            },
            Message::SpeechDone(Err("the voice stopped by itself".into())),
        )
    }

    /// Remembers new problems and forgets those that are over
    fn note_concerns(&mut self) {
        let kind = |c: &String| c.chars().take_while(|c| !c.is_ascii_digit()).collect::<String>();
        let now = self.vitals.concerns();
        self.mentioned.retain(|m| now.iter().any(|c| kind(c) == *m));
        if let Some(new) = now.iter().find(|c| !self.mentioned.contains(&kind(c))) {
            self.mentioned.push(kind(new));
            self.to_mention = Some(commands::addressed(&format!("Excuse me. I thought you should know: {new}."), load_jarvis_config().address()));
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        // Slow movement needs only half the pictures: at rest, and while it waits for its name in silence.
        // Without a graphics card a picture takes about 13 ms.
        let slow = self.orb_mode == OrbMode::Idle || (self.orb_mode == OrbMode::Listening && self.audio_level < 0.14);
        let resting = slow && self.phase > 6.0;
        Subscription::batch([
            iced::time::every(Duration::from_millis(if resting { 60 } else { 30 })).map(|_| Message::Tick),
            window::resize_events().map(|(_, size)| Message::Resized(size)),
        ])
    }

    /// `addressed`: what is heard is meant for Jarvis even without its name.
    fn start_listening(&mut self, addressed: bool) -> Task<Message> {
        self.busy = true;
        self.addressed = addressed;
        self.discard_recording = false;
        self.orb_mode = OrbMode::Listening;
        self.status_line = if addressed {
            "Speak now. I stop when you pause.".into()
        } else {
            format!("Say \"{}\" first.", self.jarvis_cfg.wake_word)
        };
        write_jarvis_live_state(&JarvisLiveState {
            mode: "listening".into(),
            level: 0.25,
            ..Default::default()
        });
        let session = self.session.clone();
        // Waiting for the name can go on all day, then once in a while is enough
        let every = if addressed { talk::OFTEN } else { talk::SELDOM };
        thread::spawn(move || talk::warm_up(&session, every));
        spawn_bg(
            move || {
                Message::ListenDone(if addressed { listen_once() } else { listen_quietly() })
            },
            Message::ListenDone(ListenResult {
                ok: false,
                text: String::new(),
                error: "The recording stopped by itself.".into(),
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
        self.recalled_memories.clear();
        self.status_line = if self.swarm_mode { "The team is working..." } else { "One moment..." }.into();

        let team = self.swarm_mode;
        let mut sess = self.session.clone();
        sess.mode = if team { AgentMode::MultiAgent } else { AgentMode::Agentic };
        write_jarvis_live_state(&JarvisLiveState {
            mode: if team { "building" } else { "thinking" }.into(),
            level: 0.45,
            heard: clean.clone(),
            model: sess.model.clone(),
            ..Default::default()
        });

        let turn = self.turn.clone();
        // Each answer has its own, so that a late one never speaks into the next
        self.speech = Arc::default();
        let speech = Arc::clone(&self.speech);
        spawn_bg(
            move || {
                run_in_turn(&turn, || {
                    // What Jarvis can do by itself happens at once and needs no model
                    match commands::understand(&clean, &programs()).as_deref() {
                        Some([Intent::Power(action)]) => Message::AskPower(*action, clean),
                        Some([Intent::Quiet]) => Message::Quieted,
                        Some([Intent::LookAtScreen(question)]) => {
                            Message::TurnDone(run_screen_turn(sess, question), Vec::new(), vault_stats())
                        }
                        Some([Intent::Forget(what)]) => {
                            let answer = commands::carry_out(&[Intent::Forget(what.clone())]);
                            Message::TurnDone(record_forgotten(sess, what, &answer), Vec::new(), vault_stats())
                        }
                        Some(all) => {
                            let answer = commands::carry_out(all);
                            let diary = all.iter().any(Intent::for_the_diary);
                            Message::TurnDone(record_command(sess, &clean, &answer, diary), Vec::new(), vault_stats())
                        }
                        None => {
                            let recalled = build_memory_context(&clean).1;
                            let done = if team {
                                run_chat_turn(sess, clean)
                            } else {
                                let cfg = load_jarvis_config();
                                *speech.lock().unwrap_or_else(|e| e.into_inner()) = Some(Speech::new(&cfg.voice, &cfg.rate));
                                run_jarvis_turn(sess, clean, move |sentence| {
                                    if let Some(s) = speech.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                                        s.say(sentence);
                                    }
                                })
                            };
                            Message::TurnDone(done, recalled, vault_stats())
                        }
                    }
                })
            },
            Message::TurnError("Something went wrong with this answer. Please ask again.".into()),
        )
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Tick => {
                let passed = self.last_tick.elapsed().as_secs_f32();
                self.last_tick = Instant::now();
                jarvis_orb::advance(&mut self.phase, &mut self.pace, self.orb_mode, passed);
                if self.power.is_some_and(|(_, since)| since.elapsed() > POWER_QUESTION) {
                    self.power = None;
                    self.status_line = "I leave the computer on.".into();
                }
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
                    if voice::is_speaking() {
                        self.orb_mode = OrbMode::Speaking;
                    } else if self.orb_mode == OrbMode::Speaking {
                        self.orb_mode = OrbMode::Thinking;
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
                self.status_line = "Press Speak when you need me.".into();
                if self.hands_free {
                    return self.update(Message::AutoListen);
                }
            }
            Message::AutoListen => {
                if self.hands_free && !self.busy {
                    if let Some(words) = self.to_mention.take() {
                        self.last_reply = words.clone();
                        return self.speak(words);
                    }
                    return self.start_listening(self.follow_up_until.is_some_and(|t| Instant::now() < t));
                }
            }
            Message::Resized(size) => self.window = size,
            Message::StopTurn => {
                if self.answering {
                    self.turn.stop();
                    voice::stop();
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
                    self.status_line = "I am quiet. The recording is thrown away.".into();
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
                        self.status_line = "I stopped listening.".into();
                        return Task::none();
                    }
                    let request = match spoken_to_jarvis(&heard, &self.jarvis_cfg.wake_word) {
                        Some(rest) => rest,
                        None if self.addressed || !self.hands_free => heard,
                        None => {
                            // Other people talking: neither kept nor sent anywhere
                            self.orb_mode = OrbMode::Idle;
                            return listen_again(20);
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
                        "I heard nothing. Press Speak and try again.".into()
                    } else {
                        res.error
                    };
                    self.status_line = err_txt.clone();
                    // Silence and voices from a television are normal while waiting for the name
                    let silence = ["No voice", "No speech", "Could not catch", "did not understand"].iter().any(|s| err_txt.contains(s));
                    if self.hands_free && silence {
                        self.consecutive_listen_errors = 0;
                        return listen_again(20);
                    }
                    if self.hands_free {
                        self.consecutive_listen_errors = self.consecutive_listen_errors.saturating_add(1);
                        let fatal = err_txt.contains("unavailable")
                            || err_txt.contains("not installed")
                            || err_txt.contains("recorder found");
                        if fatal || self.consecutive_listen_errors >= 3 {
                            self.hands_free = false;
                            self.status_line = format!("I stopped listening: {err_txt}");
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
                    self.status_line = format!("I could not speak: {e}");
                }
                self.follow_up_until = Some(Instant::now() + FOLLOW_UP);
                if self.hands_free && !self.busy {
                    // The last sound is still in the room
                    return listen_again(150);
                }
            }
            Message::ToggleHandsFree => {
                self.hands_free = !self.hands_free;
                self.consecutive_listen_errors = 0;
                if self.hands_free && !self.busy {
                    return self.update(Message::AutoListen);
                } else if !self.hands_free {
                    self.discard_recording = self.orb_mode == OrbMode::Listening;
                    voice::stop_listening();
                    self.status_line = "Press Speak when you need me.".into();
                }
            }
            Message::ToggleSwarm => {
                self.swarm_mode = !self.swarm_mode;
                self.status_line = if self.swarm_mode {
                    "The team plans, builds and checks.".into()
                } else {
                    "One helper answers. That is quicker.".into()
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
                self.session = updated;
                self.last_reply = reply.clone();
                // After work by the big model the small one may have to be loaded again. Otherwise this does nothing
                let session = self.session.clone();
                thread::spawn(move || talk::warm_up(&session, talk::SELDOM));
                let speech = self.speech.lock().unwrap_or_else(|e| e.into_inner()).take();
                if self.turn.is_stopped() {
                    // Whoever presses Stop does not want to hear it either
                    return self.update(Message::SpeechDone(Ok(())));
                }
                // Most of it was already heard
                if let Some(speech) = speech.filter(Speech::has_words) {
                    self.orb_mode = OrbMode::Speaking;
                    self.status_line = String::new();
                    return spawn_bg(
                        move || Message::SpeechDone(speech.finish()),
                        Message::SpeechDone(Err("the voice stopped by itself".into())),
                    );
                }
                return self.speak(reply);
            }
            Message::Vitals(now) => {
                self.vitals = now;
                self.note_concerns();
                let next = self.look(2000);
                if !self.busy && !self.hands_free && self.orb_mode == OrbMode::Idle && self.power.is_none() {
                    if let Some(words) = self.to_mention.take() {
                        self.last_reply = words.clone();
                        return Task::batch([next, self.speak(words)]);
                    }
                }
                return next;
            }
            Message::AskPower(action, said) => {
                self.busy = false;
                self.answering = false;
                self.last_heard = said;
                self.power = Some((action, Instant::now()));
                let words = commands::addressed("Please confirm that on the screen.", load_jarvis_config().address());
                self.last_reply = words.clone();
                return self.speak(words);
            }
            Message::ConfirmPower => {
                if let Some((action, _)) = self.power.take() {
                    self.status_line = "One moment...".into();
                    return spawn_bg(
                        move || match commands::end_session(action) {
                            Ok(()) => Message::KeepOn,
                            Err(e) => Message::PowerFailed(e),
                        },
                        Message::PowerFailed("That did not work.".into()),
                    );
                }
            }
            Message::KeepOn => {
                self.power = None;
                self.status_line = String::new();
            }
            Message::PowerFailed(why) => self.status_line = why,
            Message::Quieted => {
                self.busy = false;
                self.answering = false;
                self.last_reply = "Of course.".into();
                self.status_line = String::new();
                return self.update(Message::SpeechDone(Ok(())));
            }
            Message::StopSpeech => {
                stop_speaking();
                voice::stop_listening();
                self.hands_free = false;
                self.discard_recording = self.orb_mode == OrbMode::Listening;
                if self.orb_mode == OrbMode::Speaking {
                    self.orb_mode = OrbMode::Idle;
                }
                self.status_line = if self.discard_recording {
                    "I am quiet. This recording is thrown away.".into()
                } else {
                    "I am quiet.".into()
                };
            }
            Message::FixMic => {
                if self.mic_fixing || self.orb_mode == OrbMode::Listening {
                    return Task::none();
                }
                self.mic_fixing = true;
                self.status_line = "Turning the microphone on...".into();
                return spawn_bg(
                    || Message::MicUpdated(fix_microphone()),
                    Message::MicUpdated(MicStatus::default()),
                );
            }
            Message::MicUpdated(mic) => {
                self.mic_fixing = false;
                self.status_line = if mic.ready { "The microphone works.".into() } else { "The microphone is still not ready.".into() };
                self.mic = mic;
            }
            Message::Remember => {
                let fact = self.input.trim().to_string();
                if !fact.is_empty() {
                    let title: String = fact.split_whitespace().take(4).collect::<Vec<_>>().join(" ");
                    match remember("Knowledge", &title, &fact, &["jarvis".into()]) {
                        Ok(note) => {
                            self.input.clear();
                            self.vault = vault_stats();
                            self.status_line = format!("I will remember: {}", note.title);
                        }
                        Err(e) => self.status_line = format!("Not remembered: {e}"),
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
}
