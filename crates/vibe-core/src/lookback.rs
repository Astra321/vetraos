//! What was said and done before: the daily notes in the memory folder, read as a diary.
//!
//! Every answer and every request that Jarvis carried out stands there with its time, so it survives closing
//! the window and restarting the computer, and the person can read and delete it.

use std::collections::BTreeMap;
use std::fs;

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Weekday};

use crate::memory::{list_memories, vault_dir};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub at: NaiveDateTime,
    pub asked: String,
    pub answered: String,
}

/// All entries of one day, in order
fn day(date: NaiveDate) -> Vec<Entry> {
    let file = vault_dir().join("Daily").join(format!("{date}.md"));
    fs::read_to_string(file).unwrap_or_default().lines().filter_map(|l| parse(date, l)).collect()
}

/// `- **14:05** `[Jarvis · model]` **Q:** question → answer`
fn parse(date: NaiveDate, line: &str) -> Option<Entry> {
    let (time, rest) = line.strip_prefix("- **")?.split_once("**")?;
    let time = NaiveTime::parse_from_str(time, "%H:%M").ok()?;
    let (asked, answered) = rest.split_once("**Q:** ")?.1.split_once(" → ")?;
    Some(Entry { at: date.and_time(time), asked: asked.trim().into(), answered: answered.trim().into() })
}

/// The days with notes, newest first
fn days() -> Vec<NaiveDate> {
    let mut all: Vec<NaiveDate> = fs::read_dir(vault_dir().join("Daily"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| f.file_name().to_str()?.strip_suffix(".md")?.parse().ok())
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    all
}

/// The newest entries up to `now`, oldest first
fn latest(most: usize, now: NaiveDateTime) -> Vec<Entry> {
    let mut out = Vec::new();
    for date in days().into_iter().filter(|d| *d <= now.date()).take(30) {
        let mut entries = day(date);
        entries.reverse();
        out.extend(entries);
        if out.len() >= most {
            break;
        }
    }
    out.truncate(most);
    out.reverse();
    out
}

fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    format!("{}…", text.chars().take(most).collect::<String>().trim_end())
}

fn day_name(date: NaiveDate, today: NaiveDate) -> String {
    let full = date.format("%A %-d %B %Y");
    match (today - date).num_days() {
        0 => format!("Today, {full}"),
        1 => format!("Yesterday, {full}"),
        n => format!("{n} days ago, {full}"),
    }
}

/// Entries as text, under the name of their day
fn written(entries: &[Entry], today: NaiveDate, asked: usize, answered: usize) -> String {
    let mut by_day: BTreeMap<NaiveDate, String> = BTreeMap::new();
    for e in entries {
        by_day.entry(e.at.date()).or_default().push_str(&format!(
            "- {} They said: {} | You answered: {}\n",
            e.at.format("%H:%M"),
            cut(&e.asked, asked),
            cut(&e.answered, answered)
        ));
    }
    by_day.into_iter().map(|(d, lines)| format!("{}:\n{lines}", day_name(d, today))).collect()
}

/// A line that `remember` wrote: `- **[2026-12-31 14:05]** text`
fn fact(line: &str) -> Option<(&str, &str)> {
    let (date, text) = line.trim().strip_prefix("- **[")?.split_once("]**")?;
    (!text.trim().is_empty()).then(|| (date, text.trim()))
}

/// What the person wanted to be remembered, as far as `wanted` says: about themselves first, then the newest
fn facts(most_chars: usize, wanted: impl Fn(&str) -> bool) -> String {
    let mut all: Vec<(bool, String, String)> = Vec::new();
    for note in list_memories(None).into_iter().filter(|n| n.category != "Daily") {
        let personal = matches!(note.category.as_str(), "Profile" | "Preferences");
        let about = if personal || note.title == THINGS { String::new() } else { format!("{}: ", note.title) };
        all.extend(note.content.lines().filter_map(fact).map(|(date, text)| (personal, date.to_string(), if text.starts_with(&note.title) { cut(text, 200) } else { format!("{about}{}", cut(text, 200)) })));
    }
    all.sort_by(|a, b| (b.0, &b.1).cmp(&(a.0, &a.1)));
    let mut out = String::new();
    for (_, _, text) in all.into_iter().filter(|(_, _, t)| wanted(t)) {
        if out.len() + text.len() > most_chars {
            break;
        }
        out.push_str(&format!("- {text}\n"));
    }
    out
}

