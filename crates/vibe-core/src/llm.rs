//! Conversations with cloud models: answers arrive while they are written, and tools are called
//! through each provider's own interface.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::process::Command;

use crate::harness::{write_secret_file, AiHarnessConfig, ProviderKind, BROKEN_NOTE, TRUNCATED_NOTE};
use crate::turn;
use crate::usage::{over_limit, record, Tokens};
use crate::vibe_home;

/// Longest time for one answer, including the thinking before it.
const REQUEST_TIMEOUT_SECS: &str = "600";

pub(crate) const STOPPED: &str = "Stopped.";

#[derive(Debug, Clone)]
pub(crate) struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToolCall {
    pub id: String,
    pub name: String,
    /// The text that arrived, when it is not valid JSON
    pub args: Result<Value, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Stop {
    /// The connection ended before the model said it was done
    #[default]
    Broken,
    Done,
    Tools,
    Length,
    Refused,
}

impl Stop {
    /// What to add to the text, so that nobody takes half an answer for a whole one.
    pub fn note(self) -> &'static str {
        match self {
            Stop::Length => TRUNCATED_NOTE,
            Stop::Broken => BROKEN_NOTE,
            _ => "",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Reply {
    pub text: String,
    pub calls: Vec<ToolCall>,
    pub stop: Stop,
    /// The message in the provider's own form. It has to be sent back unchanged.
    message: Value,
}

fn parse_args(raw: &str) -> Result<Value, String> {
    if raw.trim().is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(v @ Value::Object(_)) => Ok(v),
        _ => Err(raw.to_string()),
    }
}

fn str_at<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or("")
}

fn num_at(v: &Value, path: &str) -> u64 {
    v.pointer(path).and_then(Value::as_u64).unwrap_or(0)
}

/// Puts the events of one answer together again.
#[derive(Default)]
struct Collector {
    text: String,
    stop: Stop,
    tokens: Tokens,
    error: Option<String>,
    /// Anthropic: content blocks by position. OpenAI: tool calls by position.
    blocks: BTreeMap<u64, Value>,
    /// Arguments of tool calls, which arrive in pieces
    partial: BTreeMap<u64, String>,
    /// Gemini: parts in order. OpenRouter: reasoning details in order.
    parts: Vec<Value>,
}

fn append(v: &mut Value, key: &str, more: &str) {
    let joined = format!("{}{more}", v.get(key).and_then(Value::as_str).unwrap_or(""));
    v[key] = Value::String(joined);
}

/// Some servers do not say how much was used, and a stopped answer ends before they could.
/// About four bytes make one token.
fn fill_in_tokens(t: &mut Tokens, sent: usize, received: usize) {
    if t.input + t.cached + t.cache_write == 0 {
        t.input = (sent / 4) as u64;
    }
    if t.output == 0 {
        t.output = (received / 4) as u64;
    }
}

impl Collector {
    /// Bytes that have arrived as text, reasoning and tool calls
    fn received(&self) -> usize {
        let reasoning: usize = self.blocks.values().map(|b| str_at(b, "/thinking").len()).sum();
        self.text.len() + reasoning + self.partial.values().map(String::len).sum::<usize>()
    }

    fn say(&mut self, delta: &str) {
        self.text.push_str(delta);
        turn::publish(delta);
    }

    fn event(&mut self, provider: &ProviderKind, ev: &Value) {
        let err = ev.get("error").filter(|e| !e.is_null());
        if let Some(e) = err {
            let msg = e.get("message").and_then(Value::as_str).or(e.as_str());
            self.error = Some(msg.map_or_else(|| e.to_string(), str::to_string));
            return;
        }
        match provider {
            ProviderKind::Anthropic => self.anthropic(ev),
            ProviderKind::Gemini => self.gemini(ev),
            _ => self.openai(ev),
        }
    }

    fn anthropic(&mut self, ev: &Value) {
        let index = num_at(ev, "/index");
        match str_at(ev, "/type") {
            "message_start" => {
                self.tokens.input = num_at(ev, "/message/usage/input_tokens");
                self.tokens.cached = num_at(ev, "/message/usage/cache_read_input_tokens");
                self.tokens.cache_write = num_at(ev, "/message/usage/cache_creation_input_tokens");
            }
            "content_block_start" => {
                let block = ev["content_block"].clone();
                if str_at(&block, "/type") == "text" && !self.text.is_empty() {
                    self.say("\n");
                }
                self.blocks.insert(index, block);
            }
            "content_block_delta" => {
                let delta = &ev["delta"];
                let kind = str_at(delta, "/type");
                if kind == "input_json_delta" {
                    self.partial.entry(index).or_default().push_str(str_at(delta, "/partial_json"));
                    return;
                }
                let key = match kind {
                    "text_delta" => "text",
                    "thinking_delta" => "thinking",
                    "signature_delta" => "signature",
                    _ => return,
                };
                let piece = str_at(delta, &format!("/{key}")).to_string();
                if let Some(block) = self.blocks.get_mut(&index) {
                    append(block, key, &piece);
                }
                if key == "text" {
                    self.say(&piece);
                }
            }
            "message_delta" => {
                self.tokens.output = num_at(ev, "/usage/output_tokens");
                self.stop = match str_at(ev, "/delta/stop_reason") {
                    "tool_use" => Stop::Tools,
                    "max_tokens" | "model_context_window_exceeded" => Stop::Length,
                    "refusal" => Stop::Refused,
                    "schema_enforcement_failed" => {
                        self.error = Some("Claude's tool call did not have the right form. Try again.".into());
                        Stop::Broken
                    }
                    _ => Stop::Done,
                };
            }
            _ => {}
        }
    }

    fn openai(&mut self, ev: &Value) {
        if let Some(u) = ev.get("usage").filter(|u| u.is_object()) {
            self.tokens.cached = num_at(u, "/prompt_tokens_details/cached_tokens");
            self.tokens.input = num_at(u, "/prompt_tokens").saturating_sub(self.tokens.cached);
            self.tokens.output = num_at(u, "/completion_tokens");
        }
        let Some(choice) = ev.pointer("/choices/0") else { return };
        // Some compatible servers ignore `stream` and send the whole message at once
        let delta = choice.get("delta").or_else(|| choice.get("message")).cloned().unwrap_or_default();
        self.say(str_at(&delta, "/content"));
        if let Some(details) = delta.get("reasoning_details").and_then(Value::as_array) {
            self.parts.extend(details.iter().cloned());
        }
        for (n, call) in delta.get("tool_calls").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let index = call.get("index").and_then(Value::as_u64).unwrap_or(n as u64);
            let slot = self
                .blocks
                .entry(index)
                .or_insert_with(|| json!({ "id": "", "type": "function", "function": { "name": "" } }));
            append(slot, "id", str_at(call, "/id"));
            append(&mut slot["function"], "name", str_at(call, "/function/name"));
            // Gemini's compatible interface needs this back
            if let Some(extra) = call.get("extra_content") {
                slot["extra_content"] = extra.clone();
            }
            self.partial.entry(index).or_default().push_str(str_at(call, "/function/arguments"));
        }
        match str_at(choice, "/finish_reason") {
            "" => {}
            "length" => self.stop = Stop::Length,
            "content_filter" => self.stop = Stop::Refused,
            _ => self.stop = if self.blocks.is_empty() { Stop::Done } else { Stop::Tools },
        }
    }

    fn gemini(&mut self, ev: &Value) {
        if let Some(u) = ev.get("usageMetadata") {
            self.tokens.cached = num_at(u, "/cachedContentTokenCount");
            self.tokens.input = num_at(u, "/promptTokenCount").saturating_sub(self.tokens.cached);
            self.tokens.output = num_at(u, "/candidatesTokenCount") + num_at(u, "/thoughtsTokenCount");
        }
        if !str_at(ev, "/promptFeedback/blockReason").is_empty() {
            self.stop = Stop::Refused;
            return;
        }
        for part in ev.pointer("/candidates/0/content/parts").and_then(Value::as_array).into_iter().flatten() {
            if part.get("thought").and_then(Value::as_bool) != Some(true) {
                self.say(str_at(part, "/text"));
            }
            self.parts.push(part.clone());
        }
        match str_at(ev, "/candidates/0/finishReason") {
            "" => {}
            "MAX_TOKENS" => self.stop = Stop::Length,
            "STOP" => {
                let calls = self.parts.iter().any(|p| p.get("functionCall").is_some());
                self.stop = if calls { Stop::Tools } else { Stop::Done };
            }
            "MALFORMED_FUNCTION_CALL" => {
                self.error = Some("The tool call did not have the right form. Try again.".into())
            }
            _ => self.stop = Stop::Refused,
        }
    }

    fn finish(self, provider: &ProviderKind) -> Reply {
        let mut calls = Vec::new();
        let message = match provider {
            ProviderKind::Anthropic => {
                let mut content = Vec::new();
                for (index, mut block) in self.blocks {
                    match str_at(&block, "/type") {
                        "tool_use" => {
                            let raw = self.partial.get(&index).map(String::as_str).unwrap_or("");
                            let args = parse_args(raw);
                            block["input"] = args.clone().unwrap_or_else(|bad| json!({ "INVALID_JSON": bad }));
                            calls.push(ToolCall {
                                id: str_at(&block, "/id").into(),
                                name: str_at(&block, "/name").into(),
                                args,
                            });
                        }
                        // The interface refuses empty text
                        "text" if str_at(&block, "/text").trim().is_empty() => continue,
                        _ => {}
                    }
                    content.push(block);
                }
                json!({ "role": "assistant", "content": content })
            }
            ProviderKind::Gemini => {
                for (n, part) in self.parts.iter().enumerate() {
                    if let Some(f) = part.get("functionCall") {
                        let id = str_at(f, "/id");
                        calls.push(ToolCall {
                            id: if id.is_empty() { format!("call-{n}") } else { id.into() },
                            name: str_at(f, "/name").into(),
                            args: Ok(f.get("args").cloned().unwrap_or_else(|| json!({}))),
                        });
                    }
                }
                json!({ "role": "model", "parts": self.parts })
            }
            _ => {
                let mut msg = json!({ "role": "assistant", "content": self.text });
                let mut list = Vec::new();
                for (index, mut call) in self.blocks {
                    let raw = self.partial.get(&index).cloned().unwrap_or_default();
                    let args = parse_args(&raw);
                    if str_at(&call, "/id").is_empty() {
                        call["id"] = json!(format!("call-{index}"));
                    }
                    call["function"]["arguments"] = json!(if args.is_ok() && !raw.trim().is_empty() { raw } else { "{}".into() });
                    calls.push(ToolCall {
                        id: str_at(&call, "/id").into(),
                        name: str_at(&call, "/function/name").into(),
                        args,
                    });
                    list.push(call);
                }
                if !list.is_empty() {
                    msg["tool_calls"] = Value::Array(list);
                }
                if !self.parts.is_empty() {
                    msg["reasoning_details"] = Value::Array(self.parts);
                }
                msg
            }
        };
        Reply { text: self.text.trim().to_string(), calls, stop: self.stop, message }
    }
}

