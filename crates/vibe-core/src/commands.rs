//! What Jarvis understands and does by itself, without asking an AI model: sound, screen, music,
//! programs, reminders, the weather and how the computer is doing. It answers at once, works
//! without a network, and never guesses: a sentence either matches as a whole or goes to the model.

use chrono::{Datelike, Duration as Span, Local, NaiveDateTime, NaiveTime, Timelike};
use std::process::{Command, Stdio};

use crate::apps::AppEntry;
use crate::jarvis::JarvisConfig;
use crate::system_controls as controls;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    To(u8),
    By(i8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    ShutDown,
    Restart,
    LogOut,
}

impl PowerAction {
    pub fn question(self) -> &'static str {
        match self {
            Self::ShutDown => "Shut down the computer?",
            Self::Restart => "Restart the computer?",
            Self::LogOut => "Log out?",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ShutDown => "Shut down",
            Self::Restart => "Restart",
            Self::LogOut => "Log out",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    /// Seconds from now
    In(u32),
    /// Hour and minute; the next time the clock shows it. The flag: morning or evening was said.
    At(u32, u32, bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Volume(Level),
    Mute(bool),
    Brightness(Level),
    Media(&'static str),
    NowPlaying,
    NightLight(bool),
    DoNotDisturb(bool),
    /// Minutes, or `None` to end it
    Focus(Option<u32>),
    PowerMode(&'static str),
    Wifi(bool),
    Bluetooth(bool),
    Lock,
    ScreenOff,
    Suspend,
    /// Only after a press on the screen: a voice from a film must not switch the computer off
    Power(PowerAction),
    /// Name, program, its arguments
    OpenApp(String, String, Vec<String>),
    OpenSite(String),
    SearchWeb(String),
    FindFile(String),
    Screenshot,
    /// Needs a model afterwards: the question about what the screen shows
    LookAtScreen(String),
    Status,
    Battery,
    Storage,
    Time,
    Date,
    Briefing,
    Weather(Option<String>),
    HomeCity(String),
    Remind(When, String),
    Reminders,
    CancelReminders,
    CallMe(String),
    /// In the person's own words
    Remember(String),
    Forget(String),
    Abilities,
    WhoAreYou,
    AreYouThere,
    Thanks,
    Quiet,
}

impl Intent {
    /// An AI model may ask for this one. The rest needs the person: it ends the session, changes
    /// what Jarvis knows about them, or shows the screen to somebody.
    pub fn allowed_for_models(&self) -> bool {
        !matches!(
            self,
            Self::Power(_) | Self::Suspend | Self::LookAtScreen(_) | Self::CallMe(_) | Self::HomeCity(_) | Self::Quiet | Self::Wifi(false)
                | Self::Remember(_) | Self::Forget(_)
        )
    }

    /// Worth a line in the diary. The time and the volume are not. What should be remembered has its own
    /// place, and what should be forgotten must not be written down once more.
    pub fn for_the_diary(&self) -> bool {
        matches!(
            self,
            Self::OpenApp(..) | Self::OpenSite(_) | Self::SearchWeb(_) | Self::FindFile(_) | Self::Screenshot | Self::Remind(..)
                | Self::CancelReminders | Self::Focus(_) | Self::PowerMode(_) | Self::HomeCity(_) | Self::CallMe(_) | Self::LookAtScreen(_)
        )
    }
}

/// What came of it. `reply` is what Jarvis says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub reply: String,
    pub ok: bool,
}

// ─── Understanding ───

const SITES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com"),
    ("gmail", "https://mail.google.com"),
    ("google", "https://www.google.com"),
    ("github", "https://github.com"),
    ("wikipedia", "https://www.wikipedia.org"),
    ("netflix", "https://www.netflix.com"),
    ("whatsapp", "https://web.whatsapp.com"),
    ("reddit", "https://www.reddit.com"),
];

/// `None`: not for Jarvis itself, ask the model. Several requests in one sentence come back in order.
pub fn understand(said: &str, apps: &[AppEntry]) -> Option<Vec<Intent>> {
    let words = plain_words(said);
    if words.is_empty() {
        return None;
    }
    // Before anything else: "remember that I open the shop at nine and close at six" is one thing
    if let Some(memory) = memory(said) {
        return Some(vec![memory]);
    }
    if words.len() > 40 {
        return None;
    }
    if let Some(one) = single(&words, said, apps) {
        return Some(vec![one]);
    }
    let mut all = Vec::new();
    for part in words.split(|w| w == "and" || w == "then" || w == ",").filter(|p| !p.is_empty()) {
        let one = single(&trim_politeness(part), "", apps)?;
        // These need the window or the model, or end everything: only on their own
        if matches!(one, Intent::Power(_) | Intent::LookAtScreen(_) | Intent::Suspend | Intent::Quiet) {
            return None;
        }
        all.push(one);
    }
    (all.len() > 1).then_some(all)
}

/// "Remember that ...", "my name is ...", "forget that ...". Only what clearly asks for it. The words stay as they were said.
fn memory(said: &str) -> Option<Intent> {
    let mut text = said.trim().trim_end_matches(['.', '!']).trim();
    let after = |text: &'static str| move |t: &str| t.get(..text.len()).filter(|s| s.eq_ignore_ascii_case(text)).map(|_| text.len());
    for polite in ["please ", "jarvis, ", "jarvis ", "hey ", "ok ", "okay ", "can you ", "could you ", "please ", "also "] {
        if let Some(n) = after(polite)(text) {
            text = text[n..].trim_start();
        }
    }
    let rest = |starts: &[&'static str]| starts.iter().find_map(|s| after(s)(text)).map(|n| text[n..].trim().trim_start_matches([',', ':']).trim()).filter(|r| r.contains(char::is_alphabetic));
    // "Remember when we ...?" asks, "remember to call him" wants a reminder with a time
    if text.ends_with('?') {
        return None;
    }
    if let Some(fact) = rest(&["remember that ", "remember this: ", "remember this, ", "remember: ", "don't forget that ", "keep in mind that ", "make a note that ", "note that ", "take a note: "]) {
        return Some(Intent::Remember(fact.into()));
    }
    if let Some(fact) = rest(&["remember my ", "remember i "]) {
        return (fact.split(' ').count() > 1).then(|| Intent::Remember(text[text.len() - fact.len() - if after("remember my ")(text).is_some() { 3 } else { 2 }..].into()));
    }
    if let Some(name) = rest(&["my name is ", "my name's "]) {
        return (name.split(' ').count() <= 4).then(|| Intent::Remember(text.into()));
    }
    let what = rest(&["forget that ", "forget about ", "forget what i said about ", "forget what i told you about ", "forget my ", "forget everything about "])?;
    (!matches!(what.to_lowercase().as_str(), "it" | "that" | "this")).then(|| Intent::Forget(what.into()))
}

/// Lower case, no punctuation, numbers as digits, no "please".
fn plain_words(said: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in said.to_lowercase().replace('’', "'").replace("p.m.", "pm").replace("a.m.", "am").split_whitespace() {
        let comma = raw.ends_with([',', ';', '.']);
        let word = raw.trim_matches(|c: char| !c.is_alphanumeric());
        if !word.is_empty() {
            out.push(match word {
                "what's" => "what is".into(),
                "how's" => "how is".into(),
                "where's" => "where is".into(),
                "i'm" => "i am".into(),
                _ => word.to_string(),
            });
        }
        if comma && !out.is_empty() && out.last().is_some_and(|w| w != ",") {
            out.push(",".into());
        }
    }
    let words: Vec<String> = out.join(" ").split(' ').map(str::to_string).collect();
    trim_politeness(&digits(&words))
}

fn trim_politeness(words: &[String]) -> Vec<String> {
    const BEFORE: &[&str] = &[
        "please", "jarvis", "hey", "okay", "ok", "now", "could you", "can you", "would you", "will you", "i want you to",
        "i would like you to", "go ahead and", "kindly", ",",
    ];
    const AFTER: &[&str] = &["please", "jarvis", "for me", "now", "right now", "thanks", "thank you", ","];
    let mut w: Vec<&str> = words.iter().map(String::as_str).collect();
    loop {
        let len = w.len();
        for p in BEFORE {
            let p: Vec<&str> = p.split(' ').collect();
            if w.len() > p.len() && w.starts_with(&p) {
                w.drain(..p.len());
            }
        }
        for p in AFTER {
            let p: Vec<&str> = p.split(' ').collect();
            if w.len() > p.len() && w.ends_with(&p) {
                w.truncate(w.len() - p.len());
            }
        }
        if w.len() == len {
            return w.into_iter().map(str::to_string).collect();
        }
    }
}

/// "forty five percent" becomes "45".
fn digits(words: &[String]) -> Vec<String> {
    const ONES: [&str; 20] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen",
        "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
    ];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let one = |w: &str| ONES.iter().position(|o| *o == w);
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        let (tens, rest) = w.split_once('-').map_or((w, None), |(a, b)| (a, Some(b)));
        if let Some(t) = TENS.iter().position(|t| *t == tens) {
            let mut n = (t + 2) * 10;
            let next = rest.or_else(|| words.get(i + 1).map(String::as_str)).and_then(one).filter(|n| (1..10).contains(n));
            if let Some(o) = next {
                n += o;
                i += usize::from(rest.is_none());
            }
            out.push(n.to_string());
        } else if w == "hundred" {
            // "a hundred", "one hundred"
            if out.last().is_some_and(|l| l == "a" || l == "1") {
                out.pop();
            }
            out.push("100".into());
        } else if let Some(n) = one(w) {
            out.push(n.to_string());
        } else if w != "percent" {
            out.push(w.strip_suffix('%').unwrap_or(w).to_string());
        }
        i += 1;
    }
    out
}

fn single(words: &[String], said: &str, apps: &[AppEntry]) -> Option<Intent> {
    let all: Vec<&str> = words.iter().map(String::as_str).filter(|w| *w != ",").collect();
    let whole = all.join(" ");
    // Articles say nothing here, and people leave them out or put them in as they like
    let short: Vec<&str> = all.iter().copied().filter(|w| !matches!(*w, "the" | "my" | "a" | "an" | "this" | "some")).collect();
    let s = short.join(" ");

    fixed(&s)
        .or_else(|| level(&short))
        .or_else(|| switch(&s))
        .or_else(|| reminder(&all))
        .or_else(|| with_words(&whole, &s, said, apps))
}

/// Sentences that mean one thing
fn fixed(s: &str) -> Option<Intent> {
    Some(match s {
        "mute" | "mute sound" | "mute volume" | "mute audio" | "turn off sound" | "turn sound off" => Intent::Mute(true),
        "unmute" | "unmute sound" | "unmute volume" | "unmute audio" | "turn on sound" | "turn sound on" => Intent::Mute(false),
        "pause" | "pause music" | "pause song" | "pause video" | "pause playback" | "stop music" | "stop song" => Intent::Media("pause"),
        "play" | "play music" | "resume" | "resume music" | "resume video" | "resume playback" | "continue music" => Intent::Media("play"),
        "next song" | "next track" | "skip song" | "skip track" | "play next song" | "play next track" => Intent::Media("next"),
        "previous song" | "previous track" | "last song" | "play previous song" | "go back one song" => Intent::Media("previous"),
        "what is playing" | "what song is" | "what song is playing" | "which song is" | "what is song" => Intent::NowPlaying,
        "lock" | "lock screen" | "lock computer" | "lock it" | "lock pc" => Intent::Lock,
        "screen off" | "turn off screen" | "turn screen off" | "switch off screen" | "turn off display" => Intent::ScreenOff,
        "suspend" | "suspend computer" | "sleep computer" | "put computer to sleep" => Intent::Suspend,
        "shut down" | "shutdown" | "shut down computer" | "shutdown computer" | "turn off computer" | "turn computer off" | "power off"
        | "power off computer" | "shut computer down" => Intent::Power(PowerAction::ShutDown),
        "restart" | "reboot" | "restart computer" | "reboot computer" | "restart pc" => Intent::Power(PowerAction::Restart),
        "log out" | "log me out" | "sign out" | "sign me out" => Intent::Power(PowerAction::LogOut),
        "take screenshot" | "screenshot" | "take picture of screen" | "capture screen" => Intent::Screenshot,
        "status" | "status report" | "give me status report" | "systems check" | "system check" | "check systems" | "check all systems"
        | "system status" | "run diagnostics" | "run diagnostic" | "run systems check" | "run system check" | "diagnostics"
        | "how is computer" | "how is computer doing" | "how are systems" | "computer status" | "are all systems normal" => Intent::Status,
        "battery" | "battery level" | "battery status" | "how is battery" | "what is battery level" | "how much battery is left"
        | "how much battery do i have" | "how much battery do i have left" | "how much power is left" => Intent::Battery,
        "storage" | "disk space" | "free space" | "how much space is left" | "how much disk space is left" | "how much storage is left"
        | "how much space do i have" | "how much space do i have left" => Intent::Storage,
        "time" | "what time is it" | "what is time" | "tell me time" | "tell me what time it is" => Intent::Time,
        "date" | "what day is it" | "what day is it today" | "what is date" | "what is date today" | "what is today's date"
        | "what date is it" | "what day is today" => Intent::Date,
        "good morning" | "morning" | "brief me" | "briefing" | "morning briefing" | "daily briefing" | "give me briefing"
        | "give me morning briefing" => Intent::Briefing,
        "reminders" | "list reminders" | "what are reminders" | "what reminders do i have" | "show reminders" | "list timers"
        | "how long is left on timer" | "how much time is left" | "how much time is left on timer" => Intent::Reminders,
        "cancel timer" | "cancel timers" | "stop timer" | "cancel reminder" | "cancel reminders" | "cancel all reminders"
        | "cancel all timers" | "cancel alarm" | "stop alarm" | "delete all reminders" => Intent::CancelReminders,
        "what can you do" | "what are you able to do" | "help" | "what can i say" | "what can i ask you" => Intent::Abilities,
        "who are you" | "what are you" | "introduce yourself" | "what is your name" => Intent::WhoAreYou,
        "are you there" | "you there" | "are you up" | "you up" | "are you awake" => Intent::AreYouThere,
        "thanks" | "thank you" | "thank you very much" | "thanks lot" | "good job" | "well done" | "nice work" => Intent::Thanks,
        "stop" | "quiet" | "be quiet" | "stop talking" | "shut up" | "never mind" | "nevermind" | "forget it" | "forget about it" | "that is all" | "enough" => Intent::Quiet,
        _ => return None,
    })
}

/// Volume and brightness, with or without a number
fn level(words: &[&str]) -> Option<Intent> {
    let number = |w: &str| match w {
        "max" | "maximum" | "full" => Some(100),
        "half" => Some(50),
        "min" | "minimum" => Some(5),
        _ => w.parse::<u32>().ok().filter(|n| *n <= 100),
    };
    let mut rest = words.to_vec();
    let mut value = rest.last().and_then(|w| number(w));
    let mut by = false;
    if value.is_some() {
        rest.pop();
        if matches!(rest.last(), Some(&"to" | &"at" | &"by")) {
            by = rest.pop() == Some("by");
        }
    } else if matches!(rest.last(), Some(&"bit" | &"little")) {
        rest.pop();
        value = Some(5);
        by = true;
    }
    let to_number = by || matches!(words.get(rest.len()), Some(&"to" | &"at"));
    let phrase = rest.join(" ");
    const SET: &[&str] = &["volume", "set volume", "turn volume", "put volume", "change volume", "sound", "set sound", "sound volume"];
    const UP: &[&str] = &["volume up", "turn up volume", "turn volume up", "increase volume", "raise volume", "louder", "turn it up", "make it louder", "turn up sound", "turn sound up", "turn up music", "turn music up"];
    const DOWN: &[&str] = &["volume down", "turn down volume", "turn volume down", "decrease volume", "lower volume", "reduce volume", "quieter", "turn it down", "make it quieter", "turn down sound", "turn sound down", "turn down music", "turn music down"];
    const LIGHT: &[&str] = &["brightness", "set brightness", "screen brightness", "set screen brightness", "change brightness", "turn brightness", "put brightness"];
    const LIGHTER: &[&str] = &["brighter", "brightness up", "turn up brightness", "turn brightness up", "increase brightness", "raise brightness", "make screen brighter", "make it brighter"];
    const DARKER: &[&str] = &["darker", "dim screen", "brightness down", "turn down brightness", "turn brightness down", "decrease brightness", "lower brightness", "reduce brightness", "make screen darker", "make it darker"];
    let p = phrase.as_str();
    let step = |sign: i8| match value {
        Some(n) if to_number && !by => Level::To(n as u8),
        Some(n) => Level::By(n as i8 * sign),
        None => Level::By(10 * sign),
    };
    Some(match () {
        _ if SET.contains(&p) && !by => Intent::Volume(Level::To(value? as u8)),
        _ if LIGHT.contains(&p) && !by => Intent::Brightness(Level::To(value? as u8)),
        _ if UP.contains(&p) => Intent::Volume(step(1)),
        _ if DOWN.contains(&p) => Intent::Volume(step(-1)),
        _ if LIGHTER.contains(&p) => Intent::Brightness(step(1)),
        _ if DARKER.contains(&p) => Intent::Brightness(step(-1)),
        _ => return None,
    })
}

/// "turn on X", "turn X off", "enable X"
fn switch(s: &str) -> Option<Intent> {
    let forms = [
        ("turn on ", "", true), ("switch on ", "", true), ("enable ", "", true), ("activate ", "", true), ("start ", "", true),
        ("turn off ", "", false), ("switch off ", "", false), ("disable ", "", false), ("deactivate ", "", false), ("stop ", "", false), ("end ", "", false),
        ("turn ", " on", true), ("switch ", " on", true), ("turn ", " off", false), ("switch ", " off", false),
        ("switch to ", "", true), ("go to ", "", true), ("", " on", true), ("", " off", false),
    ];
    for (before, after, on) in forms {
        let Some(what) = s.strip_prefix(before).and_then(|r| r.strip_suffix(after)) else { continue };
        return Some(match what {
            "night light" | "night mode" | "blue light filter" => Intent::NightLight(on),
            "do not disturb" | "don't disturb" | "do not disturb mode" => Intent::DoNotDisturb(on),
            "notifications" => Intent::DoNotDisturb(!on),
            "wifi" | "wi-fi" | "wireless" => Intent::Wifi(on),
            "bluetooth" => Intent::Bluetooth(on),
            "focus" | "focus mode" | "focus time" => Intent::Focus(on.then_some(25)),
            "power saver" | "power saving" | "power saving mode" | "battery saver" | "battery saver mode" => {
                Intent::PowerMode(if on { "power-saver" } else { "balanced" })
            }
            "performance" | "performance mode" | "high performance mode" | "full power" => {
                Intent::PowerMode(if on { "performance" } else { "balanced" })
            }
            "balanced mode" | "balanced power" if on => Intent::PowerMode("balanced"),
            _ => continue,
        });
    }
    let silence = ["silence notifications", "mute notifications", "hold notifications"];
    if silence.contains(&s) {
        return Some(Intent::DoNotDisturb(true));
    }
    let minutes = s.strip_prefix("focus for ").or_else(|| s.strip_prefix("start focus for ")).or_else(|| s.strip_prefix("focus mode for "))?;
    let seconds = duration(&minutes.split(' ').collect::<Vec<_>>())?;
    Some(Intent::Focus(Some((seconds / 60).clamp(1, 600))))
}

/// "1 hour and 30 minutes" in seconds; everything given must belong to it
fn duration(words: &[&str]) -> Option<u32> {
    let mut total = 0u32;
    let mut number: Option<f32> = None;
    let mut seen = false;
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        // "5-minute", "10min"
        let (w, glued) = match w.find(|c: char| !c.is_ascii_digit() && c != '.') {
            Some(at) if at > 0 => (w[at..].trim_start_matches('-'), w[..at].parse::<f32>().ok()),
            _ => (w, None),
        };
        number = glued.or(number);
        let unit = match w {
            "second" | "seconds" | "sec" | "secs" => 1.0,
            "minute" | "minutes" | "min" | "mins" => 60.0,
            "hour" | "hours" => 3600.0,
            "and" if words.get(i + 1..i + 3) == Some(&["a", "half"]) => {
                // "an hour and a half", "2 and a half hours"
                match number {
                    Some(n) => number = Some(n + 0.5),
                    None if seen => total += if words.get(i.wrapping_sub(1)).is_some_and(|u| u.starts_with("hour")) { 1800 } else { 30 },
                    None => return None,
                }
                i += 3;
                continue;
            }
            "and" | "," if seen && number.is_none() => {
                i += 1;
                continue;
            }
            "a" | "an" if number.is_none() || number == Some(0.5) => {
                number = number.or(Some(1.0));
                i += 1;
                continue;
            }
            "half" => {
                number = Some(0.5);
                i += 1;
                continue;
            }
            "quarter" => {
                number = Some(0.25);
                i += 1;
                continue;
            }
            "of" if number == Some(0.25) => {
                i += 1;
                continue;
            }
            _ => {
                number = Some(w.parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 0.0 && number.is_none())?);
                i += 1;
                continue;
            }
        };
        total = total.checked_add((number.take()?.min(100_000.0) * unit) as u32)?;
        seen = true;
        i += 1;
    }
    (seen && number.is_none() && total > 0 && total <= 30 * 24 * 3600).then_some(total)
}

