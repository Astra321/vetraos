//! The voice engine that stays: one program for hearing and speaking as long as the Jarvis window is open.
//!
//! Starting it takes seconds, because it loads the speech model. So the window starts it once and talks to it
//! in lines of JSON. When it cannot run, everything falls back to one program per sentence, as before.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::diagnostics::log_warn;
use crate::jarvis::{jarvis_bin, speak_once, stop_speaking_once, ListenResult};

/// The person has to be answered within this time, even when the engine hangs
const LONGEST_LISTEN: Duration = Duration::from_secs(95);
const LONGEST_SENTENCE: Duration = Duration::from_secs(60);
/// An engine that keeps breaking is not started again
const MOST_STARTS: u8 = 5;

#[derive(Debug, Deserialize)]
#[serde(tag = "on", rename_all = "lowercase")]
enum Event {
    Ready,
    Heard {
        id: u64,
        #[serde(flatten)]
        result: ListenResult,
    },
    Speaking {
        id: u64,
    },
    Said {
        id: u64,
        ok: bool,
        stopped: bool,
        #[serde(default)]
        error: String,
    },
}

struct Engine {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    waiting: Mutex<HashMap<u64, Sender<Event>>>,
    gone: AtomicBool,
    speaking: AtomicBool,
}

#[derive(Default)]
struct Kept {
    engine: Option<Arc<Engine>>,
    starts: u8,
}

static WANTED: AtomicBool = AtomicBool::new(false);
static KEPT: Mutex<Kept> = Mutex::new(Kept { engine: None, starts: 0 });
static NEXT: AtomicU64 = AtomicU64::new(1);
/// Speeches up to this number were stopped, also those that are still being written
static STOPPED: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Engine {
    fn start(mut cmd: Command) -> Result<Arc<Self>, String> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err("no connection".into());
        };
        let engine = Arc::new(Self {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            waiting: Mutex::default(),
            gone: AtomicBool::new(false),
            speaking: AtomicBool::new(false),
        });
        let (tx, ready) = channel();
        let reader = Arc::clone(&engine);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                match serde_json::from_str(&line) {
                    Ok(Event::Ready) => _ = tx.send(()),
                    Ok(event) => reader.pass_on(event),
                    Err(_) => {}
                }
            }
            reader.gone.store(true, Relaxed);
            reader.speaking.store(false, Relaxed);
            // Whoever waits for an answer learns that none will come
            lock(&reader.waiting).clear();
            let _ = lock(&reader.child).wait();
        });
        if ready.recv_timeout(Duration::from_secs(12)).is_err() {
            let _ = lock(&engine.child).kill();
            return Err("it did not answer".into());
        }
        Ok(engine)
    }

    fn pass_on(&self, event: Event) {
        let id = match &event {
            Event::Heard { id, .. } => *id,
            Event::Speaking { id } => {
                self.speaking.store(*id > STOPPED.load(Relaxed), Relaxed);
                *id
            }
            Event::Said { id, .. } => {
                self.speaking.store(false, Relaxed);
                *id
            }
            Event::Ready => return,
        };
        if let Some(to) = lock(&self.waiting).get(&id) {
            let _ = to.send(event);
        }
    }

    fn send(&self, what: Value) {
        let mut stdin = lock(&self.stdin);
        if writeln!(stdin, "{what}").and_then(|_| stdin.flush()).is_err() {
            self.gone.store(true, Relaxed);
        }
    }

    fn wait_for(&self, id: u64) -> Receiver<Event> {
        let (tx, rx) = channel();
        // After the end of the engine nobody would remove the sender again
        if !self.gone.load(Relaxed) {
            lock(&self.waiting).insert(id, tx);
            if self.gone.load(Relaxed) {
                lock(&self.waiting).clear();
            }
        }
        rx
    }
}

/// From now on this program keeps an engine. Only the Jarvis window does.
pub fn keep() {
    WANTED.store(true, Relaxed);
    std::thread::spawn(engine);
}

fn engine() -> Option<Arc<Engine>> {
    if !WANTED.load(Relaxed) {
        return None;
    }
    let mut kept = lock(&KEPT);
    if let Some(e) = kept.engine.as_ref().filter(|e| !e.gone.load(Relaxed)) {
        return Some(Arc::clone(e));
    }
    kept.engine = None;
    if kept.starts >= MOST_STARTS {
        return None;
    }
    kept.starts += 1;
    let mut cmd = Command::new(jarvis_bin());
    cmd.arg("--serve");
    match Engine::start(cmd) {
        Ok(e) => kept.engine = Some(e),
        Err(why) => log_warn("jarvis-voice", "ENGINE_START", &format!("The voice engine did not start: {why}"), ""),
    }
    kept.engine.clone()
}