/// One conversation. Messages are only ever added: changing earlier ones makes the providers
/// reject the thinking blocks in them, and loses the lower price for repeated input.
pub(crate) struct Conversation<'a> {
    cfg: &'a AiHarnessConfig,
    provider: ProviderKind,
    model: String,
    system: String,
    tools: Vec<ToolSpec>,
    messages: Vec<Value>,
    quick: bool,
}

impl<'a> Conversation<'a> {
    pub fn supports(provider: &ProviderKind) -> bool {
        matches!(
            provider,
            ProviderKind::Anthropic
                | ProviderKind::Gemini
                | ProviderKind::OpenAi
                | ProviderKind::OpenRouter
                | ProviderKind::CustomOpenAi
        )
    }

    pub fn new(
        cfg: &'a AiHarnessConfig,
        provider: &ProviderKind,
        model: &str,
        system: &str,
        tools: Vec<ToolSpec>,
    ) -> Self {
        Self {
            cfg,
            provider: provider.clone(),
            model: model.to_string(),
            system: system.to_string(),
            tools,
            messages: Vec::new(),
            quick: false,
        }
    }

    /// A spoken conversation: the first word counts more than long thinking. For the small models.
    pub fn quick(mut self) -> Self {
        self.quick = true;
        self
    }

    /// Earlier text of the chat. Providers want the person to speak first, and no empty texts.
    pub fn push_text(&mut self, from_user: bool, text: &str) {
        if text.trim().is_empty() || (self.messages.is_empty() && !from_user) {
            return;
        }
        self.messages.push(match self.provider {
            ProviderKind::Gemini => {
                json!({ "role": if from_user { "user" } else { "model" }, "parts": [{ "text": text }] })
            }
            _ => json!({ "role": if from_user { "user" } else { "assistant" }, "content": text }),
        });
    }