/// "5 pm", "17:30", "7 in the morning". How many words it takes is the caller's business.
fn clock(words: &[&str]) -> Option<When> {
    let joined = words.join(" ");
    let mut half: Option<bool> = None;
    let mut rest = joined.as_str();
    for (ending, evening) in [("pm", true), ("am", false), ("in the evening", true), ("in the afternoon", true), ("in the morning", false), ("tonight", true)] {
        if let Some(r) = rest.strip_suffix(ending) {
            half = Some(evening);
            rest = r.trim_end();
            break;
        }
    }
    let rest = rest.strip_suffix("o'clock").unwrap_or(rest).trim();
    let (h, m) = match rest {
        "noon" => return Some(When::At(12, 0, true)),
        "midnight" => return Some(When::At(0, 0, true)),
        _ => match rest.split_once([':', ' ', '.']) {
            Some((h, m)) => (h.parse::<u32>().ok()?, Some(m).filter(|m| m.len() == 2)?.parse::<u32>().ok()?),
            None => (rest.parse::<u32>().ok()?, 0),
        },
    };
    if h > 23 || m > 59 || (half.is_some() && (h == 0 || h > 12)) {
        return None;
    }
    Some(match half {
        Some(true) => When::At(h % 12 + 12, m, true),
        Some(false) => When::At(h % 12, m, true),
        // 17 o'clock is clear, 5 o'clock is not
        None => When::At(h, m, h > 12 || h == 0),
    })
}