/// The running engine, without waiting for one that is being started
fn running() -> Option<Arc<Engine>> {
    let kept = KEPT.try_lock().ok()?;
    kept.engine.as_ref().filter(|e| !e.gone.load(Relaxed)).cloned()
}

/// `None`: there is no engine, use the slow way.
pub(crate) fn listen(quiet: bool) -> Option<ListenResult> {
    let engine = engine()?;
    let id = NEXT.fetch_add(1, Relaxed);
    let rx = engine.wait_for(id);
    engine.send(json!({ "do": "listen", "id": id, "quiet": quiet }));
    let got = rx.recv_timeout(LONGEST_LISTEN);
    lock(&engine.waiting).remove(&id);
    match got {
        Ok(Event::Heard { result, .. }) => Some(result),
        _ => None,
    }
}

/// Throws the running recording away. The one who waits for it gets the answer at once.
pub fn stop_listening() {
    if let Some(e) = running() {
        e.send(json!({ "do": "deaf" }));
    }
}

/// Ends what is being said, and what was still going to be said. False: there is no engine.
pub fn stop() -> bool {
    STOPPED.store(NEXT.load(Relaxed).saturating_sub(1), Relaxed);
    let Some(e) = running() else { return false };
    e.speaking.store(false, Relaxed);
    e.send(json!({ "do": "stop" }));
    true
}

/// Fetches the sound of short sentences that are needed again and again.
pub fn prepare(texts: &[&str]) {
    if let Some(e) = engine() {
        e.send(json!({ "do": "prepare", "texts": texts }));
    }
}

/// The microphone was changed: look for it again.
pub(crate) fn microphone_changed() {
    if let Some(e) = running() {
        e.send(json!({ "do": "look" }));
    }
}

/// Whether a voice can be heard right now
pub fn is_speaking() -> bool {
    running().is_some_and(|e| e.speaking.load(Relaxed))
}

/// Something that is said sentence by sentence, while the rest is still being written.
pub struct Speech {
    engine: Option<Arc<Engine>>,
    id: u64,
    events: Receiver<Event>,
    voice: String,
    rate: String,
    text: String,
}

impl Speech {
    pub fn new(voice: &str, rate: &str) -> Self {
        let id = NEXT.fetch_add(1, Relaxed);
        let engine = engine();
        let events = engine.as_ref().map_or_else(|| channel().1, |e| e.wait_for(id));
        Self { engine, id, events, voice: voice.into(), rate: rate.into(), text: String::new() }
    }

    fn is_stopped(&self) -> bool {
        self.id <= STOPPED.load(Relaxed)
    }

    pub fn say(&mut self, sentence: &str) {
        if self.is_stopped() {
            return;
        }
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        self.text.push_str(sentence);
        if let Some(e) = &self.engine {
            e.send(json!({ "do": "say", "id": self.id, "text": sentence, "voice": self.voice, "rate": self.rate }));
        }
    }

    /// Whether anything was said
    pub fn has_words(&self) -> bool {
        !self.text.is_empty()
    }

    /// Nothing more comes. Waits until everything was heard.
    pub fn finish(self) -> Result<(), String> {
        if self.text.trim().is_empty() || self.is_stopped() {
            return Ok(());
        }
        let mut heard = false;
        if let Some(e) = &self.engine {
            e.send(json!({ "do": "end", "id": self.id }));
            loop {
                match self.events.recv_timeout(LONGEST_SENTENCE) {
                    Ok(Event::Said { stopped: true, .. }) => return Ok(()),
                    Ok(Event::Said { ok, error, .. }) => return if ok { Ok(()) } else { Err(error) },
                    Ok(_) => heard = true,
                    Err(_) => break,
                }
            }
        }
        // Saying it all again would be worse than losing the end
        if heard || self.is_stopped() {
            return Ok(());
        }
        speak_once(&self.text, &self.voice, &self.rate)
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        if let Some(e) = &self.engine {
            lock(&e.waiting).remove(&self.id);
        }
    }
}

/// Says a whole text and waits until it was heard.
pub(crate) fn speak(text: &str, voice: &str, rate: &str) -> Result<(), String> {
    let mut speech = Speech::new(voice, rate);
    for sentence in Sentences::default().next(text, true) {
        speech.say(&sentence);
    }
    speech.finish()
}