    /// Adds the model's answer and, if it called tools, what they returned: `(ok, output)` for
    /// each call in order.
    pub fn push_reply(&mut self, reply: Reply, results: Vec<(bool, String)>) {
        self.messages.push(reply.message);
        if results.is_empty() {
            return;
        }
        let pairs = reply.calls.iter().zip(results);
        match self.provider {
            ProviderKind::Anthropic => {
                let blocks: Vec<Value> = pairs
                    .map(|(c, (ok, out))| {
                        json!({ "type": "tool_result", "tool_use_id": c.id, "content": out, "is_error": !ok })
                    })
                    .collect();
                self.messages.push(json!({ "role": "user", "content": blocks }));
            }
            ProviderKind::Gemini => {
                let parts: Vec<Value> = pairs
                    .map(|(c, (ok, out))| {
                        let mut r = json!({ "name": c.name, "response": { if ok { "result" } else { "error" }: out } });
                        if !c.id.starts_with("call-") {
                            r["id"] = json!(c.id);
                        }
                        json!({ "functionResponse": r })
                    })
                    .collect();
                self.messages.push(json!({ "role": "user", "parts": parts }));
            }
            _ => self.messages.extend(pairs.map(|(c, (ok, out))| {
                let content = if ok { out } else { format!("ERROR: {out}") };
                json!({ "role": "tool", "tool_call_id": c.id, "content": content })
            })),
        }
    }