/// The note for facts that belong to no other one
pub(crate) const THINGS: &str = "Things to remember";

/// What Jarvis knows at the start of a conversation: facts about the person and the last things that happened.
pub fn summary(now: NaiveDateTime) -> String {
    const MOST: usize = 2200;
    let mut out = String::new();
    let facts = facts(900, |_| true);
    if !facts.is_empty() {
        out.push_str(&format!("What the person told you to remember, in their own words:\n{facts}\n"));
    }
    let entries = latest(24, now);
    // The last ones are what "go on" or "the other one" refers to, so they are longer
    let (older, last) = entries.split_at(entries.len().saturating_sub(3));
    let recent = written(last, now.date(), 200, 400);
    let mut from = older.len();
    let mut before = String::new();
    while from > 0 {
        let more = written(&older[from - 1..], now.date(), 110, 130);
        if more.len() + recent.len() > MOST {
            break;
        }
        before = more;
        from -= 1;
    }
    if !recent.is_empty() {
        out.push_str(&format!(
            "Your diary of earlier conversations, oldest first. You remember all of this. If something is not in it, say that you do not remember.\n{before}{recent}"
        ));
    }
    out
}

/// The words of a question that say what it is about
fn topic(question: &str) -> Vec<String> {
    const EMPTY: &[&str] = &[
        "the", "and", "for", "with", "that", "this", "from", "have", "what", "when", "where", "your", "about", "into", "please", "jarvis",
        "can", "you", "did", "was", "were", "are", "how", "who", "why", "tell", "yesterday", "today", "last", "week", "time", "morning",
        "evening", "night", "ago", "days", "remember", "said", "told", "talk", "talked", "asked", "ask", "again", "before", "earlier", "there",
        "they", "them", "then", "supposed", "use", "uses", "used", "have", "has", "than", "just", "know", "like", "want", "would", "could", "should", "will", "does", "some", "any", "our", "out",
        "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "forget", "everything", "something", "anything", "is", "it",
    ];
    let mut out: Vec<String> = question
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && !EMPTY.contains(w))
        .map(str::to_string)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The time a question asks about, as `[from, to)`. `None`: it does not ask about the past.
