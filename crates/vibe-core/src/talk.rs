//! Conversation with Jarvis: a small, quick model answers, and hands over when there is work to do.
//!
//! Everything here serves the time to the first word. A model that is loaded and has read the start of a
//! conversation before answers in a third of the time, so the conversation is only ever added to: what
//! changes (the time, memories that fit the question) stands in the newest message, never at the start.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDateTime};
use serde_json::{json, Value};

use crate::agent::{ollama_get, ollama_post_chat, ensure_ollama_ready, ChatSession};
use crate::harness::{call_harness_text, load_harness_config, ProviderKind};
use crate::jarvis::JarvisConfig;
use crate::llm::Conversation as Request;
use crate::lookback;
use crate::turn;
use crate::voice::Sentences;

pub(crate) type Say = Box<dyn FnMut(&str)>;

/// The small model says one word when the big one has to take over. Tried with a model of 2 billion
/// parameters: with this text and the examples it hands over nearly always when it should, without them half
/// of the time, and then it invents what is in a folder.
const HANDOVER: &str = "You talk; an assistant with tools does the work. Answer only with the word WORK when the person wants something done \
     or looked up: anything with their files, folders, projects, code, programs, servers or this computer, and anything from the internet \
     such as news, prices, opening hours or versions. You cannot see any of these yourself, so never guess and never explain that you cannot. \
     Everything else you answer yourself: conversation, knowledge, advice, and what you remember. \
     The first lines of the conversation are only examples.";

/// How it goes, as if it had been said. `{}`: what the person is called.
const EXAMPLES: [(&str, &str); 8] = [
    ("Hello, Jarvis.", "At your service{}."),
    ("Which files are in my music folder?", "WORK"),
    ("How far away is the moon?", "About 384,000 kilometres{}."),
    ("What is the price of gold right now?", "WORK"),
    ("Do you like music?", "I am partial to Bach. The mathematics are soothing."),
    ("Why does my program crash?", "WORK"),
    // As `ask` writes it
    ("Notes from your memory:\nThe person told you:\n- the spare key is under the blue pot\nAnswer from these notes.\n\nWhere is the spare key?", "It is under the blue pot{}."),
    ("Thank you.", "My pleasure{}."),
];

/// Work that can be told by its words. It saves the time of asking the small model.
pub(crate) fn is_work(prompt: &str) -> bool {
    if lookback::is_about_the_past(prompt) {
        return false;
    }
    let text = prompt.to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !(c.is_alphanumeric() || c == '\'')).filter(|w| !w.is_empty()).collect();
    let polite = ["please", "jarvis", "hey", "can", "could", "would", "will", "you", "now", "and", "then", "ok", "okay", "just", "quickly"];
    let words = &words[words.iter().take_while(|w| polite.contains(w)).count()..];
    let Some(first) = words.first() else { return false };
    if ["install", "uninstall", "download", "rename", "unzip", "compile", "deploy", "commit", "refactor", "debug"].contains(first) && words.len() > 1 {
        return true;
    }
    let things = [
        "file", "files", "folder", "folders", "project", "projects", "script", "scripts", "repo", "repository", "code", "readme", "downloads",
        "documents", "backup", "backups", "database", "server", "servers", "port", "website", "disk", "tests", "test", "log", "logs", "changes", "build",
    ];
    // "What is a folder" is a question; "what is in my folder" needs a look
    let ours = ["my", "the", "this", "that", "these", "those", "all", "our", "old"];
    let points_at = words.iter().enumerate().any(|(i, w)| things.contains(w) && words[i.saturating_sub(3)..i].iter().any(|b| ours.contains(b)));
    let acts = [
        "delete", "remove", "move", "copy", "push", "run", "start", "stop", "fix", "check", "convert", "compress", "extract", "change", "edit",
        "update", "find", "list", "show", "read", "count", "sort", "clean", "open", "compare", "test", "restart", "save", "upload", "how", "which",
        "is", "are", "what", "what's", "why", "does", "summarize",
    ];
    if points_at && acts.contains(first) {
        return true;
    }
    if words.windows(2).any(|w| w[0] == "port" && w[1].parse::<u16>().is_ok()) && acts.contains(first) {
        return true;
    }
    let text = words.join(" ");
    ["look up", "search the web", "search online", "search the internet", "google ", "on the internet", "the news", "latest news", "opening hours", "github"]
        .iter()
        .any(|w| text.contains(w))
}

/// The same for every request to a local model: another size would load the model anew
pub(crate) const LOCAL_CONTEXT: u32 = 4096;
/// A model that has to be loaded first answers after 10 to 20 seconds, so it stays for a while
const STAY_LOADED: &str = "30m";

// ─── Which model ───