fn reminder(words: &[&str]) -> Option<Intent> {
    let s = words.join(" ");
    let when = |t: &str| -> Option<When> {
        let w: Vec<&str> = t.split(' ').collect();
        match w.first()? {
            &"in" | &"for" => duration(&w[1..]).map(When::In),
            &"at" => clock(&w[1..]),
            _ => None,
        }
    };
    if let Some(rest) = s.strip_prefix("remind me ") {
        // The time may come first or last: "in 5 minutes to call home", "to call home at 5 pm"
        if let Some((time, what)) = rest.split_once(" to ").or_else(|| rest.split_once(" that ")) {
            if let Some(w) = when(time) {
                return Some(Intent::Remind(w, what.to_string()));
            }
        }
        let what = rest.strip_prefix("to ").or_else(|| rest.strip_prefix("that ")).or_else(|| rest.strip_prefix("about "))?;
        let at = what.rmatch_indices(" in ").chain(what.rmatch_indices(" at ")).map(|(i, _)| i);
        return at.into_iter().find_map(|i| Some(Intent::Remind(when(what[i..].trim())?, what[..i].to_string())));
    }
    for start in ["wake me up ", "wake me ", "set an alarm ", "set the alarm ", "set alarm ", "alarm "] {
        if let Some(w) = s.strip_prefix(start).and_then(when) {
            return Some(Intent::Remind(w, "Time to wake up".into()));
        }
    }
    let timer = ["set a timer ", "set the timer ", "set timer ", "start a timer ", "start timer ", "timer "].iter().find_map(|p| s.strip_prefix(p));
    if let Some(rest) = timer {
        let time = rest.strip_prefix("for ").or_else(|| rest.strip_prefix("of ")).unwrap_or(rest);
        return duration(&time.split(' ').collect::<Vec<_>>()).map(|n| Intent::Remind(When::In(n), String::new()));
    }
    // "set a 5 minute timer"
    let time = s.strip_suffix(" timer")?;
    let time = ["set a ", "set an ", "start a ", "start an ", "set ", "start ", ""].iter().find_map(|p| time.strip_prefix(p))?;
    duration(&time.split(' ').collect::<Vec<_>>()).map(|n| Intent::Remind(When::In(n), String::new()))
}

