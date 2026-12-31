//! How much the cloud models have been used: `~/.vibeos/ai-usage.jsonl`, one line per answer.

use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

use crate::vibe_home;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    #[serde(default)]
    pub input: u64,
    /// Input that the provider had stored and bills at a lower price
    #[serde(default)]
    pub cached: u64,
    /// Input that was stored for later, which costs a little more
    #[serde(default)]
    pub cache_write: u64,
    #[serde(default)]
    pub output: u64,
}

impl Tokens {
    pub fn total(&self) -> u64 {
        self.input + self.cached + self.cache_write + self.output
    }

    fn add(&mut self, o: &Tokens) {
        self.input += o.input;
        self.cached += o.cached;
        self.cache_write += o.cache_write;
        self.output += o.output;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    month: String,
    chat: String,
    provider: String,
    model: String,
    #[serde(flatten)]
    tokens: Tokens,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageSummary {
    pub tokens: Tokens,
    /// Estimated price in US dollars of the models whose price is known here
    pub dollars: f64,
    /// Some of the tokens belong to models without a known price
    pub has_unpriced: bool,
}

fn usage_path() -> PathBuf {
    vibe_home().join("ai-usage.jsonl")
}

fn this_month() -> String {
    Local::now().format("%Y-%m").to_string()
}

/// Dollars per million tokens: `(input, cached input, stored input, output)`.
/// Only prices that were checked (December 2026); other models are counted in tokens.
fn price(provider: &str, model: &str) -> Option<(f64, f64, f64, f64)> {
    if provider != "anthropic" {
        return None;
    }
    Some(match model {
        "claude-opus-5-6" => (4.0, 0.20, 5.0, 20.0),
        "claude-sonnet-5-6" => (2.0, 0.10, 2.5, 10.0),
        _ => return None,
    })
}

pub(crate) fn record(provider: &str, model: &str, tokens: Tokens) {
    if tokens.total() == 0 {
        return;
    }
    let entry = Entry {
        month: this_month(),
        chat: crate::turn::current_chat(),
        provider: provider.into(),
        model: model.into(),
        tokens,
    };
    let _ = fs::create_dir_all(vibe_home());
    if let (Ok(line), Ok(mut f)) = (
        serde_json::to_string(&entry),
        fs::OpenOptions::new().create(true).append(true).open(usage_path()),
    ) {
        let _ = writeln!(f, "{line}");
    }
}

fn summarize(raw: &str, keep: impl Fn(&Entry) -> bool) -> UsageSummary {
    let mut sum = UsageSummary::default();
    for e in raw.lines().filter_map(|l| serde_json::from_str::<Entry>(l).ok()).filter(|e| keep(e)) {
        sum.tokens.add(&e.tokens);
        match price(&e.provider, &e.model) {
            Some((input, cached, write, output)) => {
                sum.dollars += (e.tokens.input as f64 * input
                    + e.tokens.cached as f64 * cached
                    + e.tokens.cache_write as f64 * write
                    + e.tokens.output as f64 * output)
                    / 1_000_000.0;
            }
            None => sum.has_unpriced = true,
        }
    }
    sum
}

/// `(this month, this chat)`
pub fn usage_summary(chat_id: &str) -> (UsageSummary, UsageSummary) {
    let raw = fs::read_to_string(usage_path()).unwrap_or_default();
    let month = this_month();
    (summarize(&raw, |e| e.month == month), summarize(&raw, |e| e.chat == chat_id))
}

/// Tokens used this month, once they have reached the limit. A limit of 0 means no limit.
pub fn over_limit(monthly_limit: u64) -> Option<u64> {
    if monthly_limit == 0 {
        return None;
    }
    let used = usage_summary("").0.tokens.total();
    (used >= monthly_limit).then_some(used)
}

impl UsageSummary {
    pub fn describe(&self) -> String {
        if self.tokens.total() == 0 {
            return "nothing yet".into();
        }
        let n = self.tokens.total();
        let tokens = match n {
            0..=9_999 => format!("{n} tokens"),
            10_000..=999_999 => format!("{}k tokens", n / 1000),
            _ => format!("{:.1}M tokens", n as f64 / 1_000_000.0),
        };
        match (self.dollars > 0.0, self.has_unpriced) {
            (true, false) => format!("{tokens}, about ${:.2}", self.dollars),
            (true, true) => format!("{tokens}, about ${:.2} plus models without a known price", self.dollars),
            (false, _) => format!("{tokens}, price not known here"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_known_prices_and_marks_unknown_ones() {
        let line = |chat: &str, provider: &str, model: &str| {
            serde_json::to_string(&Entry {
                month: "2026-12".into(),
                chat: chat.into(),
                provider: provider.into(),
                model: model.into(),
                tokens: Tokens { input: 1_000_000, cached: 1_000_000, cache_write: 0, output: 100_000 },
            })
            .unwrap()
        };
        let raw = [
            line("a", "anthropic", "claude-sonnet-5-6"),
            "broken line".into(),
            line("b", "openai", "some-model"),
        ]
        .join("\n");
        let a = summarize(&raw, |e| e.chat == "a");
        assert!((a.dollars - 3.1).abs() < 1e-9, "{}", a.dollars);
        assert!(!a.has_unpriced);
        assert_eq!(a.describe(), "2.1M tokens, about $3.10");
        let all = summarize(&raw, |_| true);
        assert_eq!(all.tokens.total(), 4_200_000);
        assert!(all.has_unpriced);
        assert_eq!(UsageSummary::default().describe(), "nothing yet");
    }
}