fn period(question: &str, now: NaiveDateTime) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let q = format!(" {} ", question.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let has = |words: &[&str]| words.iter().any(|w| q.contains(&format!(" {w} ")));
    let today = now.date().and_time(NaiveTime::MIN);
    let days = |n: i64| today - Duration::days(n);
    let hours = |n: i64| Duration::hours(n);
    if has(&["امس", "أمس", "امبارح", "إمبارح", "البارحة"]) {
        return Some((days(1), today));
    }
    if has(&["اخر مرة", "آخر مرة"]) {
        return Some((NaiveDateTime::MIN, now));
    }
    // "What is the weather today" is not about the past
    let past = has(&[
        "did", "was", "were", "remember", "said", "told", "talk", "talked", "talking", "asked", "worked", "working", "discuss", "discussed", "happened",
        "had", "done", "left off", "stopped", "made", "built", "opened", "conversation", "conversations",
    ]);
    if !past {
        return None;
    }
    if has(&["day before yesterday"]) {
        return Some((days(2), days(1)));
    }
    if has(&["last night"]) {
        return Some((days(1) + hours(18), today + hours(5)));
    }
    if has(&["yesterday"]) {
        return Some((days(1), today));
    }
    if has(&["this morning"]) {
        return Some((today, today + hours(12)));
    }
    if has(&["this afternoon"]) {
        return Some((today + hours(12), today + hours(18)));
    }
    if has(&["this evening", "tonight"]) {
        return Some((today + hours(17), today + hours(24)));
    }
    if has(&["today", "earlier today"]) {
        return Some((today, now));
    }
    let monday = days(i64::from(now.weekday().num_days_from_monday()));
    if has(&["last week"]) {
        return Some((monday - Duration::days(7), monday));
    }
    if has(&["this week", "past week"]) {
        return Some((days(6), now));
    }
    if has(&["last month", "this month"]) {
        return Some((days(31), now));
    }
    const NUMBERS: [&str; 8] = ["zero", "one", "two", "three", "four", "five", "six", "seven"];
    let words: Vec<&str> = q.split_whitespace().collect();
    for (i, unit) in words.iter().enumerate().skip(1) {
        let size = match *unit {
            "day" | "days" => 1,
            "week" | "weeks" => 7,
            _ => continue,
        };
        let n = match words[i - 1] {
            "a" => Some(1),
            "few" => Some(3),
            w => NUMBERS.iter().position(|x| *x == w).map(|n| n as i64).or_else(|| w.parse().ok()),
        };
        if let (Some(n), Some(&"ago")) = (n.filter(|n| (1..400).contains(n)), words.get(i + 1)) {
            // Nobody counts weeks to the day
            let slack = if size == 7 || words[i - 1] == "few" { 2 } else { 0 };
            return Some((days(n * size + slack), days(n * size - 1 - slack)));
        }
    }
    const DAYS: [(&str, Weekday); 7] = [
        ("monday", Weekday::Mon),
        ("tuesday", Weekday::Tue),
        ("wednesday", Weekday::Wed),
        ("thursday", Weekday::Thu),
        ("friday", Weekday::Fri),
        ("saturday", Weekday::Sat),
        ("sunday", Weekday::Sun),
    ];
    if let Some((_, day)) = DAYS.iter().find(|(name, _)| has(&[name])) {
        let back = (7 + i64::from(now.weekday().num_days_from_monday()) - i64::from(day.num_days_from_monday())) % 7;
        let back = if back == 0 { 7 } else { back };
        return Some((days(back), days(back - 1)));
    }
    has(&["was i", "did i say", "did i tell", "did i ask", "last time", "last session", "earlier", "before", "left off", "we", "restarted", "last", "remember"]).then_some((NaiveDateTime::MIN, now))
}

/// "What did we do yesterday": the diary answers that, not a look at the files
pub(crate) fn is_about_the_past(question: &str) -> bool {
    period(question, chrono::Local::now().naive_local()).is_some()
}

/// How many of the words are in the text, also as the start of a longer word: "invoice", "invoices"
fn hits(words: &[String], text: &str) -> usize {
    let text = text.to_lowercase();
    words.iter().filter(|w| text.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(w.as_str()) || (t.chars().count() >= 4 && w.starts_with(t)))).count()
}