/// Requests with a name or a question in them
fn with_words(whole: &str, s: &str, said: &str, apps: &[AppEntry]) -> Option<Intent> {
    let after = |starts: &[&str]| starts.iter().find_map(|p| whole.strip_prefix(p)).map(str::trim).filter(|r| !r.is_empty());
    let count = |t: &str| t.split(' ').count();

    if s.contains("on screen") || s.contains("at screen") || s == "read screen" {
        let first = s.split(' ').next().unwrap_or("");
        if ["what", "explain", "read", "look", "describe", "summarize", "translate", "help"].contains(&first) && count(s) <= 14 {
            return Some(Intent::LookAtScreen(if said.is_empty() { whole.into() } else { said.trim().into() }));
        }
    }
    if let Some(name) = after(&["open the ", "open my ", "open ", "launch ", "start the ", "start ", "show me the ", "bring up the ", "bring up "]) {
        let name = name.strip_suffix(" app").or_else(|| name.strip_suffix(" program")).unwrap_or(name);
        if let Some(app) = find_app(name, apps) {
            return Some(Intent::OpenApp(app.name.clone(), app.command.clone(), app.args.clone()));
        }
    }
    if let Some(name) = after(&["open ", "go to ", "take me to "]) {
        if let Some((_, url)) = SITES.iter().find(|(n, _)| *n == name) {
            return Some(Intent::OpenSite((*url).into()));
        }
        // A file has a dot too: only what ends like an address
        let ending = name.rsplit('.').next().unwrap_or("");
        if count(name) == 1
            && name.contains('.')
            && ["com", "org", "net", "io", "dev", "ai", "app", "co", "eg", "sa", "uk", "de", "edu", "gov"].contains(&ending)
            && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        {
            return Some(Intent::OpenSite(format!("https://{name}")));
        }
    }
    if let Some(what) = after(&["search the web for ", "search the internet for ", "search online for ", "search google for ", "google "]) {
        return Some(Intent::SearchWeb(what.into()));
    }
    if let Some(what) = whole.strip_suffix(" online").and_then(|w| w.strip_prefix("search for ").or_else(|| w.strip_prefix("look up "))) {
        return Some(Intent::SearchWeb(what.into()));
    }
    if let Some(what) = after(&[
        "find the file ", "find my file ", "find a file called ", "find a file named ", "find file ", "find files called ", "find files named ",
        "where is the file ", "where is my file ", "look for the file ", "look for a file called ",
    ]) {
        let what = what.strip_prefix("called ").or_else(|| what.strip_prefix("named ")).unwrap_or(what);
        return (count(what) <= 5).then(|| Intent::FindFile(what.into()));
    }
    if let Some(city) = after(&["set my city to ", "my city is ", "i live in "]) {
        return (count(city) <= 3).then(|| Intent::HomeCity(title_case(city)));
    }
    if let Some(name) = after(&["call me ", "address me as "]) {
        let not_a_name = ["back", "later", "a", "an", "when", "if", "tomorrow", "at", "in", "on", "the", "crazy", "after", "before", "today", "soon", "again"];
        let first = name.split(' ').next().unwrap_or("");
        return (count(name) <= 2 && !not_a_name.contains(&first) && name.chars().all(|c| c.is_alphabetic() || matches!(c, ' ' | '\'' | '-')))
            .then(|| Intent::CallMe(name.into()));
    }
    weather(s)
}

fn weather(s: &str) -> Option<Intent> {
    let rest = ["what is weather", "how is weather", "weather", "tell me weather", "what is forecast", "weather forecast", "forecast"]
        .iter()
        .filter_map(|p| s.strip_prefix(p))
        .min_by_key(|r| r.len())?;
    let mut rest = format!(" {rest} ").replace(" like ", " ").replace(" today ", " ").replace(" right now ", " ").replace(" outside ", " ");
    rest = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    if rest.is_empty() {
        return Some(Intent::Weather(None));
    }
    let city = rest.strip_prefix("in ").or_else(|| rest.strip_prefix("for "))?;
    let fits = city.split(' ').count() <= 3 && city.chars().all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\''));
    fits.then(|| Intent::Weather(Some(title_case(city))))
}

fn title_case(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// The installed program with this name. Close names count only when one program has them.
pub fn find_app<'a>(name: &str, apps: &'a [AppEntry]) -> Option<&'a AppEntry> {
    let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let asked = match name {
        "chrome" | "chromium" | "web browser" | "internet" => "browser".into(),
        "file manager" | "explorer" | "file explorer" => "files".into(),
        "vscode" | "visual studio code" | "code editor" => "vscode".into(),
        "system monitor" => "taskmanager".into(),
        "console" | "command line" => "terminal".into(),
        "text editor" => "notepad".into(),
        _ => plain(name),
    };
    if asked.len() < 3 {
        return None;
    }
    if let Some(exact) = apps.iter().find(|a| plain(&a.name) == asked) {
        return Some(exact);
    }
    // "gimp" for "GNU Image Manipulation Program (GIMP)", "writer" for "LibreOffice Writer"
    let wanted: Vec<String> = name.split(' ').map(plain).collect();
    let mut close = apps.iter().filter(|a| {
        let has: Vec<String> = a.name.split_whitespace().map(plain).collect();
        wanted.iter().all(|w| has.contains(w))
    });
    let first = close.next()?;
    close.next().is_none().then_some(first)
}

// ─── Doing ───

/// Does it and says how it went. Takes up to a few seconds: never call it on a drawing thread.
/// `Power` and `LookAtScreen` are not done here, because they need the window or a model.
pub fn carry_out(intents: &[Intent]) -> Answer {
    let mut cfg = crate::jarvis::load_jarvis_config();
    let mut parts = Vec::new();
    let mut ok = true;
    for intent in intents {
        match act(intent, &mut cfg) {
            Ok(said) => parts.push(said),
            Err(why) => {
                ok = false;
                parts.push(why);
            }
        }
    }
    Answer { reply: addressed(&parts.join(" "), cfg.address()), ok }
}

/// What a model may write into `system_control`. Every line is tried in a test.
pub const MODEL_HELP: &str = "'volume 40', 'mute', 'brightness 70', 'pause music', 'next song', 'turn on night light', \
'turn on do not disturb', 'focus for 25 minutes', 'performance mode on', 'turn on bluetooth', 'lock screen', 'open browser', \
'status report', 'take screenshot', 'weather in Cairo', 'remind me in 10 minutes to call home', 'list reminders', 'cancel reminders'";

/// The same for a request that an AI model wrote, which may not do everything
pub fn carry_out_for_model(command: &str, apps: &[AppEntry]) -> Answer {
    match understand(command, apps) {
        Some(all) if all.iter().all(Intent::allowed_for_models) => carry_out(&all),
        Some(_) => Answer { reply: "Only the person can do that, by saying it or in the start menu.".into(), ok: false },
        None => Answer { reply: format!("Not understood. Known: {MODEL_HELP}"), ok: false },
    }
}

/// "Volume at 40 percent." becomes "Volume at 40 percent, sir."
pub fn addressed(reply: &str, name: &str) -> String {
    let name = name.trim();
    if name.is_empty() || reply.to_lowercase().contains(&name.to_lowercase()) {
        return reply.to_string();
    }
    // At the end of the first sentence, but not inside "3.5"
    let end = reply.char_indices().find(|(i, c)| {
        matches!(c, '.' | '?' | '!') && reply[i + c.len_utf8()..].chars().next().is_none_or(char::is_whitespace)
    });
    match end {
        Some((i, _)) => format!("{}, {name}{}", &reply[..i], &reply[i..]),
        // A list or a path: nothing to hang a name on
        None => reply.to_string(),
    }
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("I cannot do that here: {} is not installed.", program.rsplit('/').next().unwrap_or(program))
        } else {
            format!("I could not start {program}: {e}.")
        }
    })?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    let why = String::from_utf8_lossy(&out.stderr);
    let why = why.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no reason was given").trim_end_matches('.');
    Err(format!("That did not work: {why}."))
}