pub(crate) fn stop_everything() {
    if !stop() {
        stop_speaking_once();
    }
}

/// Cuts a text that is still being written into sentences, each as soon as it is complete.
#[derive(Debug, Default)]
pub struct Sentences {
    /// Bytes of the text that are done with
    done: usize,
    /// Characters that were given out
    said: usize,
    in_code: bool,
    saw_code: bool,
    enough: bool,
}

/// An answer is spoken up to about here. The whole of it is on the screen.
const SPOKEN_CHARS: usize = 520;
/// The very first piece may end at a comma after this many bytes, if this many more have followed. The
/// voice service takes longer for longer pieces, and ", sir" must not be torn off.
const FIRST_PIECE: usize = 20;
const AFTER_COMMA: usize = 14;

impl Sentences {
    /// `text` is everything written so far; `finished`: nothing more comes.
    pub fn next(&mut self, text: &str, finished: bool) -> Vec<String> {
        let mut out = Vec::new();
        while !self.enough && self.done < text.len() {
            let rest = &text[self.done..];
            if self.in_code {
                match rest.find("```") {
                    Some(end) => {
                        self.done += end + 3;
                        self.in_code = false;
                        continue;
                    }
                    None => {
                        if finished {
                            self.done = text.len();
                        }
                        break;
                    }
                }
            }
            let code = rest.find("```");
            let part = &rest[..code.unwrap_or(rest.len())];
            let end = sentence_end(part).or_else(|| (finished || code.is_some()).then_some(part.len())).or_else(|| {
                if self.said > 0 {
                    return None;
                }
                part.char_indices()
                    .map(|(i, c)| (i, c, &part[i + c.len_utf8()..]))
                    .filter(|(i, c, after)| matches!(c, ',' | ';' | '،') && *i >= FIRST_PIECE && after.starts_with(' ') && after.len() > AFTER_COMMA)
                    .map(|(i, c, _)| i + c.len_utf8())
                    .next()
            });
            let Some(end) = end else { break };
            self.done += end;
            if code == Some(end) {
                self.done += 3;
                self.in_code = true;
                self.saw_code = true;
            }
            let sentence = part[..end].trim();
            if sentence.chars().any(char::is_alphanumeric) {
                self.said += sentence.chars().count();
                self.enough = self.said >= SPOKEN_CHARS;
                out.push(sentence.to_string());
            }
        }
        if finished && self.said == 0 && self.saw_code {
            self.said = 1;
            out.push("Done. I've written the code and placed it on your screen.".into());
        }
        out
    }
}