    fn request(&self) -> Result<(String, Vec<(&'static str, String)>, Value), String> {
        let c = self.cfg;
        let key = match self.provider {
            ProviderKind::Anthropic => &c.anthropic_key,
            ProviderKind::Gemini => &c.gemini_key,
            ProviderKind::OpenAi => &c.openai_key,
            ProviderKind::OpenRouter => &c.openrouter_key,
            _ => &c.custom_key,
        }
        .trim();
        if key.is_empty() {
            return Err(format!("{} API key not connected in AI Harness.", self.provider.label()));
        }
        Ok(match self.provider {
            ProviderKind::Anthropic => {
                let mut body = json!({
                    "model": self.model,
                    // Thinking counts towards this limit
                    "max_tokens": 32000,
                    "stream": true,
                    "system": self.system,
                    "messages": self.messages,
                });
                if self.quick {
                    body["max_tokens"] = json!(1500);
                    if self.model.starts_with("claude-haiku-5") {
                        // Otherwise it thinks before the first word. The larger models refuse this
                        body["thinking"] = json!({ "type": "disabled" });
                        body["output_config"] = json!({ "effort": "low" });
                    }
                }
                if !self.tools.is_empty() {
                    // Repeats the same start in every step, so let it be stored
                    body["cache_control"] = json!({ "type": "ephemeral" });
                    body["tools"] = self
                        .tools
                        .iter()
                        .map(|t| {
                            json!({
                                "name": t.name,
                                "description": t.description,
                                "input_schema": t.parameters,
                                "eager_input_streaming": true,
                            })
                        })
                        .collect();
                }
                (
                    "https://api.anthropic.com/v1/messages".into(),
                    vec![("x-api-key", key.into()), ("anthropic-version", "2023-06-01".into())],
                    body,
                )
            }
            ProviderKind::Gemini => {
                let mut body = json!({
                    "systemInstruction": { "parts": [{ "text": self.system }] },
                    "contents": self.messages,
                });
                if self.quick && self.model.starts_with("gemini-2.5-flash") {
                    body["generationConfig"] = json!({ "thinkingConfig": { "thinkingBudget": 0 } });
                }
                if !self.tools.is_empty() {
                    let list: Vec<Value> = self
                        .tools
                        .iter()
                        .map(|t| {
                            let mut f = json!({ "name": t.name, "description": t.description });
                            // An object without properties is refused
                            if t.parameters["properties"].as_object().is_some_and(|p| !p.is_empty()) {
                                f["parameters"] = t.parameters.clone();
                            }
                            f
                        })
                        .collect();
                    body["tools"] = json!([{ "functionDeclarations": list }]);
                }
                (
                    format!(
                        "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse",
                        self.model
                    ),
                    vec![("x-goog-api-key", key.into())],
                    body,
                )
            }
            _ => {
                let mut messages = vec![json!({ "role": "system", "content": self.system })];
                messages.extend(self.messages.iter().cloned());
                let mut body = json!({ "model": self.model, "messages": messages, "stream": true });
                if self.provider != ProviderKind::CustomOpenAi {
                    body["stream_options"] = json!({ "include_usage": true });
                }
                if !self.tools.is_empty() {
                    body["tools"] = self
                        .tools
                        .iter()
                        .map(|t| {
                            json!({ "type": "function", "function": {
                                "name": t.name, "description": t.description, "parameters": t.parameters
                            }})
                        })
                        .collect();
                }
                let base = match self.provider {
                    ProviderKind::OpenAi => "https://api.openai.com/v1",
                    ProviderKind::OpenRouter => "https://openrouter.ai/api/v1",
                    _ => c.custom_base_url.trim().trim_end_matches('/'),
                };
                (format!("{base}/chat/completions"), vec![("Authorization", format!("Bearer {key}"))], body)
            }
        })
    }

    /// A server on this computer costs nothing and does not count.
    fn is_metered(&self) -> bool {
        let url = self.cfg.custom_base_url.to_ascii_lowercase();
        let host = url.split("://").nth(1).unwrap_or(&url);
        let here = ["localhost", "127.", "[::1]", "0.0.0.0"].iter().any(|h| host.starts_with(h));
        self.provider != ProviderKind::CustomOpenAi || !here
    }

    /// Every way to a cloud model leads through here: the studio, the voice window and helpers.
    fn check_limit(&self) -> Result<(), String> {
        let limit = self.cfg.monthly_token_limit;
        match over_limit(limit).filter(|_| self.is_metered() && !turn::may_go_beyond_limit()) {
            Some(used) => Err(format!(
                "Your monthly limit for cloud models is reached ({used} of {limit} tokens). Raise it in AI Studio > Accounts, or use a local model."
            )),
            None => Ok(()),
        }
    }

    pub fn send(&self) -> Result<Reply, String> {
        self.check_limit()?;
        let (url, headers, body) = self.request()?;
        let mut collector = Collector::default();
        let sent = post_events(&url, &headers, &body, |ev| collector.event(&self.provider, ev));
        if self.is_metered() {
            let received = collector.received();
            if received > 0 || turn::cancelled() {
                fill_in_tokens(&mut collector.tokens, body.to_string().len(), received);
            }
            record(self.provider.short(), &self.model, collector.tokens);
        }
        if turn::cancelled() {
            return Err(STOPPED.into());
        }
        let label = self.provider.label();
        if let Some(e) = collector.error.take() {
            return Err(format!("{label}: {e}"));
        }
        match sent {
            // Text that has arrived is worth more than the error
            Err(e) if collector.text.trim().is_empty() => return Err(e),
            _ => {}
        }
        let reply = collector.finish(&self.provider);
        match reply.stop {
            Stop::Refused => Err(format!(
                "{} declined this request. Rephrase it or pick another model.",
                if self.provider == ProviderKind::Anthropic { "Claude" } else { label }
            )),
            Stop::Length if reply.text.is_empty() && reply.calls.is_empty() => Err(format!(
                "{label} used its whole output limit before answering. Try a smaller request."
            )),
            _ if reply.text.is_empty() && reply.calls.is_empty() => Err(format!("Empty response from {label}.")),
            _ => Ok(reply),
        }
    }
}

/// The server does not know tools, so they have to be described in the text instead.
pub(crate) fn is_no_tools_error(err: &str) -> bool {
    let lo = err.to_ascii_lowercase();
    (lo.contains("tool") || lo.contains("function call"))
        && ["support", "not allowed", "unknown", "unrecognized", "not permitted", "extra"].iter().any(|w| lo.contains(w))
}

/// Escapes a value for a double-quoted string in a curl config file.
fn curl_config_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            // A line break would start a new curl option
            '\n' | '\r' => {}
            _ => out.push(ch),
        }
    }
    out
}