/// Starts a program that stays open
fn start(program: &str, args: &[String]) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "I could not open it: it does not seem to be installed.".to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn act(intent: &Intent, cfg: &mut JarvisConfig) -> Result<String, String> {
    const SINK: &str = "@DEFAULT_AUDIO_SINK@";
    Ok(match intent {
        Intent::Volume(level) => {
            run("wpctl", &["set-mute", SINK, "0"])?;
            // More than 100 % distorts, so a voice request stops there
            match level {
                Level::To(n) => run("wpctl", &["set-volume", "-l", "1.0", SINK, &format!("{n}%")])?,
                Level::By(n) if *n < 0 => run("wpctl", &["set-volume", SINK, &format!("{}%-", n.unsigned_abs())])?,
                Level::By(n) => run("wpctl", &["set-volume", "-l", "1.0", SINK, &format!("{n}%+")])?,
            };
            let now = run("wpctl", &["get-volume", SINK])?;
            match now.split_whitespace().nth(1).and_then(|v| v.parse::<f32>().ok()) {
                Some(v) => format!("Volume at {} percent.", (v * 100.0).round()),
                None => "Volume changed.".into(),
            }
        }
        Intent::Mute(on) => {
            run("wpctl", &["set-mute", SINK, if *on { "1" } else { "0" }])?;
            if *on { "Sound is off." } else { "Sound is back on." }.into()
        }
        Intent::Brightness(level) => {
            let has_light = std::fs::read_dir("/sys/class/backlight").is_ok_and(|mut d| d.next().is_some());
            if !has_light {
                return Err("I cannot reach the brightness of this screen. Its own buttons will have to do.".into());
            }
            let tool = "/usr/local/bin/vetra-brightness";
            match level {
                Level::To(n) => run(tool, &["set", &(*n).max(5).to_string()])?,
                Level::By(n) => run(tool, &[if *n < 0 { "down" } else { "up" }, &n.unsigned_abs().to_string()])?,
            };
            match run(tool, &["get"]).ok().and_then(|v| v.parse::<u32>().ok()) {
                Some(v) => format!("Brightness at {v} percent."),
                None => "Brightness changed.".into(),
            }
        }
        Intent::Media(action) => {
            run("playerctl", &[action]).map_err(|e| if e.contains("No player") { "Nothing is playing.".to_string() } else { e })?;
            match *action {
                "pause" => "Paused.",
                "play" => "Playing.",
                "next" => "Next one.",
                _ => "Going back one.",
            }
            .into()
        }
        Intent::NowPlaying => match controls::read_now_playing() {
            Some(n) if n.artist.is_empty() => format!("This is {}.", n.title),
            Some(n) => format!("This is {} by {}.", n.title, n.artist),
            None => "Nothing is playing.".into(),
        },
        Intent::NightLight(on) => {
            let running = run("pgrep", &["-x", "wlsunset"]).is_ok();
            if running != *on {
                controls::toggle_night_light();
            }
            if *on { "Night light is on." } else { "Night light is off." }.into()
        }
        Intent::DoNotDisturb(on) => {
            run("makoctl", &["mode", if *on { "-a" } else { "-r" }, "dnd"])?;
            if *on { "I will hold your notifications." } else { "Notifications are back." }.into()
        }
        Intent::Focus(Some(minutes)) => {
            run("/usr/local/bin/koda-focus", &["start", &minutes.to_string()])?;
            format!("Focus time for {}. I will keep notifications away.", spoken_span(minutes * 60))
        }
        Intent::Focus(None) => {
            run("/usr/local/bin/koda-focus", &["stop"])?;
            "Focus time is over.".into()
        }
        Intent::PowerMode(mode) => {
            run("powerprofilesctl", &["set", mode])?;
            match *mode {
                "performance" => "Full power it is.",
                "power-saver" => "Saving power from now on.",
                _ => "Power is balanced again.",
            }
            .into()
        }
        Intent::Wifi(on) => {
            run("nmcli", &["radio", "wifi", if *on { "on" } else { "off" }])?;
            if *on { "Wi-Fi is on." } else { "Wi-Fi is off. I can still do everything that needs no network." }.into()
        }
        Intent::Bluetooth(on) => {
            run("bluetoothctl", &["power", if *on { "on" } else { "off" }])?;
            if *on { "Bluetooth is on." } else { "Bluetooth is off." }.into()
        }
        Intent::Lock => {
            start("/usr/local/bin/koda-lock", &[])?;
            "Locking the screen.".into()
        }
        Intent::ScreenOff => {
            run("/usr/local/bin/vetra-power", &["screen-off"])?;
            "Screen off. Any key brings it back.".into()
        }
        Intent::Suspend => {
            run("/usr/local/bin/vetra-power", &["suspend"])?;
            "Welcome back.".into()
        }
        Intent::Power(_) => return Err("For that I need a press on the screen, not only a voice.".into()),
        Intent::LookAtScreen(_) => return Err("I can only look at the screen from the Jarvis window.".into()),
        Intent::OpenApp(name, program, args) => {
            start(program, args)?;
            format!("Opening {name}.")
        }
        Intent::OpenSite(url) => {
            crate::ports::open_url(url)?;
            format!("Opening {}.", url.trim_start_matches("https://").trim_start_matches("www."))
        }
        Intent::SearchWeb(what) => {
            crate::ports::open_url(&format!("https://duckduckgo.com/?q={}", url_words(what)))?;
            format!("Here is what the web says about {what}.")
        }
        Intent::FindFile(name) => {
            let found = controls::search_user_files(name);
            match found.as_slice() {
                [] => format!("I found no file with {name} in its name. I looked in Projects, Documents, Downloads and Desktop."),
                [one] => format!("Found it: {}", one.display()),
                many => format!(
                    "I found {} files.\n{}",
                    many.len(),
                    many.iter().take(6).map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n")
                ),
            }
        }
        Intent::Screenshot => {
            let folder = dirs::home_dir().ok_or("I do not know where your pictures are.")?.join("Pictures/Screenshots");
            std::fs::create_dir_all(&folder).map_err(|e| format!("I could not save it: {e}."))?;
            let file = folder.join(format!("screen-{}.png", Local::now().format("%Y%m%d-%H%M%S")));
            run("grim", &[&file.to_string_lossy()])?;
            "Saved. It is in Pictures, under Screenshots.".into()
        }
        Intent::Status => status_words(&Condition::read()),
        Intent::Battery => battery_words(controls::read_battery_status()),
        Intent::Storage => match free_space() {
            Some((free, total)) => format!("{free} of {total} gigabytes are free."),
            None => return Err("I could not read the disk.".into()),
        },
        Intent::Time => format!("It is {}.", spoken_time(Local::now().time())),
        Intent::Date => format!("Today is {}.", Local::now().format("%A, %-d %B %Y")),
        Intent::Briefing => briefing(cfg),
        Intent::Weather(city) => {
            let home = cfg.city().to_string();
            match city.clone().or_else(|| (!home.is_empty()).then_some(home)) {
                Some(city) => weather_in(&city)?,
                None => "For which city? You can say: weather in Cairo. Or tell me once: my city is Cairo.".into(),
            }
        }
        Intent::HomeCity(city) => {
            cfg.set_city(city);
            crate::jarvis::save_jarvis_config(cfg).map_err(|e| format!("I could not save that: {e}."))?;
            format!("Noted. Your city is {city}.")
        }
        Intent::CallMe(name) => {
            cfg.set_address(name);
            crate::jarvis::save_jarvis_config(cfg).map_err(|e| format!("I could not save that: {e}."))?;
            "Very well.".into()
        }
        Intent::Remember(fact) => {
            let lower = fact.to_lowercase();
            let about_me = ["my name", "i am ", "i'm ", "i live", "i work", "my birthday", "my wife", "my husband", "my son", "my daughter"].iter().any(|s| lower.starts_with(s));
            let (kind, title) = match () {
                _ if about_me => ("Profile", "User Profile"),
                _ if lower.contains("prefer") => ("Preferences", "Preferences"),
                _ => ("Knowledge", crate::lookback::THINGS),
            };
            crate::memory::remember(kind, title, fact, &["jarvis".into()]).map_err(|e| format!("I could not write that down: {e}."))?;
            // The conversation starts from what is in memory
            crate::talk::start_over();
            "I will remember that.".into()
        }
        Intent::Forget(what) => {
            let gone = crate::lookback::forget(what)?;
            crate::talk::start_over();
            if gone.lines == 1 { "It is forgotten.".into() } else { format!("Forgotten. I removed {} notes about that.", gone.lines) }
        }
        Intent::Remind(when, what) => remind(when, what)?,
        Intent::Reminders => reminders_words(&pending_reminders(), Local::now().timestamp()),
        Intent::CancelReminders => {
            let n = pending_reminders().len();
            if n == 0 {
                return Ok("There is nothing to cancel.".into());
            }
            run("systemctl", &["--user", "stop", "vetra-reminder-*.timer"])?;
            kept_reminders().iter().for_each(|(id, ..)| reminder_done(id));
            if n == 1 { "Cancelled.".into() } else { format!("All {n} cancelled.") }
        }
        Intent::Abilities => "I open programs and websites, set volume, brightness and music, keep reminders, tell you the weather, \
             check the computer, find files and look at your screen. Anything else you can simply ask, or have me build."
            .into(),
        Intent::WhoAreYou => "I am Jarvis. I look after this computer, and after you as far as I can.".into(),
        Intent::AreYouThere => "Always.".into(),
        Intent::Thanks => "My pleasure.".into(),
        Intent::Quiet => "Of course.".into(),
    })
}

/// Ends the session. Only for the button that the person presses.
pub fn end_session(action: PowerAction) -> Result<(), String> {
    match action {
        PowerAction::ShutDown => run("systemctl", &["poweroff"]),
        PowerAction::Restart => run("systemctl", &["reboot"]),
        PowerAction::LogOut => run("/usr/local/bin/vetra-power", &["logout"]),
    }
    .map(|_| ())
}