/// Entries of the diary that belong to a question, as text for the model. Empty when there are none.
pub fn about(question: &str, now: NaiveDateTime) -> String {
    const MOST: usize = 10;
    let words = topic(question);
    let asked_for = period(question, now);
    let mut found: Vec<Entry> = Vec::new();
    let mut intro = "From your diary".to_string();
    if let Some((from, to)) = asked_for {
        if from == NaiveDateTime::MIN {
            found = latest(MOST, now);
        } else {
            for date in days().into_iter().filter(|d| *d >= from.date() && *d <= to.date()) {
                found.extend(day(date).into_iter().filter(|e| e.at >= from && e.at < to));
            }
            found.sort_by_key(|e| e.at);
            if found.is_empty() {
                let last = to - Duration::seconds(1);
                let when = if from.date() == last.date() { day_name(from.date(), now.date()) } else { format!("{} to {}", from.format("%-d %B"), last.format("%-d %B")) };
                intro = format!("Your diary has nothing for {when}");
            }
        }
        // A full day: what belongs to the question first, then an even look at the rest
        if found.len() > MOST {
            let mut order: Vec<usize> = (0..found.len()).collect();
            order.sort_by_key(|i| (std::cmp::Reverse(hits(&words, &format!("{} {}", found[*i].asked, found[*i].answered))), i % 3, *i));
            order.truncate(MOST);
            order.sort_unstable();
            found = order.into_iter().map(|i| found[i].clone()).collect();
        }
    }
    // One word in common means nothing: "good evening" was said every day. A small model repeats what it
    // is shown, so without a question about the past two words have to fit
    if found.is_empty() && (words.len() > 1 || asked_for.is_some() && !words.is_empty()) {
        let needed = if asked_for.is_some() { 1 } else { 2 };
        let mut scored: Vec<(usize, Entry)> = days()
            .into_iter()
            .take(120)
            .flat_map(day)
            .map(|e| (hits(&words, &format!("{} {}", e.asked, e.answered)), e))
            .filter(|(n, e)| *n >= needed && e.at <= now)
            .collect();
        scored.sort_by_key(|(n, e)| std::cmp::Reverse((*n, e.at)));
        found = scored.into_iter().take(4).map(|(_, e)| e).collect();
        found.sort_by_key(|e| e.at);
    }
    let needed = if words.len() <= 2 { 1 } else { 2 };
    let told = if words.is_empty() { String::new() } else { facts(500, |t| hits(&words, t) >= needed) };
    let told = if told.is_empty() { told } else { format!("The person told you:\n{told}") };
    told + &match (found.is_empty(), asked_for.is_some()) {
        (true, false) => String::new(),
        (true, true) => format!("{intro}.\n"),
        (false, _) => format!("{intro}:\n{}", written(&found, now.date(), 160, 260)),
    }
}

/// What a request to forget would remove: every fact and every entry of the diary with all of its words
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Forgotten {
    pub lines: usize,
}

/// More than this at once is probably not what was meant
const MOST_FORGOTTEN: usize = 12;

/// Removes what the person wants to be forgotten. `Err`: why nothing was removed.
pub fn forget(what: &str) -> Result<Forgotten, String> {
    let words = topic(what);
    if words.is_empty() {
        return Err("What should I forget? You can say: forget that my car is blue.".into());
    }
    let ours = |line: &str| {
        let is_memory = fact(line).is_some() || line.starts_with("- **") && line.contains("**Q:** ");
        is_memory && hits(&words, line) == words.len()
    };
    let mut change = Vec::new();
    let mut lines = 0;
    for note in list_memories(None) {
        let Ok(old) = fs::read_to_string(&note.full_path) else { continue };
        let n = old.lines().filter(|l| ours(l)).count();
        if n > 0 {
            lines += n;
            let new: String = old.lines().filter(|l| !ours(l)).map(|l| format!("{l}\n")).collect();
            change.push((note.full_path, new));
        }
    }
    if lines == 0 {
        return Err("I have nothing about that in my memory.".into());
    }
    if lines > MOST_FORGOTTEN {
        return Err(format!("That fits {lines} memories. Say it more exactly, or delete them in AI Studio, under Memory."));
    }
    for (path, text) in change {
        crate::harness::write_secret_file(std::path::Path::new(&path), &text)?;
    }
    Ok(Forgotten { lines })
}