/// Sends a request and hands over the answer line by line as it arrives.
///
/// Any local user can read another process's command line, so the API key and the prompt go to
/// curl through stdin and a private temporary file instead of arguments.
pub(crate) fn post_lines(
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
    on_line: impl FnMut(&str),
) -> Result<(), String> {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let _ = std::fs::create_dir_all(vibe_home());
    let body_path = vibe_home().join(format!(".request-{}-{n}.json", std::process::id()));
    write_secret_file(&body_path, &body.to_string())?;

    let mut config = format!(
        "url = \"{}\"\nrequest = \"POST\"\nheader = \"Content-Type: application/json\"\ndata-binary = \"@{}\"\n",
        curl_config_quote(url),
        curl_config_quote(&body_path.to_string_lossy())
    );
    for (k, v) in headers {
        config.push_str(&format!("header = \"{}\"\n", curl_config_quote(&format!("{k}: {v}"))));
    }
    let done = turn::stream_lines(
        Command::new("curl").args([
            "-sS", "-N", "--connect-timeout", "15", "--max-time", REQUEST_TIMEOUT_SECS,
            // A dead connection: nothing at all for four minutes
            "--speed-limit", "1", "--speed-time", "240", "--config", "-",
        ]),
        Some(config.as_bytes()),
        on_line,
    );
    let _ = std::fs::remove_file(&body_path);
    let done = done.map_err(|e| format!("curl failed: {e}"))?;
    if done.stopped {
        return Err(STOPPED.into());
    }
    if !done.status.success() {
        return Err(if done.stderr.is_empty() { "The connection failed.".into() } else { done.stderr });
    }
    Ok(())
}