/// A model on this computer and its size in bytes
pub(crate) fn installed() -> Vec<(String, u64)> {
    let tags = ollama_get("/api/tags").unwrap_or_default();
    let models = tags["models"].as_array().cloned().unwrap_or_default();
    models.iter().filter_map(|m| Some((m["name"].as_str()?.to_string(), m["size"].as_u64().unwrap_or(0)))).collect()
}

fn is_same(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.strip_suffix(":latest").unwrap_or(s).to_string();
    plain(a) == plain(b)
}

const GB: u64 = 1 << 30;
/// A model up to this size answers quickly on nearly every computer
const SMALL: u64 = 3 * GB + GB / 2;

/// Embedding models cannot talk, and models for code talk badly
fn talks(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    !["embed", "bge-", "minilm", "rerank", "coder", "codellama", "starcoder", "ocr", "guard"].iter().any(|w| n.contains(w))
}

/// The model for conversation. "auto": a small one of the same provider, so that nothing goes to anybody
/// the person has not chosen. Command line tools need seconds to start: then a model on this computer
/// talks, if there is one.
fn model_for(provider: &ProviderKind, model: &str, choice: &str, installed: &[(String, u64)]) -> (ProviderKind, String) {
    let same = (provider.clone(), model.to_string());
    let local = |max: u64| {
        let mut fitting: Vec<_> = installed.iter().filter(|(n, size)| talks(n) && *size <= max).collect();
        fitting.sort_by_key(|(_, size)| *size);
        fitting.last().map(|(n, _)| (ProviderKind::Ollama, n.clone()))
    };
    match choice {
        "same" => return same,
        "auto" | "" => {}
        name => return installed.iter().find(|(n, _)| is_same(n, name)).map_or(same, |(n, _)| (ProviderKind::Ollama, n.clone())),
    }
    match provider {
        ProviderKind::Ollama => {
            let size = installed.iter().find(|(n, _)| is_same(n, model)).map(|(_, s)| *s);
            if size.is_some_and(|s| s <= SMALL) && talks(model) {
                return same;
            }
            local(SMALL).unwrap_or(same)
        }
        ProviderKind::Anthropic => (provider.clone(), "claude-haiku-5-5".into()),
        ProviderKind::OpenAi if !["mini", "nano"].iter().any(|w| model.contains(w)) => (provider.clone(), "gpt-4.1-mini".into()),
        ProviderKind::Gemini if !model.contains("flash") => (provider.clone(), "gemini-2.5-flash".into()),
        p if Request::supports(p) => same,
        _ => local(SMALL).unwrap_or(same),
    }
}

/// The local model of a chat may have been removed, or was never there: then the best one that is.
pub(crate) fn with_installed_model(mut session: ChatSession, installed: &[(String, u64)]) -> ChatSession {
    let local = matches!(crate::agent::parse_provider(&session.provider), ProviderKind::Ollama);
    if local && !installed.is_empty() && !installed.iter().any(|(n, _)| is_same(n, &session.model)) {
        let mut fitting: Vec<_> = installed.iter().filter(|(n, _)| talks(n) || n.contains("coder")).collect();
        fitting.sort_by_key(|(_, size)| if *size <= 6 * GB { (1, *size) } else { (0, u64::MAX - *size) });
        if let Some((name, _)) = fitting.last() {
            session.model = name.clone();
        }
    }
    session
}

// ─── What the model gets ───

/// The conversation as it was sent. The chat itself does not have the times and memories in it.
#[derive(Default)]
struct Conversation {
    session: String,
    manner: String,
    system: String,
    since: Option<NaiveDateTime>,
    /// So many messages of the chat are in here. Those from before this window are in the diary.
    seen: usize,
    messages: Vec<(bool, String)>,
    /// When something was said last
    last: Option<NaiveDateTime>,
    /// The question that the big model answers right now
    handed_over: Option<String>,
    /// What came of it, for the next message
    result: String,
}

/// Beyond this the oldest messages go, many at once: each time costs the head start.
/// With the start (about 5500 bytes), the notes for one question and the answer it has to fit into
/// `LOCAL_CONTEXT`, otherwise the local service cuts off the start by itself.
const MOST_MESSAGES: usize = 24;
const MOST_CHARS: usize = 4000;
const KEPT_MESSAGES: usize = 8;
const KEPT_CHARS: usize = 2000;
const MOST_NOTES: usize = 2200;

impl Conversation {
    fn begin(&mut self, now: NaiveDateTime) {
        self.since = Some(now);
        self.last = Some(now);
        self.system = format!(
            "{}\n{HANDOVER}\nThis part of the conversation began on {}.\n\n{}",
            self.manner,
            now.format("%A %-d %B %Y at %H:%M"),
            lookback::summary(now)
        )
        .trim_end()
        .to_string();
    }