fn url_words(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

// ─── The computer ───

/// How the computer is doing
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Condition {
    pub processor: f32,
    /// Share of the memory in use, in percent
    pub memory: f32,
    pub free_gb: Option<(u64, u64)>,
    pub battery: Option<(u8, bool)>,
    pub graphics_c: Option<u32>,
    pub network: bool,
    pub updates: bool,
}

impl Condition {
    pub fn read() -> Self {
        let mut watch = Watch::default();
        // The load is the difference between two looks
        std::thread::sleep(std::time::Duration::from_millis(350));
        let mut now = watch.look();
        now.graphics_c = crate::telemetry::TelemetryMonitor::new().sample().gpu.map(|g| g.temp_c);
        now.updates = crate::updater::load_cached_update_status().is_some_and(|u| u.has_any_update());
        now
    }

    /// What deserves a word, the most urgent first
    pub fn concerns(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some((p, false)) = self.battery {
            if p <= 15 {
                out.push(format!("the battery is down to {p} percent"));
            }
        }
        if let Some(c) = self.graphics_c.filter(|c| *c >= 87) {
            out.push(format!("the graphics card is at {c} degrees"));
        }
        if let Some((free, total)) = self.free_gb.filter(|(f, t)| *f < 5 || f * 20 < *t) {
            out.push(format!("only {free} of {total} gigabytes are free"));
        }
        if self.memory >= 92.0 {
            out.push(format!("memory is {:.0} percent full", self.memory));
        }
        out
    }
}

/// Cheap to look at again and again, for the numbers next to the hologram
pub struct Watch {
    sys: sysinfo::System,
}

impl Default for Watch {
    fn default() -> Self {
        let mut sys = sysinfo::System::new();
        sys.refresh_cpu_usage();
        Self { sys }
    }
}

impl Watch {
    pub fn look(&mut self) -> Condition {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        let total = self.sys.total_memory().max(1) as f32;
        Condition {
            processor: self.sys.global_cpu_usage(),
            memory: self.sys.used_memory() as f32 / total * 100.0,
            free_gb: free_space(),
            battery: controls::read_battery_status().map(|b| (b.percent, b.charging)),
            network: has_network(),
            ..Default::default()
        }
    }
}

/// A cable or Wi-Fi is connected, read without starting a program
fn has_network() -> bool {
    std::fs::read_dir("/sys/class/net").into_iter().flatten().flatten().any(|e| {
        // Only real devices have this: not `lo`, containers or tunnels
        e.path().join("device").exists() && std::fs::read_to_string(e.path().join("operstate")).is_ok_and(|s| s.trim() == "up")
    })
}

/// Free and total space of the disk with the home folder, in GB
fn free_space() -> Option<(u64, u64)> {
    let home = dirs::home_dir()?;
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let disk = disks.iter().filter(|d| home.starts_with(d.mount_point())).max_by_key(|d| d.mount_point().as_os_str().len())?;
    Some((disk.available_space() / 1_000_000_000, disk.total_space() / 1_000_000_000))
}

fn status_words(c: &Condition) -> String {
    let concerns = c.concerns();
    let mut out = if concerns.is_empty() {
        "All systems are running normally.".to_string()
    } else {
        format!("One thing first: {}.", concerns.join(", and "))
    };
    out += &format!(" The processor is at {:.0} percent and memory at {:.0}.", c.processor, c.memory);
    if let Some(t) = c.graphics_c.filter(|t| *t > 0 && *t < 87) {
        out += &format!(" The graphics card is at {t} degrees.");
    }
    if let Some((p, charging)) = c.battery.filter(|(p, charging)| *charging || *p > 15) {
        out += &format!(" The battery is at {p} percent{}.", if charging { " and charging" } else { "" });
    }
    if let Some((free, total)) = c.free_gb.filter(|(f, t)| *f >= 5 && f * 20 >= *t) {
        out += &format!(" {free} of {total} gigabytes are free.");
    }
    if !c.network {
        out += " There is no network connection.";
    }
    if c.updates {
        out += " Updates are waiting.";
    }
    out
}

fn battery_words(b: Option<controls::BatteryInfo>) -> String {
    match b {
        Some(b) if b.charging => format!("The battery is at {} percent and charging.", b.percent),
        Some(b) if b.percent <= 15 => format!("Only {} percent. I would connect the charger.", b.percent),
        Some(b) => format!("The battery is at {} percent.", b.percent),
        None => "This computer has no battery.".into(),
    }
}

fn briefing(cfg: &JarvisConfig) -> String {
    let now = Local::now();
    let mut out = format!("{}. It is {} on {}.", greeting(now.hour()), spoken_time(now.time()), now.format("%A, %-d %B"));
    if !cfg.city().is_empty() {
        // Without a network the rest is still worth hearing
        if let Ok(w) = weather_in(cfg.city()) {
            out += &format!(" {w}");
        }
    }
    let list = pending_reminders();
    if !list.is_empty() {
        out += &format!(" {}", reminders_words(&list, now.timestamp()));
    }
    out + " " + &status_words(&Condition::read())
}

pub fn greeting(hour: u32) -> &'static str {
    match hour {
        4..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

fn spoken_time(t: NaiveTime) -> String {
    t.format("%-I:%M %p").to_string()
}

fn spoken_span(seconds: u32) -> String {
    let part = |n: u32, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let mut out = Vec::new();
    if h > 0 {
        out.push(part(h, "hour"));
    }
    if m > 0 {
        out.push(part(m, "minute"));
    }
    // Nobody needs the seconds of an hour
    if s > 0 && h == 0 {
        out.push(part(s, "second"));
    }
    if out.is_empty() { "a moment".into() } else { out.join(" and ") }
}

// ─── Reminders ───
//
// systemd keeps the time, so a reminder comes also when the Jarvis window is closed. Its timers are gone
// after a restart of the computer, so each reminder is also a small file, and they are set again at login.

fn reminders_dir() -> std::path::PathBuf {
    crate::vibe_home().join("reminders")
}

/// `1798732800-123`: the moment it is due, and a number of its own
fn moment_of(id: &str) -> Option<i64> {
    let (at, rest) = id.split_once('-')?;
    rest.bytes().all(|b| b.is_ascii_digit()).then(|| at.parse().ok())?
}

/// Every reminder that has not been delivered: `(id, moment, text)`, the next one first
fn kept_reminders() -> Vec<(String, i64, String)> {
    let mut all: Vec<_> = std::fs::read_dir(reminders_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let id = f.file_name().to_str()?.to_string();
            Some((id.clone(), moment_of(&id)?, std::fs::read_to_string(f.path()).ok()?))
        })
        .collect();
    all.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
    all
}

/// The reminder was delivered.
pub fn reminder_done(id: &str) {
    if moment_of(id).is_some() {
        let _ = std::fs::remove_file(reminders_dir().join(id));
    }
}

/// After login: sets the timers again. Returns what Jarvis says about reminders that were due while the
/// computer was off.
pub fn restore_reminders() -> Option<String> {
    let running = run("systemctl", &["--user", "list-units", "--no-legend", "--plain", "--full", "vetra-reminder-*.timer"]).unwrap_or_default();
    restore(Local::now().naive_local(), |id| running.contains(&format!("vetra-reminder-{id}.timer")), set_timer)
}

fn restore(now: NaiveDateTime, runs: impl Fn(&str) -> bool, set: impl Fn(&str, NaiveDateTime, &str) -> Result<(), String>) -> Option<String> {
    let mut missed = Vec::new();
    for (id, at, text) in kept_reminders() {
        let Some(at) = chrono::DateTime::from_timestamp(at, 0).map(|t| t.with_timezone(&Local).naive_local()) else { continue };
        if at > now {
            if !runs(&id) {
                if let Err(e) = set(&id, at, &text) {
                    crate::diagnostics::log_warn("jarvis-reminder", "NOT_SET_AGAIN", &e, "");
                }
            }
            continue;
        }
        reminder_done(&id);
        // A timer for the eggs of last week helps nobody
        if !text.starts_with("The timer for") || now - at < Span::hours(3) {
            let day = if at.date() == now.date() { String::new() } else { format!(" on {}", at.format("%A")) };
            missed.push(format!("{}, at {}{day}", text.trim_end_matches('.'), spoken_time(at.time())));
        }
    }
    match missed.as_slice() {
        [] => None,
        [one] => Some(format!("While the computer was off, one reminder was due: {one}.")),
        many => Some(format!("While the computer was off, {} reminders were due: {}.", many.len(), many.join("; "))),
    }
}

fn set_timer(id: &str, at: NaiveDateTime, text: &str) -> Result<(), String> {
    run(
        "systemd-run",
        &[
            "--user",
            "--collect",
            "--quiet",
            // Otherwise a dollar sign in the text could be read as a variable
            "--expand-environment=no",
            &format!("--unit=vetra-reminder-{id}"),
            &format!("--description={text}"),
            &format!("--on-calendar={}", at.format("%Y-%m-%d %H:%M:%S")),
            "--timer-property=AccuracySec=1s",
            "/usr/local/bin/vetra-jarvis-hud",
            "--remind",
            text,
            "--id",
            id,
        ],
    )
    .map(|_| ())
}

/// The next moment the clock shows this time. Without "am" or "pm" the nearer of the two.
fn next_moment(when: &When, now: NaiveDateTime) -> NaiveDateTime {
    match when {
        When::In(s) => now + Span::seconds(i64::from(*s)),
        When::At(h, m, clear) => {
            let hours = if *clear { vec![*h] } else { vec![h % 12, h % 12 + 12] };
            hours
                .into_iter()
                .filter_map(|h| {
                    let t = NaiveTime::from_hms_opt(h, *m, 0)?;
                    let today = now.date().and_time(t);
                    Some(if today > now { today } else { today + Span::days(1) })
                })
                .min()
                .unwrap_or(now)
        }
    }
}

fn remind(when: &When, what: &str) -> Result<String, String> {
    let now = Local::now();
    let at = next_moment(when, now.naive_local());
    // systemd gives these characters a meaning of their own
    let what: String = what.chars().filter(|c| !matches!(c, '%' | '$' | '\\' | '"') && !c.is_control()).take(160).collect();
    let text = match when {
        _ if !what.trim().is_empty() => what.trim().to_string(),
        When::In(s) => format!("The timer for {} is over", spoken_span(*s)),
        When::At(..) => "It is time".into(),
    };
    let seconds = (at - now.naive_local()).num_seconds().max(1);
    // A second one for the same moment needs a name of its own
    let id = format!("{}-{}", now.timestamp() + seconds, now.timestamp_subsec_millis());
    std::fs::create_dir_all(reminders_dir()).map_err(|e| format!("I could not write that down: {e}."))?;
    crate::harness::write_secret_file(&reminders_dir().join(&id), &text)?;
    if let Err(e) = set_timer(&id, at, &text) {
        reminder_done(&id);
        return Err(e);
    }
    Ok(match when {
        When::In(s) => format!("Very well. I will tell you in {}.", spoken_span(*s)),
        When::At(..) => {
            let day = if at.date().day() == now.day() { "" } else { " tomorrow" };
            format!("Very well. I will tell you at {}{day}.", spoken_time(at.time()))
        }
    })
}

/// Moment and text of every reminder that is still to come
fn pending_reminders() -> Vec<(i64, String)> {
    let now = Local::now().timestamp();
    kept_reminders().into_iter().filter(|(_, at, _)| *at >= now).map(|(_, at, text)| (at, text)).collect()
}

fn reminders_words(list: &[(i64, String)], now: i64) -> String {
    let one = |(at, what): &(i64, String)| {
        let left = spoken_span((at - now).clamp(0, i64::from(u32::MAX)) as u32);
        // A timer has no text of its own
        if what.starts_with("The timer for") { format!("a timer with {left} left") } else { format!("{what}, in {left}") }
    };
    match list {
        [] => "You have no reminders.".into(),
        [r] => format!("One reminder: {}.", one(r)),
        many => format!("{} reminders: {}.", many.len(), many.iter().take(4).map(one).collect::<Vec<_>>().join("; ")),
    }
}

// ─── Weather ───
//
// Open-Meteo needs no account. It is asked only on request, and gets the name of the city, nothing else.

fn weather_in(city: &str) -> Result<String, String> {
    let ask = |url: &str, query: &[String]| -> Result<serde_json::Value, String> {
        let mut args = vec!["-fsS", "--max-time", "8", "--proto", "=https", "-G"];
        for q in query {
            args.extend(["--data-urlencode", q.as_str()]);
        }
        args.push(url);
        let raw = run("curl", &args).map_err(|_| "I cannot reach the weather service right now.".to_string())?;
        serde_json::from_str(&raw).map_err(|_| "The weather service gave an answer I do not understand.".to_string())
    };
    let places = ask(
        "https://geocoding-api.open-meteo.com/v1/search",
        &[format!("name={city}"), "count=1".into(), "language=en".into(), "format=json".into()],
    )?;
    let place = &places["results"][0];
    let (Some(lat), Some(lon)) = (place["latitude"].as_f64(), place["longitude"].as_f64()) else {
        return Err(format!("I do not know a city called {city}."));
    };
    let weather = ask(
        "https://api.open-meteo.com/v1/forecast",
        &[
            format!("latitude={lat}"),
            format!("longitude={lon}"),
            "current=temperature_2m,weather_code,wind_speed_10m".into(),
            "daily=temperature_2m_max,temperature_2m_min".into(),
            "timezone=auto".into(),
            "forecast_days=1".into(),
        ],
    )?;
    weather_words(place["name"].as_str().unwrap_or(city), &weather).ok_or_else(|| "The weather service gave no temperature.".into())
}

fn weather_words(city: &str, w: &serde_json::Value) -> Option<String> {
    let now = &w["current"];
    let sky = match now["weather_code"].as_u64()? {
        0 => "clear skies",
        1 | 2 => "a few clouds",
        3 => "an overcast sky",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 | 80..=82 => "rain",
        71..=77 | 85 | 86 => "snow",
        95..=99 => "thunderstorms",
        _ => "mixed weather",
    };
    let mut out = format!("In {city} it is {:.0} degrees with {sky}.", now["temperature_2m"].as_f64()?);
    if let (Some(max), Some(min)) = (w["daily"]["temperature_2m_max"][0].as_f64(), w["daily"]["temperature_2m_min"][0].as_f64()) {
        out += &format!(" Today between {min:.0} and {max:.0}.");
    }
    if now["wind_speed_10m"].as_f64().is_some_and(|v| v >= 40.0) {
        out += " It is windy.";
    }
    Some(out.replace("-0 ", "0 "))
}

/// The text that is on the screen now. The picture itself is deleted at once.
pub fn read_screen() -> Result<String, String> {
    let file = crate::runtime::runtime_path("jarvis-screen.png");
    let path = file.to_string_lossy().to_string();
    let text = run("grim", &[&path]).and_then(|_| run("tesseract", &[&path, "stdout", "--psm", "11"]));
    let _ = std::fs::remove_file(&file);
    let text = text?;
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| l.chars().filter(|c| c.is_alphanumeric()).count() > 1).collect();
    if lines.is_empty() {
        return Err("I see no text on the screen.".into());
    }
    Ok(lines.join("\n").chars().take(6000).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{default_apps, AppKind};

    fn apps() -> Vec<AppEntry> {
        let mut all = default_apps();
        for name in ["LibreOffice Writer", "LibreOffice Calc", "GIMP", "VLC media player"] {
            all.push(AppEntry {
                id: name.into(),
                name: name.into(),
                subtitle: String::new(),
                command: name.to_lowercase(),
                args: vec![],
                icon_badge: String::new(),
                kind: AppKind::System,
                pinned: false,
            });
        }
        all
    }

    fn one(said: &str) -> Option<Intent> {
        understand(said, &apps()).map(|mut v| {
            assert_eq!(v.len(), 1, "{said}: {v:?}");
            v.remove(0)
        })
    }

    #[test]
    fn requests_are_understood_as_people_say_them() {
        use Intent::*;
        for (said, want) in [
            ("Set the volume to 40%.", Volume(Level::To(40))),
            ("Jarvis, could you please set the volume to forty-five percent?", Volume(Level::To(45))),
            ("volume at one hundred", Volume(Level::To(100))),
            ("Turn the volume up.", Volume(Level::By(10))),
            ("turn it down a bit", Volume(Level::By(-5))),
            ("Turn the volume down by twenty", Volume(Level::By(-20))),
            ("turn the volume down to 20", Volume(Level::To(20))),
            ("Mute.", Mute(true)),
            ("Set brightness to half", Brightness(Level::To(50))),
            ("Make the screen brighter", Brightness(Level::By(10))),
            ("Pause the music", Media("pause")),
            ("Next song, please.", Media("next")),
            ("What's playing?", NowPlaying),
            ("Turn on the night light", NightLight(true)),
            ("Turn off notifications", DoNotDisturb(true)),
            ("do not disturb off", DoNotDisturb(false)),
            ("Focus for 45 minutes", Focus(Some(45))),
            ("switch to performance mode", PowerMode("performance")),
            ("turn the wifi off", Wifi(false)),
            ("Lock the screen.", Lock),
            ("Shut down the computer", Power(PowerAction::ShutDown)),
            ("Status report.", Status),
            ("Run a systems check", Status),
            ("What time is it?", Time),
            ("What's the date today?", Date),
            ("Good morning, Jarvis.", Briefing),
            ("How much battery is left?", Battery),
            ("Take a screenshot", Screenshot),
            ("What's on my screen?", LookAtScreen("What's on my screen?".into())),
            ("Explain the error on the screen", LookAtScreen("Explain the error on the screen".into())),
            ("Search the web for cheap flights", SearchWeb("cheap flights".into())),
            ("Go to youtube", OpenSite("https://www.youtube.com".into())),
            ("open example.com", OpenSite("https://example.com".into())),
            ("Find the file invoice december", FindFile("invoice december".into())),
            ("What's the weather like in New York today?", Weather(Some("New York".into()))),
            ("How's the weather?", Weather(None)),
            ("My city is Cairo", HomeCity("Cairo".into())),
            ("Call me sir", CallMe("sir".into())),
            ("Set a timer for 5 minutes", Remind(When::In(300), String::new())),
            ("set a ten minute timer", Remind(When::In(600), String::new())),
            ("Set a timer for one hour and thirty minutes", Remind(When::In(5400), String::new())),
            ("set a timer for an hour and a half", Remind(When::In(5400), String::new())),
            ("timer for half an hour", Remind(When::In(1800), String::new())),
            ("Remind me in 20 minutes to check the oven", Remind(When::In(1200), "check the oven".into())),
            ("Remind me to call mum at 5 p.m.", Remind(When::At(17, 0, true), "call mum".into())),
            ("remind me to look at the plan in the kitchen at 17:30", Remind(When::At(17, 30, true), "look at the plan in the kitchen".into())),
            ("Wake me up at 7", Remind(When::At(7, 0, false), "Time to wake up".into())),
            ("cancel all reminders", CancelReminders),
            ("Thank you.", Thanks),
            ("Are you there?", AreYouThere),
        ] {
            assert_eq!(one(said), Some(want), "{said}");
        }
    }

    #[test]
    fn everything_else_goes_to_the_model() {
        for said in [
            "build a volume slider app",
            "Write a script that shuts down the computer",
            "how do I turn off notifications in Slack",
            "why is the volume so low in this song",
            "What time is it in Tokyo?",
            "restart the server",
            "start the dev server",
            "open the file notes.txt",
            "open notes.txt",
            "open localhost:8080",
            "Call me back later",
            "set the volume to 400",
            "delete all files on my desktop",
            "What is the weather like on Mars and why",
            "make a page that shows text on screen",
            "stop the server on port 3000",
            "remind me what we talked about",
            "explain how brightness works",
            "continue",
            "yes",
            "",
            "shut down the computer and restart it",
            "open libreoffice",
            "lock the door and write a poem",
        ] {
            assert_eq!(understand(said, &apps()), None, "{said}");
        }
    }

    #[test]
    fn several_requests_in_one_sentence() {
        let all = understand("Turn on the night light, set the volume to 20 and open the browser", &apps()).unwrap();
        assert_eq!(all[..2], [Intent::NightLight(true), Intent::Volume(Level::To(20))]);
        assert!(matches!(&all[2], Intent::OpenApp(name, ..) if name == "Browser"), "{all:?}");
    }

    #[test]
    fn programs_are_found_by_the_names_people_use() {
        let all = apps();
        let found = |n: &str| find_app(n, &all).map(|a| a.name.as_str());
        for (said, want) in [
            ("browser", "Browser"), ("chrome", "Browser"), ("vs code", "VS Code"), ("visual studio code", "VS Code"), ("file manager", "Files"),
            ("writer", "LibreOffice Writer"), ("vlc", "VLC media player"), ("gimp", "GIMP"), ("task manager", "Task manager"),
        ] {
            assert_eq!(found(said), Some(want), "{said}");
        }
        // Two programs have it, or none
        for said in ["libreoffice", "fil", "photoshop", "it", "/bin/sh"] {
            assert_eq!(found(said), None, "{said}");
        }
    }

    #[test]
    fn a_model_cannot_end_the_session_or_see_the_screen() {
        for said in ["shut down", "restart", "log out", "suspend", "what is on my screen", "call me boss", "turn off wifi"] {
            assert!(!one(said).unwrap().allowed_for_models(), "{said}");
        }
        assert!(one("volume 30").unwrap().allowed_for_models());
        assert!(!carry_out(&[Intent::Power(PowerAction::ShutDown)]).ok);
    }

    #[test]
    fn the_form_of_address_goes_where_it_is_spoken() {
        assert_eq!(addressed("Volume at 40 percent.", "sir"), "Volume at 40 percent, sir.");
        assert_eq!(addressed("It is 3.5 degrees. Cold.", "boss"), "It is 3.5 degrees, boss. Cold.");
        assert_eq!(addressed("Paused.", ""), "Paused.");
        assert_eq!(addressed("Found it: /home/x/a.txt", "sir"), "Found it: /home/x/a.txt");
    }

    #[test]
    fn a_clock_time_is_the_next_one() {
        let now = NaiveDateTime::parse_from_str("2026-12-31 18:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
        let at = |w: When| next_moment(&w, now).format("%d %H:%M").to_string();
        assert_eq!(at(When::At(7, 0, false)), "31 19:00");
        assert_eq!(at(When::At(5, 0, false)), "01 05:00");
        assert_eq!(at(When::At(17, 0, true)), "01 17:00");
        assert_eq!(at(When::At(12, 0, false)), "01 00:00");
        assert_eq!(at(When::In(90)), "31 18:01");
    }

    #[test]
    fn reminders_are_read_back() {
        let list = [(1000060, "The timer for 5 minutes is over".to_string()), (1000600, "call mum".to_string())];
        assert_eq!(reminders_words(&list, 1000000), "2 reminders: a timer with 1 minute left; call mum, in 10 minutes.");
        assert_eq!(reminders_words(&[], 0), "You have no reminders.");
    }

    #[test]
    fn reminders_survive_a_restart() {
        std::fs::create_dir_all(reminders_dir()).unwrap();
        let now = Local::now().naive_local().date().and_hms_opt(15, 0, 0).unwrap();
        let put = |ago: Span, n: u32, text: &str| {
            let id = format!("{}-{n}", (now - ago).and_local_timezone(Local).unwrap().timestamp());
            std::fs::write(reminders_dir().join(&id), text).unwrap();
            id
        };
        let future = put(-Span::hours(2), 1, "call mum");
        let runs_already = put(-Span::hours(3), 2, "water the plants");
        put(Span::hours(4), 3, "send the invoice");
        put(Span::days(2), 4, "The timer for 5 minutes is over");
        std::fs::write(reminders_dir().join("notes.txt"), "not a reminder").unwrap();

        let set = std::cell::RefCell::new(Vec::new());
        let missed = restore(now, |id| id == runs_already, |id, at, text| {
            set.borrow_mut().push((id.to_string(), at, text.to_string()));
            Ok(())
        });
        assert_eq!(missed.unwrap(), "While the computer was off, one reminder was due: send the invoice, at 11:00 AM.");
        assert_eq!(*set.borrow(), [(future.clone(), now + Span::hours(2), "call mum".to_string())]);
        assert_eq!(kept_reminders().len(), 2);
        // Said once, not after every restart
        assert_eq!(restore(now, |_| true, |_, _, _| Ok(())), None);
        reminder_done("../jarvis.json");
        reminder_done(&future);
        reminder_done(&runs_already);
        assert!(kept_reminders().is_empty());
    }

    #[test]
    fn what_should_be_remembered_keeps_its_words() {
        let is = |s: &str| one(s);
        for (said, want) in [
            ("Remember that my car is parked on Level 3.", Some(Intent::Remember("my car is parked on Level 3".into()))),
            ("Jarvis, please don't forget that Sara likes tulips", Some(Intent::Remember("Sara likes tulips".into()))),
            ("Remember my locker number is 12", Some(Intent::Remember("my locker number is 12".into()))),
            ("My name is Omar.", Some(Intent::Remember("My name is Omar".into()))),
            ("Remember that I prefer short answers", Some(Intent::Remember("I prefer short answers".into()))),
            // The answer to a question of Jarvis
            ("I prefer the dark one", None),
            ("remember that I open at nine and close at six", Some(Intent::Remember("I open at nine and close at six".into()))),
            ("Forget that my car is blue", Some(Intent::Forget("my car is blue".into()))),
            ("forget about the invoice", Some(Intent::Forget("the invoice".into()))),
            ("forget it", Some(Intent::Quiet)),
            ("Remember when we built the website?", None),
            ("Do you remember my name?", None),
        ] {
            assert_eq!(is(said), want, "{said}");
        }
        assert!(!Intent::Forget("x".into()).allowed_for_models() && !Intent::Forget("x".into()).for_the_diary());
    }

    #[test]
    fn the_report_starts_with_what_is_wrong() {
        let fine = Condition { processor: 12.4, memory: 41.0, free_gb: Some((300, 500)), battery: Some((80, true)), network: true, ..Default::default() };
        assert_eq!(
            status_words(&fine),
            "All systems are running normally. The processor is at 12 percent and memory at 41. The battery is at 80 percent and charging. 300 of 500 gigabytes are free."
        );
        let bad = Condition { battery: Some((9, false)), free_gb: Some((3, 500)), ..fine };
        let said = status_words(&bad);
        assert!(said.starts_with("One thing first: the battery is down to 9 percent, and only 3 of 500 gigabytes are free."), "{said}");
        assert_eq!(said.matches("battery").count(), 1);
    }

    #[test]
    fn the_weather_is_put_into_words() {
        let raw = r#"{"current":{"temperature_2m":21.6,"weather_code":2,"wind_speed_10m":8.0},"daily":{"temperature_2m_max":[24.2],"temperature_2m_min":[13.8]}}"#;
        let w = serde_json::from_str(raw).unwrap();
        assert_eq!(weather_words("Cairo", &w).unwrap(), "In Cairo it is 22 degrees with a few clouds. Today between 14 and 24.");
        assert_eq!(weather_words("Cairo", &serde_json::json!({})), None);
        assert_eq!(url_words("c++ & rust"), "c%2B%2B+%26+rust");
    }

    /// Asks the real service: `cargo test -p vibe-core weather_service -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn weather_service() {
        println!("{}", weather_in("Cairo").unwrap());
        assert!(weather_in("Xqzvbnmk").unwrap_err().contains("do not know a city"));
    }
}