/// Like `post_lines`, for answers that consist of `data:` events.
fn post_events(
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
    mut on_event: impl FnMut(&Value),
) -> Result<(), String> {
    let mut rest = String::new();
    let mut events = 0usize;
    let sent = post_lines(url, headers, body, |line| match line.strip_prefix("data:").map(str::trim) {
        Some("[DONE]") => {}
        Some(data) => {
            if let Ok(ev) = serde_json::from_str::<Value>(data) {
                events += 1;
                on_event(&ev);
            }
        }
        None if line.starts_with("event:") || line.starts_with(':') || line.is_empty() => {}
        None => {
            rest.push_str(line);
            rest.push('\n');
        }
    });
    // Errors, and answers of servers that ignore `stream`, arrive as one ordinary document
    if events == 0 && !rest.trim().is_empty() && !turn::cancelled() {
        let preview: String = rest.trim().chars().take(180).collect();
        let doc = serde_json::from_str::<Value>(&rest)
            .map_err(|e| format!("Invalid JSON from provider ({e}): {preview}"))?;
        on_event(match &doc {
            Value::Array(list) => list.first().unwrap_or(&Value::Null),
            other => other,
        });
        return Ok(());
    }
    sent?;
    if events == 0 {
        return Err("Empty response from provider".into());
    }
    Ok(())
}