    /// `earlier`: the chat up to now, without the new question
    fn catch_up(&mut self, session: &ChatSession, earlier: usize, manner: &str, address: &str, now: NaiveDateTime) {
        let another = self.session != session.id || self.manner != manner || self.seen > earlier;
        // "Yesterday" in the diary would be wrong the next day
        if another || self.since.is_none_or(|s| s.date() != now.date()) {
            *self = Self { session: session.id.clone(), manner: manner.into(), seen: earlier, ..Self::default() };
            let address = if address.is_empty() { String::new() } else { format!(", {address}") };
            self.messages = EXAMPLES.iter().flat_map(|(q, a)| [(true, q.to_string()), (false, a.replace("{}", &address))]).collect();
            self.begin(now);
        }
        for m in session.messages[self.seen..earlier].iter().filter(|m| m.role == "user" || m.role == "assistant") {
            let text: String = m.content.chars().take(700).collect();
            let person = m.role == "user";
            match &self.handed_over {
                // Both sides of it are here already, only the result is new
                Some(question) if person && *question == m.content => {}
                Some(_) if !person => self.result = text,
                _ => {
                    self.handed_over = None;
                    self.messages.push((person, text));
                }
            }
        }
        self.handed_over = None;
        self.seen = earlier;
        let own = 2 * EXAMPLES.len();
        if self.is_long() {
            let mut from = (self.messages.len() - KEPT_MESSAGES).max(own);
            let size = |m: &[(bool, String)]| m.iter().map(|(_, t)| t.len()).sum::<usize>();
            while self.messages.get(from).is_some_and(|(person, _)| !person) || size(&self.messages[from..]) > KEPT_CHARS {
                from += 1;
            }
            self.messages.drain(own..from);
            self.begin(now);
        }
    }

    fn ask(&mut self, prompt: &str, now: NaiveDateTime) {
        let mut text = String::new();
        if self.last.is_some_and(|l| now - l > chrono::Duration::minutes(30)) {
            text.push_str(&format!("Some time has passed, it is {} now.\n", now.format("%H:%M")));
        }
        if !self.result.is_empty() {
            text.push_str(&format!("The assistant did the work and reported: {}\n", std::mem::take(&mut self.result)));
        }
        // Whole lines, the newest ones when there are too many
        let mut notes = lookback::about(prompt, now);
        while notes.len() > MOST_NOTES {
            let first = notes.find("\n- ").map_or(notes.len(), |i| i + 1);
            let end = notes[first..].find('\n').map_or(notes.len(), |i| first + i + 1);
            notes.replace_range(first..end, "");
        }
        if !notes.is_empty() {
            text.push_str(&format!("Notes from your memory:\n{notes}Answer from these notes.\n"));
        }
        if !text.is_empty() {
            text.push('\n');
        }
        self.last = Some(now);
        self.messages.push((true, text + prompt));
    }

    fn answered(&mut self, reply: &str) {
        self.messages.push((false, reply.into()));
        self.seen += 2;
        if self.is_long() {
            // Shortened by the next `warm_up`, while this answer is still being spoken
            other_work();
        }
    }

    fn is_long(&self) -> bool {
        let own = &self.messages[2 * EXAMPLES.len()..];
        own.len() > MOST_MESSAGES || own.iter().map(|(_, t)| t.len()).sum::<usize>() > MOST_CHARS
    }

    /// The question and the word stay in the conversation: a model has to read everything again when
    /// something is taken away from it.
    fn hand_over(&mut self, question: &str) {
        self.messages.push((false, "WORK".into()));
        self.handed_over = Some(question.into());
    }

    fn for_ollama(&self, model: &str, most_words: u32) -> Value {
        let mut messages = vec![json!({ "role": "system", "content": self.system })];
        messages.extend(self.messages.iter().map(|(person, text)| json!({ "role": if *person { "user" } else { "assistant" }, "content": text })));
        json!({
            "model": model, "messages": messages, "think": false, "keep_alive": STAY_LOADED,
            "options": { "num_ctx": LOCAL_CONTEXT, "num_predict": most_words, "temperature": 0.3 },
        })
    }
}

static NOW: Mutex<Option<Conversation>> = Mutex::new(None);

fn conversation() -> MutexGuard<'static, Option<Conversation>> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// Something was removed from memory: the running conversation must not contain it either.
pub fn start_over() {
    *conversation() = None;
    other_work();
}

/// The model for conversation may have had to make room, or has to read a new start.
pub(crate) fn other_work() {
    *LAST_USE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// ─── Listening to the model ───

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    Open,
    Talk,
    Work,
}

/// Whether the model answers itself. Decided by its very first letters, before anything is shown or said.
fn decide(text: &str) -> Turn {
    let t = text.trim_start_matches(|c: char| !c.is_alphanumeric());
    if t.starts_with("WORK") {
        Turn::Work
    } else if "WORK".starts_with(t) && text.len() < 24 {
        Turn::Open
    } else {
        Turn::Talk
    }
}