/// Whether a text is about what should be forgotten
pub(crate) fn belongs_to(text: &str, what: &str) -> bool {
    let words = topic(what);
    !words.is_empty() && hits(&words, text) == words.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn a_question_about_the_past_is_understood() {
        // A Thursday
        let now = at("2026-12-31 14:00");
        let days = |q: &str| period(q, now).map(|(a, b)| format!("{} {}", a.format("%d.%H"), b.format("%d.%H")));
        for (q, want) in [
            ("What did we do yesterday?", Some("30.00 31.00")),
            ("what did I ask you this morning", Some("31.00 31.12")),
            ("what were we talking about last night", Some("30.18 31.05")),
            ("what did we do on Monday", Some("28.00 29.00")),
            ("what did we do last Thursday", Some("24.00 25.00")),
            ("what did we build three days ago", Some("28.00 29.00")),
            ("what did we talk about last week", Some("21.00 28.00")),
            ("what is the weather today", None),
            ("remind me on Monday", None),
            ("tell me a story", None),
        ] {
            assert_eq!(days(q).as_deref(), want, "{q}");
        }
        for q in ["What were we doing before I restarted?", "Do you remember what we did last time?", "where did we leave off, what were we working on"] {
            assert_eq!(period(q, now).map(|p| p.1), Some(now), "{q}");
        }
    }

    /// Everything is read from the folder each time, so this is also what is known after a restart
    #[test]
    fn what_was_said_is_found_again_and_can_be_forgotten() {
        let now = chrono::Local::now().naive_local() + Duration::minutes(1);
        let yesterday = now.date() - Duration::days(1);
        crate::memory::log_daily_interaction("Jarvis", "How tall is the\nZugspitze?", "2962 metres. → That is high.", "qwen");
        let daily = vault_dir().join("Daily");
        fs::write(
            daily.join(format!("{yesterday}.md")),
            "# Log\n\n- **10:05** `[Jarvis · qwen]` **Q:** build a website for my bakery → The bakery site runs on port 8080.\n- **11:00** `[Jarvis · itself]` **Q:** open firefox → Firefox is open.\n",
        )
        .unwrap();
        crate::memory::remember("Knowledge", THINGS, "my bicycle is turquoise", &[]).unwrap();

        let known = summary(now);
        assert!(known.contains("- my bicycle is turquoise\n"), "{known}");
        assert!(known.contains("Yesterday, ") && known.contains("The bakery site runs on port 8080."), "{known}");
        assert!(known.contains("How tall is the Zugspitze? | You answered: 2962 metres. - That is high."), "{known}");
        assert!(known.find("bakery").unwrap() < known.find("Zugspitze").unwrap() && known.len() < 3600, "{known}");

        let answer = about("What did we do yesterday?", now);
        assert!(answer.contains("bakery") && answer.contains("firefox") && !answer.contains("Zugspitze"), "{answer}");
        assert!(about("Which port has the bakery website?", now).contains("8080"));
        assert_eq!(about("Tell me a joke", now), "");
        assert_eq!(about("How is the website business?", now), "", "one word in common");
        assert!(about("What colour is my bicycle?", now).starts_with("The person told you:\n- my bicycle is turquoise\n"));
        assert!(about("What did we do on the day before yesterday?", now).starts_with("Your diary has nothing for 2 days ago"));

        assert_eq!(forget("that my bicycle is turquoise"), Ok(Forgotten { lines: 1 }));
        assert_eq!(forget("the bakery"), Ok(Forgotten { lines: 1 }));
        assert!(forget("the bakery").is_err() && forget("that").is_err());
        let known = summary(now);
        assert!(!known.contains("bicycle") && !known.contains("bakery") && known.contains("Firefox is open."), "{known}");
        assert!(belongs_to("My bicycle is turquoise.", "that my bicycle is turquoise") && !belongs_to("My bicycle", "that my bicycle is turquoise"));
    }

    #[test]
    fn entries_are_read_as_they_were_written() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let e = parse(day, "- **09:05** `[Jarvis · qwen]` **Q:** What is 2 → 3? → An arrow. → Yes.").unwrap();
        assert_eq!((e.at, e.asked.as_str(), e.answered.as_str()), (at("2026-12-30 09:05"), "What is 2", "3? → An arrow. → Yes."));
        assert!(parse(day, "# Daily Engineering Log").is_none());
    }
}