/// Turns tools in OpenAI form, as used for local models, into specs.
pub(crate) fn specs_from_openai_form(tools: &Value) -> Vec<ToolSpec> {
    tools
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t.get("function"))
        .map(|f| ToolSpec {
            name: str_at(f, "/name").into(),
            description: str_at(f, "/description").into(),
            parameters: f.get("parameters").cloned().unwrap_or_else(|| Value::Object(Map::new())),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn collect(provider: ProviderKind, events: &str) -> (Reply, Tokens) {
        let mut c = Collector::default();
        for line in events.lines().map(str::trim).filter(|l| !l.is_empty()) {
            c.event(&provider, &serde_json::from_str(line).unwrap());
        }
        let tokens = c.tokens;
        (c.finish(&provider), tokens)
    }

    #[test]
    fn anthropic_events_become_text_and_tool_calls() {
        let (r, tokens) = collect(
            ProviderKind::Anthropic,
            r#"{"type":"message_start","message":{"usage":{"input_tokens":10,"cache_read_input_tokens":5}}}
            {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}
            {"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"SIG"}}
            {"type":"content_block_stop","index":0}
            {"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}
            {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"I will "}}
            {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"write it."}}
            {"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"t1","name":"write_file","input":{}}}
            {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a.t"}}
            {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"xt\"}"}}
            {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":7}}
            {"type":"message_stop"}"#,
        );
        assert_eq!((r.text.as_str(), r.stop), ("I will write it.", Stop::Tools));
        assert_eq!(r.calls, [ToolCall { id: "t1".into(), name: "write_file".into(), args: Ok(json!({"path":"a.txt"})) }]);
        // Thinking goes back exactly as it came
        assert_eq!(r.message["content"][0], json!({"type":"thinking","thinking":"","signature":"SIG"}));
        assert_eq!(r.message["content"][2]["input"], json!({"path":"a.txt"}));
        assert_eq!((tokens.input, tokens.cached, tokens.output), (10, 5, 7));
    }

    #[test]
    fn openai_events_become_text_and_tool_calls() {
        let (r, tokens) = collect(
            ProviderKind::OpenAi,
            r#"{"choices":[{"delta":{"role":"assistant","content":"Ok"},"finish_reason":null}]}
            {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"run_command","arguments":""}}]}}]}
            {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"command\":"}}]}}]}
            {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"ls\"}"}},{"index":1,"id":"c2","function":{"name":"list_files","arguments":"{}"}}]}}]}
            {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}
            {"choices":[],"usage":{"prompt_tokens":20,"completion_tokens":4,"prompt_tokens_details":{"cached_tokens":15}}}"#,
        );
        assert_eq!((r.text.as_str(), r.stop, r.calls.len()), ("Ok", Stop::Tools, 2));
        assert_eq!(r.calls[0].args, Ok(json!({"command":"ls"})));
        assert_eq!(r.message["tool_calls"][0]["function"]["arguments"], "{\"command\":\"ls\"}");
        assert_eq!((tokens.input, tokens.cached, tokens.output), (5, 15, 4));
    }

    #[test]
    fn gemini_events_become_text_and_tool_calls() {
        let (r, tokens) = collect(
            ProviderKind::Gemini,
            r#"{"candidates":[{"content":{"role":"model","parts":[{"text":"hidden","thought":true},{"text":"Hi"}]}}]}
            {"candidates":[{"content":{"parts":[{"functionCall":{"name":"read_file","args":{"path":"x"}},"thoughtSignature":"S"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":9,"candidatesTokenCount":2,"thoughtsTokenCount":3}}"#,
        );
        assert_eq!((r.text.as_str(), r.stop), ("Hi", Stop::Tools));
        assert_eq!((r.calls[0].name.as_str(), &r.calls[0].args), ("read_file", &Ok(json!({"path":"x"}))));
        assert_eq!(r.message["parts"][2]["thoughtSignature"], "S");
        assert_eq!((tokens.input, tokens.output), (9, 5));
    }

    #[test]
    fn a_quick_conversation_does_not_think_first() {
        let cfg = AiHarnessConfig { anthropic_key: "k".into(), gemini_key: "k".into(), ..Default::default() };
        let body = |p: ProviderKind, model: &str, quick: bool| {
            let c = Conversation::new(&cfg, &p, model, "sys", Vec::new());
            let mut c = if quick { c.quick() } else { c };
            c.push_text(true, "Hello");
            c.request().unwrap().2
        };
        let b = body(ProviderKind::Anthropic, "claude-haiku-5-5", true);
        assert_eq!((&b["thinking"]["type"], &b["output_config"]["effort"], &b["max_tokens"]), (&json!("disabled"), &json!("low"), &json!(1500)));
        // The larger models refuse a request with this
        assert!(body(ProviderKind::Anthropic, "claude-opus-5-6", true).get("thinking").is_none());
        assert!(body(ProviderKind::Anthropic, "claude-haiku-5-5", false).get("thinking").is_none());
        assert_eq!(body(ProviderKind::Gemini, "gemini-2.5-flash", true)["generationConfig"]["thinkingConfig"]["thinkingBudget"], 0);
        assert!(body(ProviderKind::Gemini, "gemini-2.5-flash", false).get("generationConfig").is_none());
    }

    #[test]
    fn broken_arguments_are_reported_and_not_run() {
        let (r, _) = collect(
            ProviderKind::Anthropic,
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t","name":"write_file","input":{}}}
            {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a"}}"#,
        );
        assert_eq!(r.calls[0].args, Err("{\"path\":\"a".to_string()));
        assert_eq!(r.stop, Stop::Broken);
    }

    #[test]
    fn tool_results_have_the_form_each_provider_expects() {
        let cfg = AiHarnessConfig { openai_key: "k".into(), ..AiHarnessConfig::default() };
        let call = |id: &str| ToolCall { id: id.into(), name: "read_file".into(), args: Ok(json!({})) };
        let results = |provider: &ProviderKind, id: &str| {
            let mut c = Conversation::new(&cfg, provider, "m", "s", Vec::new());
            c.push_text(false, "dropped: the person has to speak first");
            c.push_text(true, "hi");
            let reply = Reply { calls: vec![call(id)], message: json!({"m":1}), ..Reply::default() };
            c.push_reply(reply, vec![(false, "no such file".into())]);
            assert_eq!(c.messages.len(), 3);
            c.messages[2].clone()
        };
        assert_eq!(
            results(&ProviderKind::Anthropic, "t1"),
            json!({"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"no such file","is_error":true}]})
        );
        assert_eq!(
            results(&ProviderKind::OpenAi, "c1"),
            json!({"role":"tool","tool_call_id":"c1","content":"ERROR: no such file"})
        );
        assert_eq!(
            results(&ProviderKind::Gemini, "call-0"),
            json!({"role":"user","parts":[{"functionResponse":{"name":"read_file","response":{"error":"no such file"}}}]})
        );
    }

    #[test]
    fn curl_config_values_cannot_inject_options() {
        assert_eq!(curl_config_quote("a\"b\\c\nurl = evil"), "a\\\"b\\\\curl = evil");
    }

    #[test]
    fn servers_without_tools_are_recognized() {
        assert!(is_no_tools_error("OpenRouter: No endpoints found that support tool use"));
        assert!(is_no_tools_error("model does not support tools"));
        assert!(!is_no_tools_error("invalid api key"));
        assert!(!is_no_tools_error("rate limit reached"));
    }

    #[test]
    fn use_that_is_not_reported_is_estimated() {
        let mut t = Tokens::default();
        fill_in_tokens(&mut t, 400, 80);
        assert_eq!((t.input, t.output), (100, 20));
        let mut t = Tokens { cached: 7, ..Tokens::default() };
        fill_in_tokens(&mut t, 400, 80);
        assert_eq!((t.input, t.output), (0, 20), "what was reported stays");
        let mut c = Collector::default();
        c.event(&ProviderKind::OpenAi, &json!({"choices":[{"delta":{"content":"four","tool_calls":[{"index":0,"function":{"arguments":"{}"}}]}}]}));
        assert_eq!(c.received(), 6);
    }

    #[test]
    fn the_monthly_limit_holds_for_every_caller() {
        record("openai", "m", Tokens { input: 10, ..Tokens::default() });
        let mut cfg = AiHarnessConfig { monthly_token_limit: 5, openai_key: "k".into(), ..AiHarnessConfig::default() };
        let turn = turn::TurnHandle::new("limit");
        {
            let c = Conversation::new(&cfg, &ProviderKind::OpenAi, "m", "s", Vec::new());
            assert!(c.send().unwrap_err().contains("monthly limit"));
            let e = turn::run_in_turn(&turn, || c.send()).unwrap_err();
            assert!(!crate::harness::is_transient_provider_error(&e), "no other provider may be tried");
            turn.allow_beyond_limit();
            assert!(turn::run_in_turn(&turn, || c.check_limit()).is_ok());
        }
        cfg.custom_base_url = "http://localhost:1234/v1".into();
        assert!(Conversation::new(&cfg, &ProviderKind::CustomOpenAi, "m", "s", Vec::new()).check_limit().is_ok());
        cfg.custom_base_url = "https://example.com/v1".into();
        assert!(Conversation::new(&cfg, &ProviderKind::CustomOpenAi, "m", "s", Vec::new()).check_limit().is_err());
    }

    /// Answers one request with `response` and returns what was sent.
    fn serve_once(response: &'static [u8]) -> (String, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/v1", listener.local_addr().unwrap().port());
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(std::time::Duration::from_secs(3))).unwrap();
            let mut seen = Vec::new();
            let mut buf = [0u8; 4096];
            while !String::from_utf8_lossy(&seen).contains("\"stream\":true") {
                match s.read(&mut buf) {
                    Ok(n) if n > 0 => seen.extend_from_slice(&buf[..n]),
                    _ => break,
                }
            }
            let _ = s.write_all(response);
            String::from_utf8_lossy(&seen).to_string()
        });
        (url, server)
    }

    fn ask(url: String, turn: &turn::TurnHandle) -> Result<Reply, String> {
        let cfg = AiHarnessConfig { custom_base_url: url, custom_key: "k\"1".into(), ..AiHarnessConfig::default() };
        let mut c = Conversation::new(&cfg, &ProviderKind::CustomOpenAi, "m", "s", Vec::new());
        c.push_text(true, "مرحبا \"quoted\"");
        turn::run_in_turn(turn, || c.send())
    }

    #[test]
    fn an_answer_is_streamed_from_a_real_server() {
        let (url, server) = serve_once(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n\
              data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n: ping\n\n\
              data: {\"choices\":[{\"delta\":{\"content\":\"lo\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
        );
        let turn = turn::TurnHandle::new("c");
        let reply = ask(url, &turn).unwrap();
        assert_eq!((reply.text.as_str(), reply.stop), ("Hello", Stop::Done));
        assert_eq!(turn.progress().0, "Hello");
        let seen = server.join().unwrap();
        assert!(seen.starts_with("POST /v1/chat/completions "));
        assert!(seen.contains("Authorization: Bearer k\"1"));
        assert!(seen.contains("مرحبا \\\"quoted\\\""));
    }

    #[test]
    fn a_broken_connection_keeps_the_text() {
        let (url, server) = serve_once(
            b"HTTP/1.1 200 OK\r\nContent-Length: 9999\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"Half\"}}]}\n\n",
        );
        let reply = ask(url, &turn::TurnHandle::new("c")).unwrap();
        assert_eq!((reply.text.as_str(), reply.stop), ("Half", Stop::Broken));
        let _ = server.join();
    }

    #[test]
    fn errors_are_passed_on_in_the_providers_words() {
        let (url, server) = serve_once(
            b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 38\r\nConnection: close\r\n\r\n{\"error\":{\"message\":\"wrong key\"}}      ",
        );
        assert!(ask(url, &turn::TurnHandle::new("c")).unwrap_err().ends_with("wrong key"));
        let _ = server.join();
    }
}