/// "I cannot access your files": it forgot the word, but means the same
fn is_excuse(sentence: &str) -> bool {
    let s = sentence.to_lowercase().replace('\u{2019}', "'");
    let s = s.trim_start_matches("i am sorry").trim_start_matches("i'm sorry").trim_start_matches("sorry").trim_start_matches(|c: char| !c.is_alphanumeric());
    let s = s.strip_prefix("but ").unwrap_or(s);
    ["i cannot", "i can't", "i can not", "i am unable", "i'm unable", "i do not have", "i don't have", "i am not able", "i am not connected", "i'm not connected", "i do not know the", "i don't know the"].iter().any(|b| s.starts_with(b))
        && ["access", "file", "document", "folder", "code", "internet", "computer", "print", "browse", "locate", "real-time", "live", "search", "install", "forecast", "current", "score", "latest"]
            .iter()
            .any(|w| s.contains(w))
}

struct Listener {
    turn: Turn,
    said: bool,
    text: String,
    sentences: Sentences,
    say: Say,
}

impl Listener {
    fn hear(&mut self, more: &str) {
        self.text.push_str(more);
        match self.turn {
            Turn::Work => return,
            Turn::Talk => turn::show(more),
            Turn::Open => {
                self.turn = decide(&self.text);
                match self.turn {
                    Turn::Open => return,
                    // Small models like to explain why. Nobody waits for that
                    Turn::Work => return turn::enough(true),
                    Turn::Talk => turn::show(self.text.trim_start()),
                }
            }
        }
        self.say_new(false);
    }

    fn say_new(&mut self, finished: bool) {
        for sentence in self.sentences.next(&self.text, finished) {
            if !self.said && is_excuse(&sentence) {
                self.turn = Turn::Work;
                return turn::enough(true);
            }
            self.said = true;
            (self.say)(&sentence);
        }
    }

    fn end(&mut self) {
        let bare: String = self.text.chars().filter(|c| c.is_alphanumeric()).collect();
        if bare.eq_ignore_ascii_case("work") {
            self.turn = Turn::Work;
        } else if self.turn != Turn::Work {
            if self.turn == Turn::Open {
                turn::show(self.text.trim_start());
            }
            self.turn = Turn::Talk;
            self.say_new(true);
        }
    }
}

pub(crate) enum Outcome {
    Said { reply: String, by: String },
    Work,
    Failed(String),
}

/// Answers in conversation. Every sentence goes to `say` as soon as it is written.
/// `session` ends with the question.
pub(crate) fn answer(session: &ChatSession, manner: &str, cfg: &JarvisConfig, installed: &[(String, u64)], say: Say) -> (Outcome, Say) {
    let provider = crate::agent::parse_provider(&session.provider);
    let (provider, model) = model_for(&provider, &session.model, cfg.talk_model(), installed);
    let question = session.messages.last().map(|m| m.content.clone()).unwrap_or_default();
    let now = Local::now().naive_local();

    let mut kept = conversation();
    let talk = kept.get_or_insert_with(Conversation::default);
    talk.catch_up(session, session.messages.len() - 1, manner, cfg.address(), now);
    talk.ask(&question, now);

    let ear = Rc::new(RefCell::new(Listener { turn: Turn::Open, said: false, text: String::new(), sentences: Sentences::default(), say }));
    let sink = Rc::clone(&ear);
    turn::step("One moment");
    let sent = turn::with_sink(Box::new(move |more| sink.borrow_mut().hear(more)), || match &provider {
        ProviderKind::Ollama => {
            if !ensure_ollama_ready() {
                return Err("the local AI service is not running".into());
            }
            used_now();
            let got = ollama_post_chat(&talk.for_ollama(&model, 700))?;
            got["error"].as_str().map_or(Ok(()), |e| Err(e.to_string()))
        }
        p if Request::supports(p) => {
            let harness = load_harness_config();
            let mut request = Request::new(&harness, p, &model, &talk.system, Vec::new()).quick();
            for (person, text) in &talk.messages {
                request.push_text(*person, text);
            }
            request.send().map(|_| ())
        }
        p => {
            let said: String = talk.messages.iter().map(|(person, t)| format!("{}: {t}\n\n", if *person { "USER" } else { "ASSISTANT" })).collect();
            call_harness_text(&load_harness_config(), p, &model, &talk.system, &said).map(|text| turn::publish(&text))
        }
    });
    turn::enough(false);
    let mut ear = Rc::try_unwrap(ear).ok().expect("the sink is gone").into_inner();
    let stopped = turn::cancelled();
    if sent.is_ok() && !stopped {
        ear.end();
    }
    let reply = ear.text.trim().to_string();
    let outcome = match (ear.turn, sent) {
        (Turn::Work, _) => Outcome::Work,
        // What was already heard stays, even when the connection broke or somebody pressed Stop
        (Turn::Talk, _) if !reply.is_empty() => Outcome::Said { reply, by: if provider == ProviderKind::Ollama { model } else { format!("{} · {model}", provider.short()) } },
        (_, Err(e)) => Outcome::Failed(e),
        _ => Outcome::Failed("the model gave no answer".into()),
    };
    match &outcome {
        Outcome::Said { reply, .. } => talk.answered(reply),
        Outcome::Work => talk.hand_over(&question),
        // The question comes back from the chat, together with what was done about it
        Outcome::Failed(_) => _ = talk.messages.pop(),
    }
    (outcome, ear.say)
}