/// Where the first sentence ends. The character after it has to be there already: "3.5" is no end.
fn sentence_end(text: &str) -> Option<usize> {
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let next = chars.peek().map(|(_, n)| *n);
        let end = i + c.len_utf8();
        match c {
            '\n' if !text[..i].trim().is_empty() => return Some(end),
            '.' | '!' | '?' | '؟' | '…' if next.is_some_and(char::is_whitespace) => {
                let word = text[..i].rsplit(char::is_whitespace).next().unwrap_or("");
                let short = ["mr", "mrs", "ms", "dr", "st", "e.g", "i.e", "vs", "no", "approx"].contains(&word.to_lowercase().as_str());
                // "3. Open the lid": the number belongs to what follows
                let number = !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()) && text[..i].trim() == word;
                if c != '.' || !(short || number) {
                    return Some(end);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_piece_may_end_at_a_comma() {
        let mut s = Sentences::default();
        assert!(s.next("A tomato is botanically a fruit, though", false).is_empty(), "too little has followed");
        assert_eq!(s.next("A tomato is botanically a fruit, though in the kitchen", false), ["A tomato is botanically a fruit,"]);
        assert!(s.next("A tomato is botanically a fruit, though in the kitchen it is, for most people, a", false).is_empty(), "only the first");
        // The name at the end stays where it belongs
        assert!(Sentences::default().next("Leonardo da Vinci painted the Mona Lisa, sir", false).is_empty());
        assert_eq!(Sentences::default().next("Leonardo da Vinci painted the Mona Lisa, sir. In", false), ["Leonardo da Vinci painted the Mona Lisa, sir."]);
        assert!(Sentences::default().next("Yes, sir, that is what I would call", false).is_empty());
    }

    /// Everything that is given out while `text` arrives in small pieces
    fn spoken(text: &str) -> Vec<String> {
        let mut s = Sentences::default();
        let mut out = Vec::new();
        for (i, c) in text.char_indices() {
            out.extend(s.next(&text[..i + c.len_utf8()], false));
        }
        out.extend(s.next(text, true));
        out
    }

    #[test]
    fn sentences_come_as_soon_as_they_are_complete() {
        let mut s = Sentences::default();
        assert!(s.next("It is 3.5 degrees", false).is_empty());
        assert_eq!(s.next("It is 3.5 degrees. Take a", false), ["It is 3.5 degrees."]);
        assert!(s.next("It is 3.5 degrees. Take a coat", false).is_empty());
        assert_eq!(s.next("It is 3.5 degrees. Take a coat", true), ["Take a coat"]);
        assert_eq!(spoken("Good evening, Dr. Banner! Shall we?"), ["Good evening, Dr. Banner!", "Shall we?"]);
        assert_eq!(spoken("Two steps:\n1. Open it.\n2. Close it."), ["Two steps:", "1. Open it.", "2. Close it."]);
        assert_eq!(spoken("الجو جميل اليوم؟ نعم."), ["الجو جميل اليوم؟", "نعم."]);
        assert!(spoken("  \n").is_empty());
    }

    #[test]
    fn a_long_first_sentence_starts_at_a_comma() {
        let text = "The sky looks blue because of the air itself, which scatters short waves of light far more than the long ones, everywhere.";
        let all = spoken(text);
        assert_eq!(all[0], "The sky looks blue because of the air itself,");
        assert_eq!(all.len(), 2, "{all:?}");
        assert_eq!(all.join(" "), text);
    }

    #[test]
    fn code_is_not_read_aloud_and_long_answers_end() {
        assert_eq!(spoken("Here it is.\n```rust\nlet a = 1. ;\n```\nRun it."), ["Here it is.", "Run it."]);
        assert_eq!(spoken("```\nlet a = 1;\n```"), ["Done. I've written the code and placed it on your screen."]);
        let long = "This sentence has exactly forty letters. ".repeat(40);
        let chars: usize = spoken(&long).iter().map(|s| s.chars().count()).sum();
        assert!((SPOKEN_CHARS..SPOKEN_CHARS + 60).contains(&chars), "{chars}");
    }

    /// An imitation of the engine: answers every line in the way the real one does
    fn imitation(script: &str) -> Option<Arc<Engine>> {
        let python = ["python3", "python"].into_iter().find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()))?;
        let mut cmd = Command::new(python);
        cmd.args(["-u", "-c", script]);
        Some(Engine::start(cmd).expect("imitation"))
    }

    #[test]
    fn the_engine_answers_and_its_end_is_noticed() {
        let script = r#"
import sys,json
def t(**k): print(json.dumps(k),flush=True)
print("some library says hello"); t(on="ready")
for l in sys.stdin:
    a=json.loads(l)
    if a["do"]=="listen": t(on="heard",id=a["id"],ok=True,text="quiet" if a["quiet"] else "loud",error="",duration_ms=5)
    if a["do"]=="say": t(on="speaking",id=a["id"],text=a["text"])
    if a["do"]=="end": t(on="said",id=a["id"],ok=True,stopped=False,error="")
    if a["do"]=="deaf": break
"#;
        let Some(engine) = imitation(script) else { return };
        *lock(&KEPT) = Kept { engine: Some(Arc::clone(&engine)), starts: MOST_STARTS };
        WANTED.store(true, Relaxed);
        assert_eq!(listen(true).unwrap().text, "quiet");
        assert_eq!(listen(false).unwrap().text, "loud");

        let mut speech = Speech::new("v", "+6%");
        speech.say("One.");
        speech.say("Two.");
        assert_eq!(speech.text, "One. Two.");
        speech.finish().unwrap();
        assert!(!is_speaking());

        // What was stopped stays silent, also when more is written afterwards
        let mut speech = Speech::new("v", "+6%");
        stop();
        speech.say("Not this.");
        assert!(speech.text.is_empty());
        speech.finish().unwrap();
        let mut next = Speech::new("v", "+6%");
        next.say("But this.");
        assert_eq!(next.text, "But this.");
        next.finish().unwrap();
        assert!(lock(&engine.waiting).is_empty());

        // The engine ends in the middle: nobody waits for ever, and the slow way takes over
        stop_listening();
        assert!(listen(true).is_none());
        assert!(running().is_none());
        WANTED.store(false, Relaxed);
    }
}