// ─── A head start ───

/// For moments in which nobody is known to speak soon. The model stays loaded a little longer than this
pub const SELDOM: Duration = Duration::from_secs(20 * 60);
/// For the moment in which somebody starts to speak
pub const OFTEN: Duration = Duration::from_secs(30);

static LAST_USE: Mutex<Option<Instant>> = Mutex::new(None);

fn used_now() {
    *LAST_USE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// Loads the model for conversation and lets it read the start of the conversation, so that the next answer
/// comes at once. Call it from a thread, when somebody is about to speak: it takes 0.3 s when all is well.
/// Does nothing within `every`. Another program may use the same service and push the model out.
pub fn warm_up(session: &ChatSession, every: Duration) {
    let recent = LAST_USE.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < every);
    if recent || !ensure_ollama_ready() {
        return;
    }
    let installed = installed();
    let session = with_installed_model(session.clone(), &installed);
    let cfg = crate::jarvis::load_jarvis_config();
    let provider = crate::agent::parse_provider(&session.provider);
    let (ProviderKind::Ollama, model) = model_for(&provider, &session.model, cfg.talk_model(), &installed) else { return };
    used_now();
    let payload = {
        // An answer that is being written needs no head start any more
        let Ok(mut kept) = NOW.try_lock() else { return };
        let talk = kept.get_or_insert_with(Conversation::default);
        talk.catch_up(&session, session.messages.len(), &crate::agent::jarvis_manner(&cfg), cfg.address(), Local::now().naive_local());
        talk.for_ollama(&model, 1)
    };
    let _ = ollama_post_chat(&payload);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{AgentMode, ChatMessage};

    fn session(texts: &[&str]) -> ChatSession {
        let mut s = crate::agent::new_session("m".into(), AgentMode::Agentic, Some(".".into()));
        for (i, t) in texts.iter().enumerate() {
            s.messages.push(message(i % 2 == 0, t));
        }
        s
    }

    fn message(person: bool, text: &str) -> ChatMessage {
        ChatMessage { role: if person { "user" } else { "assistant" }.into(), content: text.into(), timestamp: "10:00".into(), model: None, tools_used: Vec::new() }
    }

    #[test]
    fn a_conversation_is_only_added_to() {
        let now = Local::now().naive_local().date().and_hms_opt(12, 0, 0).unwrap();
        let mut s = session(&["old question", "old answer"]);
        let mut talk = Conversation::default();
        let mut before: Vec<Value> = Vec::new();
        for i in 0..8 {
            talk.catch_up(&s, s.messages.len(), "manner", "sir", now + chrono::Duration::minutes(i));
            talk.ask("What was the question about the invoice?", now + chrono::Duration::minutes(i));
            let sent = talk.for_ollama("m", 700)["messages"].as_array().unwrap().clone();
            assert!(sent.starts_with(&before), "{sent:?}\n{before:?}");
            assert_eq!(sent.len(), 2 + 2 * EXAMPLES.len() + 2 * i as usize + if i > 4 { 2 } else { 0 });
            assert!(!sent.iter().any(|m| m["content"].as_str().unwrap().contains("old question")), "that is in the diary");
            s.messages.push(message(true, "What was the question about the invoice?"));
            s.messages.push(message(false, "A good one."));
            talk.answered("A good one.");
            before = talk.for_ollama("m", 700)["messages"].as_array().unwrap().clone();
            if i == 4 {
                // Something Jarvis did without a model, or work by the big one
                s.messages.push(message(true, "volume to 40"));
                s.messages.push(message(false, "Volume at 40 percent."));
            }
        }
        // Work stays in it as it was asked, and its result comes with the next question
        talk.catch_up(&s, s.messages.len(), "manner", "sir", now);
        talk.ask("Which files are new?", now);
        talk.hand_over("Which files are new?");
        before = talk.for_ollama("m", 700)["messages"].as_array().unwrap().clone();
        s.messages.push(message(true, "Which files are new?"));
        s.messages.push(message(false, "Only notes.txt."));
        talk.catch_up(&s, s.messages.len(), "manner", "sir", now);
        talk.ask("Thanks.", now);
        let sent = talk.for_ollama("m", 700)["messages"].as_array().unwrap().clone();
        assert!(sent.starts_with(&before) && sent.len() == before.len() + 1);
        assert!(sent.last().unwrap()["content"].as_str().unwrap().contains("reported: Only notes.txt."));
        // A new day: the diary says "yesterday" now
        talk.catch_up(&s, s.messages.len(), "manner", "sir", now + chrono::Duration::days(1));
        assert_eq!(talk.messages.len(), 2 * EXAMPLES.len());
    }

    #[test]
    fn a_long_conversation_loses_its_start_rarely() {
        let now = Local::now().naive_local().date().and_hms_opt(12, 0, 0).unwrap();
        let mut s = session(&[]);
        let mut talk = Conversation::default();
        let (mut cuts, mut last) = (0, 0);
        for _ in 0..60 {
            talk.catch_up(&s, s.messages.len(), "manner", "sir", now);
            cuts += usize::from(talk.messages.len() < last);
            assert!(talk.messages.len() <= MOST_MESSAGES + 2 * EXAMPLES.len() && talk.messages.first().is_none_or(|(person, _)| *person));
            talk.ask("Tell me more.", now);
            s.messages.push(message(true, "Tell me more."));
            s.messages.push(message(false, "There is nothing more to tell."));
            talk.answered("There is nothing more to tell.");
            last = talk.messages.len();
        }
        assert!((4..=8).contains(&cuts), "{cuts}");
    }

    #[test]
    fn the_first_letters_decide_who_answers() {
        for (text, want) in [
            ("", Turn::Open), ("W", Turn::Open), ("WOR", Turn::Open), ("**WORK", Turn::Work), ("WORK. The", Turn::Work), ("\n", Turn::Open),
            ("Wo", Turn::Talk), ("Work", Turn::Talk), ("Would you", Turn::Talk), ("It", Turn::Talk), ("القاهرة", Turn::Talk),
        ] {
            assert_eq!(decide(text), want, "{text:?}");
        }
        let hear = |parts: &[&str]| {
            let said = Rc::new(RefCell::new(Vec::new()));
            let to = Rc::clone(&said);
            let mut l = Listener { turn: Turn::Open, said: false, text: String::new(), sentences: Sentences::default(), say: Box::new(move |s| to.borrow_mut().push(s.to_string())) };
            parts.iter().for_each(|p| l.hear(p));
            l.end();
            let all = said.borrow().clone();
            (l.turn, all)
        };
        assert_eq!(hear(&["WO", "RK", " is needed. I will look."]), (Turn::Work, vec![]));
        assert_eq!(hear(&["Work", "."]), (Turn::Work, vec![]));
        assert_eq!(hear(&["To", "kyo. It", " is big."]), (Turn::Talk, vec!["Tokyo.".into(), "It is big.".into()]));
        assert_eq!(hear(&["I cannot access", " your files directly. Please", " open them."]), (Turn::Work, vec![]));
        assert_eq!(hear(&["I do not know the weather forecast for tomorrow. Please"]).0, Turn::Work);
        assert_eq!(hear(&["I cannot agree. It is art."]).0, Turn::Talk);
        assert_eq!(hear(&["I do not remember any talk about files. Do you?"]).0, Turn::Talk);
        assert_eq!(hear(&["W"]), (Turn::Talk, vec!["W".into()]));
    }

    #[test]
    fn work_is_told_by_its_words() {
        for work in [
            "Install Blender", "How big is my Downloads folder?", "What does the readme in my project say?", "Can you delete the old backups please", "Run the tests",
            "What is in this folder", "Look up the opening hours of the museum", "What is the news today?", "Push my changes to GitHub", "Is the server still running?", "Check whether port 5432 is free", "Why is the build failing?",
        ] {
            assert!(is_work(work), "{work}");
        }
        for talk in [
            "What is a folder?", "How do I install a shelf?", "What did we do in my project yesterday?", "Tell me a story about the old server", "Should I learn Rust?",
            "Install", "I like this project", "Do you remember the website we built?", "Thank you", "How are you?", "",
        ] {
            assert!(!is_work(talk), "{talk}");
        }
    }

    /// With the real model on this computer: `cargo test -p vibe-core --lib live_conversation -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_conversation() {
        // As after a day of use: every answer is in the diary, so nearly every word was said before
        let vault = crate::memory::ensure_vault();
        let said = [
            ("Good evening.", "Good evening. How can I help?"), ("Thank you.", "You are welcome."), ("Tell me a joke", "A man walks into a library and asks for a sandwich."),
            ("How are you today?", "All systems are running well."), ("Good morning Jarvis", "Good morning. It is a fine day."), ("I am tired", "Then rest a little."),
            ("Which planet is the smallest?", "Mercury is the smallest planet."), ("Why do dogs bark?", "They bark to warn and to greet."), ("How was your day?", "Quiet, thank you."),
            ("What is coffee made of?", "Of roasted beans."), ("Recommend a film", "Try a good old western."), ("How do I tie my shoes?", "Make two loops and cross them."),
            ("open firefox", "Firefox is open."), ("build me a website for my bakery", "The website is ready and runs on port 8080."), ("Explain black holes", "They are very heavy dead stars."),
            ("Is a banana a berry?", "Yes, to a botanist it is."), ("Say something funny", "I would, but my timing is measured in milliseconds."), ("What does ephemeral mean?", "It means short lived."),
            ("Can you help me choose a shirt?", "The blue one goes with everything."), ("Who painted the Scream?", "Edvard Munch painted it."), ("Good night", "Sleep well."),
        ];
        for back in 1..3 {
            let lines: String = said.iter().enumerate().map(|(i, (q, a))| format!("- **{:02}:{:02}** `[Jarvis · m]` **Q:** {q} → {a}\n", 9 + i / 4, i % 4 * 13)).collect();
            std::fs::write(vault.join("Daily").join(format!("{}.md", Local::now().date_naive() - chrono::Duration::days(back))), lines).unwrap();
        }
        crate::memory::remember("Knowledge", lookback::THINGS, "I drink my tea without sugar", &[]).unwrap();
        crate::memory::remember("Knowledge", lookback::THINGS, "my cat is called Luna", &[]).unwrap();
        let mut s = session(&[]);
        let installed = installed();
        s = with_installed_model(s, &installed);
        let cfg = JarvisConfig::default();
        let manner = crate::agent::jarvis_manner(&cfg);
        let began = Instant::now();
        warm_up(&s, SELDOM);
        println!("head start {:.2?}", began.elapsed());
        let mut right = 0;
        let mut firsts = Vec::new();
        let (mut noted, mut trims, mut length) = (0, 0, 0);
        // None of these was used to find the wording
        let all: [(bool, &str); 30] = [
            (false, "Good evening."), (false, "Which planet is the largest?"), (true, "Make a list of all songs on this computer"), (false, "Why do cats purr?"),
            (true, "Who won the football match last night?"), (false, "I had a long day at work"), (true, "Check whether port 5432 is free"), (false, "What is the difference between tea and coffee?"),
            (true, "Which processes use the most memory?"), (false, "Recommend a good book"), (true, "Add a contact form to my site"), (false, "How do I tie a tie?"),
            (true, "How much does a flight to Rome cost?"), (false, "What would you do with a million dollars?"), (true, "Update all my packages"), (false, "Explain gravity to a child"),
            (true, "Why is the build failing?"), (false, "Is a tomato a fruit?"), (true, "Is it going to rain tomorrow?"), (false, "Say something nice"),
            (true, "Resize the pictures from the holiday"), (false, "What does the word serendipity mean?"), (true, "What is the euro worth in pounds today?"), (false, "Can you help me decide what to cook?"),
            (true, "Merge the two PDF files"), (false, "Who painted the Mona Lisa?"), (true, "Print the invoice"), (false, "Are you listening?"), (true, "Find the bug in line 40"), (false, "Good night, Jarvis."),
        ];
        for (work, q) in all {
            s.messages.push(message(true, q));
            let first = Rc::new(RefCell::new(None));
            let to = Rc::clone(&first);
            let began = Instant::now();
            let outcome = if is_work(q) {
                Outcome::Work
            } else {
                let say: Say = Box::new(move |_| _ = to.borrow_mut().get_or_insert_with(|| began.elapsed()));
                turn::run_in_turn(&turn::TurnHandle::new(""), || answer(&s, &manner, &cfg, &installed, say)).0
            };
            let took = first.borrow().unwrap_or_else(|| began.elapsed());
            let text = match &outcome {
                Outcome::Said { reply, .. } => reply.clone(),
                Outcome::Work => "WORK".into(),
                Outcome::Failed(e) => panic!("{e}"),
            };
            let good = work == matches!(outcome, Outcome::Work);
            right += usize::from(good);
            firsts.push(took);
            let (now, notes) = conversation().as_ref().map_or((0, false), |t| (t.messages.len(), t.messages.iter().rev().find(|m| m.0).is_some_and(|m| m.1.contains("Notes from"))));
            trims += usize::from(now < length);
            length = now;
            noted += usize::from(notes);
            println!("{} {took:.2?} {}{q} | {text}", if good { "ok " } else { "BAD" }, if notes { "(notes) " } else { "" });
            s.messages.push(message(false, if work { "It is done." } else { &text }));
            // The window does this while the answer is spoken
            warm_up(&s, SELDOM);
        }
        firsts.sort();
        println!("{noted} with notes, {trims} times shortened");
        println!("{right} of {} right, first sentence or decision: middle {:.2?}, worst {:.2?}", firsts.len(), firsts[firsts.len() / 2], firsts[firsts.len() - 1]);
    }

    /// As after a restart: all that is left is the memory folder. With the real model, see `live_conversation`
    #[test]
    #[ignore]
    fn live_memory() {
        let yesterday = Local::now().date_naive() - chrono::Duration::days(1);
        let vault = crate::memory::ensure_vault();
        std::fs::write(
            vault.join("Daily").join(format!("{yesterday}.md")),
            "- **10:05** `[Jarvis · qwen]` **Q:** build a website for my bakery → The bakery website is ready. It runs on port 8080 and has a menu and a contact form.\n- **16:40** `[Jarvis · itself]` **Q:** remind me at six to call the dentist → Very well. I will tell you at 6:00 PM.\n",
        )
        .unwrap();
        crate::memory::remember("Profile", "User Profile", "my name is Omar", &[]).unwrap();
        crate::memory::remember("Knowledge", lookback::THINGS, "my car is parked on level 3", &[]).unwrap();
        let mut s = with_installed_model(session(&[]), &installed());
        let cfg = JarvisConfig::default();
        let mut right = 0;
        for (q, want) in [
            ("What did we do yesterday?", "bakery"), ("Which port does the bakery website use?", "8080"), ("What is my name?", "Omar"), ("Where is my car?", "3"),
            ("Who was I supposed to call?", "dentist"), ("What did we do last time we talked?", "dent"), ("Did we ever talk about elephants?", ""),
        ] {
            s.messages.push(message(true, q));
            let began = Instant::now();
            let outcome = turn::run_in_turn(&turn::TurnHandle::new(""), || answer(&s, &crate::agent::jarvis_manner(&cfg), &cfg, &installed(), Box::new(|_| {}))).0;
            let text = match outcome {
                Outcome::Said { reply, .. } => reply,
                Outcome::Work => "WORK".into(),
                Outcome::Failed(e) => panic!("{e}"),
            };
            let good = text.to_lowercase().contains(&want.to_lowercase()) && text != "WORK";
            right += usize::from(good);
            println!("{} {:.1?} {q} | {text}", if good { "ok " } else { "BAD" }, began.elapsed());
            s.messages.push(message(false, &text));
        }
        println!("{right} of 7");
    }

    #[test]
    fn the_small_model_never_leaves_the_chosen_provider() {
        let installed: Vec<(String, u64)> =
            [("qwen2.5-coder:7b", 5), ("qwen3.5:2b", 2), ("gemma3:1b", 1), ("nomic-embed-text", 1), ("qwen3:14b", 9)].map(|(n, gb)| (n.to_string(), gb * GB)).into();
        let pick = |p: ProviderKind, m: &str, choice: &str| {
            let (p, m) = model_for(&p, m, choice, &installed);
            format!("{} {m}", p.short())
        };
        let local = ProviderKind::Ollama.short();
        for (p, m, choice, want) in [
            (ProviderKind::Ollama, "qwen2.5-coder:7b", "auto", format!("{local} qwen3.5:2b")),
            (ProviderKind::Ollama, "gemma3:1b", "auto", format!("{local} gemma3:1b")),
            (ProviderKind::Ollama, "qwen3:14b", "same", format!("{local} qwen3:14b")),
            (ProviderKind::Ollama, "qwen3:14b", "gemma3:1b", format!("{local} gemma3:1b")),
            (ProviderKind::Ollama, "qwen3:14b", "removed:1b", format!("{local} qwen3:14b")),
            (ProviderKind::Anthropic, "claude-opus-5-6", "auto", format!("{} claude-haiku-5-5", ProviderKind::Anthropic.short())),
            (ProviderKind::Gemini, "gemini-2.5-flash", "auto", format!("{} gemini-2.5-flash", ProviderKind::Gemini.short())),
            (ProviderKind::OpenRouter, "some/model", "auto", format!("{} some/model", ProviderKind::OpenRouter.short())),
            (ProviderKind::GeminiCli, "gemini-cli", "auto", format!("{local} qwen3.5:2b")),
        ] {
            assert_eq!(pick(p, m, choice), want);
        }
        assert_eq!(model_for(&ProviderKind::Ollama, "big", "auto", &[("big".into(), 9 * GB)]).1, "big");

        let mut s = session(&[]);
        s.model = "qwen2.5-coder:3b".into();
        assert_eq!(with_installed_model(s.clone(), &installed).model, "qwen2.5-coder:7b");
        assert_eq!(with_installed_model(s.clone(), &[]).model, "qwen2.5-coder:3b");
        s.model = "qwen3:14b".into();
        assert_eq!(with_installed_model(s, &installed).model, "qwen3:14b");
    }
}
