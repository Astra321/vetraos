use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::diagnostics::log_error;
use crate::harness::{
    call_harness_resilient, call_harness_text, load_harness_config, load_harness_plugins,
    pick_best_advisor, ProviderKind,
};
use crate::memory::{build_memory_context, log_daily_interaction, recall_for_prompt, remember};
use crate::vibe_home;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum AgentMode {
    Chat,
    Agentic,
    Advisor,
    MultiAgent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolExecution {
    pub tool: String,
    pub target: String,
    pub ok: bool,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String, // "user" | "assistant" | "advisor" | "architect" | "reviewer"
    pub content: String,
    pub timestamp: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub tools_used: Vec<ToolExecution>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default = "default_provider_str")]
    pub provider: String, // "ollama" | "anthropic" | "gemini" | "openai" | "openrouter" | "custom" | "claude-cli" | "gemini-cli" | "codex-cli"
    pub model: String,
    pub mode: AgentMode,
    #[serde(default)]
    pub staging_enabled: bool,
    pub workspace: String,
    pub messages: Vec<ChatMessage>,
}

fn default_provider_str() -> String {
    "ollama".into()
}

#[derive(Debug, Clone)]
pub struct StagedFile {
    pub rel_path: String,
    pub bytes: usize,
    pub is_new: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningServer {
    pub port: u16,
    pub pid: u32,
    pub command: String,
    pub workspace: String,
    pub url: String,
    pub log_path: String,
}

pub fn sessions_dir() -> PathBuf {
    let dir = vibe_home().join("ai-sessions");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn servers_state_path() -> PathBuf {
    PathBuf::from("/tmp/vetra-agent-servers.json")
}

pub fn default_workspace() -> String {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"));
    let proj = home.join("Projects");
    let _ = fs::create_dir_all(&proj);
    proj.to_string_lossy().to_string()
}

pub fn new_session(model: String, mode: AgentMode, workspace: Option<String>) -> ChatSession {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let now = Local::now().format("%b %d · %H:%M").to_string();
    let sess = ChatSession {
        id: format!("sess-{ts}"),
        title: "New Chat".into(),
        created_at: now.clone(),
        updated_at: now,
        provider: "ollama".into(),
        model,
        mode,
        staging_enabled: false,
        workspace: workspace.unwrap_or_else(default_workspace),
        messages: Vec::new(),
    };
    let _ = save_session(&sess);
    sess
}

pub fn save_session(session: &ChatSession) -> Result<(), String> {
    let path = sessions_dir().join(format!("{}.json", session.id));
    let raw = serde_json::to_string_pretty(session).map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| e.to_string())
}

pub fn delete_session(id: &str) {
    let path = sessions_dir().join(format!("{id}.json"));
    let _ = fs::remove_file(path);
}

pub fn load_all_sessions() -> Vec<ChatSession> {
    let dir = sessions_dir();
    let mut items: Vec<(u128, ChatSession)> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(sess) = serde_json::from_str::<ChatSession>(&raw) {
                    let mtime = entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis())
                        .unwrap_or(0);
                    items.push((mtime, sess));
                }
            }
        }
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    items.into_iter().map(|(_, s)| s).collect()
}

fn is_pid_alive(pid: u32) -> bool {
    let p = format!("/proc/{pid}");
    if !Path::new(&p).exists() {
        return false;
    }
    if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
        if let Some(after) = stat.rsplit_once(')').map(|x| x.1.trim_start()) {
            if after.starts_with('Z') {
                return false;
            }
        }
    }
    true
}

pub fn list_running_servers() -> Vec<RunningServer> {
    let Ok(raw) = fs::read_to_string(servers_state_path()) else {
        return Vec::new();
    };
    let Ok(mut list) = serde_json::from_str::<Vec<RunningServer>>(&raw) else {
        return Vec::new();
    };
    // Filter out dead or zombie PIDs so UI always reflects live processes
    list.retain(|s| is_pid_alive(s.pid));
    save_running_servers(&list);
    list
}

fn save_running_servers(list: &[RunningServer]) {
    let p = servers_state_path();
    let tmp = p.with_extension("json.tmp");
    if let Ok(raw) = serde_json::to_string_pretty(list) {
        if fs::write(&tmp, &raw).is_ok() {
            let _ = fs::rename(&tmp, &p);
        }
    }
}

pub fn stop_agent_server(port: u16) -> String {
    let mut list = list_running_servers();
    let mut stopped = false;
    list.retain(|s| {
        if s.port == port {
            // Kill entire process group first (-pid), then pid and port owner
            let _ = Command::new("kill")
                .args(["-TERM", "--", &format!("-{}", s.pid)])
                .status();
            let _ = Command::new("kill")
                .args(["-TERM", &s.pid.to_string()])
                .status();
            let _ = Command::new("fuser")
                .args(["-k", &format!("{port}/tcp")])
                .status();
            stopped = true;
            false
        } else {
            true
        }
    });
    save_running_servers(&list);
    if stopped {
        format!("Stopped server on port :{port}")
    } else {
        let _ = Command::new("fuser")
            .args(["-k", &format!("{port}/tcp")])
            .status();
        format!("Sent stop signal to port :{port}")
    }
}

fn ollama_socket_addr() -> SocketAddr {
    if let Ok(raw) = std::env::var("VETRA_OLLAMA_ADDR") {
        if let Ok(addr) = raw.trim().parse::<SocketAddr>() {
            return addr;
        }
    }
    "127.0.0.1:11434".parse().unwrap()
}

fn ensure_ollama_ready() -> bool {
    let addr = ollama_socket_addr();
    if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
        return true;
    }
    if addr.port() != 11434 {
        return false;
    }
    let _ = Command::new("systemctl").args(["start", "ollama"]).status();
    if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
        return true;
    }
    if let Ok(mut child) = Command::new("ollama")
        .arg("serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(300));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok() {
            return true;
        }
    }
    false
}

fn ollama_post_chat(payload: &Value) -> Result<Value, String> {
    let addr = ollama_socket_addr();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|_| format!("Could not connect to Ollama on {addr}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(180)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let body = payload.to_string();
    let req = format!(
        "POST /api/chat HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Failed sending chat request: {e}"))?;
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let decoded = crate::ai_monitor::decode_http_bytes(&raw)
        .ok_or_else(|| "Empty response from Ollama (timed out or runner stopped).".to_string())?;
    let start = decoded
        .find('{')
        .ok_or_else(|| "Invalid JSON returned from Ollama.".to_string())?;
    let end = decoded
        .rfind('}')
        .ok_or_else(|| "Incomplete JSON returned from Ollama.".to_string())?;
    if start > end {
        return Err("Malformed JSON envelope returned from Ollama.".into());
    }
    serde_json::from_str::<Value>(&decoded[start..=end])
        .map_err(|e| format!("JSON parse error: {e}"))
}

/// Real HTTP probe against a localhost port — verifies status code and non-empty body
/// so Agentic mode NEVER opens Chromium on a dead port or an empty directory listing!
fn probe_http_local(port: u16, path: &str) -> Result<(u16, String), String> {
    let addr: SocketAddr = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|_| format!("Invalid port {port}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(450))
        .map_err(|e| format!("Connection refused on 127.0.0.1:{port} ({e})"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("HTTP probe write error: {e}"))?;
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    if raw.is_empty() {
        return Err(format!("Server on :{port} closed connection with empty response"));
    }
    let head = String::from_utf8_lossy(&raw[..raw.len().min(256)]);
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = crate::ai_monitor::decode_http_bytes(&raw).unwrap_or_default();
    if status == 0 {
        return Err(format!("Non-HTTP response on :{port}"));
    }
    Ok((status, body))
}

fn arg_str<'a>(args: &'a Value, keys: &[&str]) -> &'a str {
    for k in keys {
        if let Some(s) = args.get(*k).and_then(|v| v.as_str()) {
            if !s.is_empty() {
                return s;
            }
        }
    }
    ""
}

fn arg_port(args: &Value, cmd: &str) -> u64 {
    if let Some(p) = args.get("port").and_then(|v| v.as_u64()) {
        return p;
    }
    if let Some(s) = args.get("port").and_then(|v| v.as_str()) {
        if let Ok(p) = s.trim().parse::<u64>() {
            return p;
        }
    }
    extract_port_from_cmd(cmd) as u64
}

fn parse_localhost_port(url: &str) -> Option<u16> {
    let low = url.trim().to_ascii_lowercase();
    let rest = low
        .strip_prefix("http://localhost:")
        .or_else(|| low.strip_prefix("http://127.0.0.1:"))
        .or_else(|| low.strip_prefix("https://localhost:"))
        .or_else(|| low.strip_prefix("https://127.0.0.1:"))?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u16>().ok()
}

fn has_app_files_in_dir(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else { return false };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_file() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                ext.as_str(),
                "html" | "htm" | "js" | "jsx" | "ts" | "tsx" | "py" | "json" | "css" | "php"
            ) {
                return true;
            }
        }
    }
    false
}

/// Finds the best directory to serve: prefers `workspace` if it directly has `index.html`/`package.json`,
/// otherwise checks 1-level subfolders (e.g. `workspace/portfolio/index.html`) picking the most recently modified!
fn find_best_serve_dir(workspace: &str) -> Option<PathBuf> {
    let ws = PathBuf::from(workspace);
    if ws.join("index.html").is_file() || ws.join("package.json").is_file() {
        return Some(ws);
    }
    let mut best_sub: Option<(std::time::SystemTime, PathBuf)> = None;
    if let Ok(rd) = fs::read_dir(&ws) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                let name = ent.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name == "node_modules" || name == "target" {
                    continue;
                }
                let idx = p.join("index.html");
                let pkg = p.join("package.json");
                let marker = if idx.is_file() {
                    Some(idx)
                } else if pkg.is_file() {
                    Some(pkg)
                } else {
                    None
                };
                if let Some(m) = marker {
                    let mtime = fs::metadata(&m)
                        .and_then(|md| md.modified())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    if best_sub.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                        best_sub = Some((mtime, p));
                    }
                }
            }
        }
    }
    if let Some((_, sub)) = best_sub {
        return Some(sub);
    }
    if has_app_files_in_dir(&ws) {
        return Some(ws);
    }
    None
}

fn pick_free_local_port(start: u16) -> u16 {
    for p in start..(start.saturating_add(40)) {
        if std::net::TcpListener::bind(("127.0.0.1", p)).is_ok() {
            return p;
        }
    }
    start
}

fn resolve_workspace_path(workspace: &str, raw_path: &str) -> Result<PathBuf, String> {
    if raw_path.contains("..") || raw_path.contains('\0') {
        return Err(format!("Blocked path traversal outside workspace: {raw_path}"));
    }
    let ws = PathBuf::from(workspace);
    let _ = fs::create_dir_all(&ws);
    let canon_ws = fs::canonicalize(&ws).unwrap_or_else(|_| ws.clone());

    let candidate = if Path::new(raw_path).is_absolute() {
        PathBuf::from(raw_path)
    } else {
        ws.join(raw_path)
    };

    // Canonicalize the deepest existing ancestor to defeat symlink escapes!
    let mut existing = candidate.clone();
    let mut tail_parts = Vec::new();
    while !existing.exists() {
        if let Some(name) = existing.file_name() {
            tail_parts.push(name.to_os_string());
        } else {
            break;
        }
        if !existing.pop() {
            break;
        }
    }
    let mut resolved = fs::canonicalize(&existing).unwrap_or(existing);
    for part in tail_parts.into_iter().rev() {
        resolved.push(part);
    }

    let lower = resolved.to_string_lossy().to_ascii_lowercase();
    // Guardrail: protect API credentials, SSH/GPG keys, and Vetra internals
    if lower.contains("ai-harness.json")
        || lower.contains("ai-env.sh")
        || lower.contains("/.ssh")
        || lower.contains("/.gnupg")
        || lower.contains("/.aws")
        || lower.contains("/.vibeos")
    {
        return Err(format!("Protected credential path blocked by harness policy: {}", resolved.display()));
    }
    // Enforce strict confinement inside the active workspace (or /tmp)
    let tmp_root = Path::new("/tmp");
    if !resolved.starts_with(&canon_ws) && !resolved.starts_with(tmp_root) {
        return Err(format!(
            "Blocked path outside active workspace: {} (must be inside {})",
            resolved.display(),
            canon_ws.display()
        ));
    }
    Ok(resolved)
}

fn is_dangerous_command(cmd: &str) -> bool {
    let lo = cmd.to_ascii_lowercase();
    let blocked = [
        "rm -rf /",
        "rm -rf /*",
        "rm -rf ~",
        "mkfs.",
        "dd if=",
        ":(){",
        "chmod -r 777 /",
        "shutdown",
        "poweroff",
        "reboot",
        "init 0",
        "> /dev/sd",
        "> /dev/nvme",
        "ai-harness.json",
        ".ssh/id_",
        ".aws/credentials",
    ];
    blocked.iter().any(|b| lo.contains(b))
}

fn append_harness_audit(workspace: &str, staging: bool, exec: &ToolExecution) {
    let path = vibe_home().join("harness-audit.jsonl");
    let rec = json!({
        "ts": Local::now().to_rfc3339(),
        "tool": exec.tool,
        "target": exec.target,
        "ok": exec.ok,
        "staging": staging,
        "workspace": workspace,
    });
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{rec}");
    }
}

/// DeepSeek-Harness-style automatic context compaction: preserves system prompt + recent 6 turns,
/// compressing older messages into a concise recap so local 4k/8k context models never overflow.
fn compact_messages(msgs: &[Value], max_recent: usize) -> Vec<Value> {
    if msgs.len() <= max_recent + 2 {
        return msgs.to_vec();
    }
    let mut out = Vec::with_capacity(max_recent + 3);
    let start_idx = if msgs[0].get("role").and_then(|r| r.as_str()) == Some("system") {
        out.push(msgs[0].clone());
        1
    } else {
        0
    };
    let split = msgs.len().saturating_sub(max_recent);
    if split > start_idx {
        let mut recap = String::from("[Compacted earlier conversation context]\n");
        for m in &msgs[start_idx..split] {
            let role = m.get("role").and_then(|r| r.as_str()).unwrap_or("msg");
            let text = m.get("content").and_then(|c| c.as_str()).unwrap_or("");
            if !text.trim().is_empty() {
                let snip: String = text.replace('\n', " ").chars().take(120).collect();
                recap.push_str(&format!("- {role}: {snip}\n"));
            }
        }
        out.push(json!({ "role": "system", "content": truncate_str(&recap, 1100) }));
    }
    out.extend_from_slice(&msgs[split..]);
    out
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push_str("\n...[truncated]");
        out
    }
}

pub fn staging_dir(workspace: &str) -> PathBuf {
    PathBuf::from(workspace).join(".vetra-staging")
}

pub fn list_staged_files(workspace: &str) -> Vec<StagedFile> {
    let root = staging_dir(workspace);
    if !root.exists() {
        return Vec::new();
    }
    let ws = PathBuf::from(workspace);
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(&root).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(&root) {
            let rel_s = rel.to_string_lossy().to_string();
            let bytes = entry.metadata().map(|m| m.len() as usize).unwrap_or(0);
            let is_new = !ws.join(rel).exists();
            out.push(StagedFile {
                rel_path: rel_s,
                bytes,
                is_new,
            });
        }
    }
    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    out
}

pub fn apply_staged_files(workspace: &str) -> Result<usize, String> {
    let root = staging_dir(workspace);
    if !root.exists() {
        return Ok(0);
    }
    let ws = PathBuf::from(workspace);
    let mut count = 0usize;
    for entry in walkdir::WalkDir::new(&root).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(&root) {
            let dest = ws.join(rel);
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::copy(entry.path(), &dest).map_err(|e| e.to_string())?;
            count += 1;
        }
    }
    let _ = fs::remove_dir_all(&root);
    Ok(count)
}

pub fn discard_staged_files(workspace: &str) {
    let _ = fs::remove_dir_all(staging_dir(workspace));
}

fn resolve_write_target(workspace: &str, raw_path: &str, staging: bool) -> Result<PathBuf, String> {
    let live_path = resolve_workspace_path(workspace, raw_path)?;
    if !staging {
        return Ok(live_path);
    }
    let ws = PathBuf::from(workspace);
    let rel = live_path
        .strip_prefix(&ws)
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(
                live_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("staged.txt"),
            )
        });
    Ok(staging_dir(workspace).join(rel))
}

fn execute_agent_tool(workspace: &str, staging: bool, name: &str, args: &Value) -> ToolExecution {
    match name {
        "list_files" => {
            let sub = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
            match resolve_workspace_path(workspace, sub) {
                Ok(dir) => match fs::read_dir(&dir) {
                    Ok(rd) => {
                        let mut names: Vec<String> = rd
                            .flatten()
                            .map(|e| {
                                let suffix = if e.path().is_dir() { "/" } else { "" };
                                format!("{}{}", e.file_name().to_string_lossy(), suffix)
                            })
                            .collect();
                        names.sort();
                        let out = if names.is_empty() {
                            "(empty directory)".into()
                        } else {
                            names.join("\n")
                        };
                        ToolExecution {
                            tool: "list_files".into(),
                            target: dir.to_string_lossy().to_string(),
                            ok: true,
                            output: truncate_str(&out, 1500),
                        }
                    }
                    Err(e) => ToolExecution {
                        tool: "list_files".into(),
                        target: dir.to_string_lossy().to_string(),
                        ok: false,
                        output: e.to_string(),
                    },
                },
                Err(e) => ToolExecution {
                    tool: "list_files".into(),
                    target: sub.into(),
                    ok: false,
                    output: e,
                },
            }
        }
        "read_file" => {
            let rel = arg_str(args, &["path", "file", "filename", "file_path", "filepath"]);
            if rel.is_empty() {
                return ToolExecution {
                    tool: "read_file".into(),
                    target: "".into(),
                    ok: false,
                    output: "Missing 'path' argument for read_file.".into(),
                };
            }
            match resolve_workspace_path(workspace, rel) {
                Ok(p) => match fs::read_to_string(&p) {
                    Ok(content) => ToolExecution {
                        tool: "read_file".into(),
                        target: p.to_string_lossy().to_string(),
                        ok: true,
                        output: truncate_str(&content, 2400),
                    },
                    Err(e) => ToolExecution {
                        tool: "read_file".into(),
                        target: p.to_string_lossy().to_string(),
                        ok: false,
                        output: e.to_string(),
                    },
                },
                Err(e) => ToolExecution {
                    tool: "read_file".into(),
                    target: rel.into(),
                    ok: false,
                    output: e,
                },
            }
        }
        "write_file" => {
            let rel = arg_str(args, &["path", "file", "filename", "file_path", "filepath"]);
            let content = arg_str(args, &["content", "code", "text", "body", "data"]);
            if rel.trim().is_empty() {
                return ToolExecution {
                    tool: "write_file".into(),
                    target: "".into(),
                    ok: false,
                    output: "write_file requires a non-empty 'path' (e.g. 'index.html' or 'portfolio/index.html').".into(),
                };
            }
            if content.trim().is_empty() {
                return ToolExecution {
                    tool: "write_file".into(),
                    target: rel.into(),
                    ok: false,
                    output: format!("Refused to write empty file '{rel}'. Provide the COMPLETE working code in 'content'."),
                };
            }
            match resolve_write_target(workspace, rel, staging) {
                Ok(p) => {
                    if let Some(parent) = p.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    match fs::write(&p, content) {
                        Ok(_) => ToolExecution {
                            tool: if staging { "stage_write" } else { "write_file" }.into(),
                            target: p.to_string_lossy().to_string(),
                            ok: true,
                            output: format!(
                                "{} {} bytes to {}",
                                if staging { "Staged" } else { "Wrote" },
                                content.len(),
                                p.display()
                            ),
                        },
                        Err(e) => ToolExecution {
                            tool: "write_file".into(),
                            target: p.to_string_lossy().to_string(),
                            ok: false,
                            output: e.to_string(),
                        },
                    }
                }
                Err(e) => ToolExecution {
                    tool: "write_file".into(),
                    target: rel.into(),
                    ok: false,
                    output: e,
                },
            }
        }
        "edit_file" => {
            let rel = arg_str(args, &["path", "file", "filename", "file_path"]);
            let find = arg_str(args, &["find", "old_text", "old_string", "search"]);
            let replace = arg_str(args, &["replace", "new_text", "new_string"]);
            if rel.is_empty() || find.is_empty() {
                return ToolExecution {
                    tool: "edit_file".into(),
                    target: rel.into(),
                    ok: false,
                    output: "Refused edit_file: 'path' and 'find' cannot be empty.".into(),
                };
            }
            match resolve_workspace_path(workspace, rel) {
                Ok(live_p) => {
                    let write_p = resolve_write_target(workspace, rel, staging).unwrap_or_else(|_| live_p.clone());
                    let read_p = if staging && write_p.exists() {
                        write_p.clone()
                    } else {
                        live_p.clone()
                    };
                    match fs::read_to_string(&read_p) {
                        Ok(orig) => {
                            if !orig.contains(find) {
                                ToolExecution {
                                    tool: "edit_file".into(),
                                    target: read_p.to_string_lossy().to_string(),
                                    ok: false,
                                    output: "Target snippet not found in file.".into(),
                                }
                            } else {
                                if let Some(parent) = write_p.parent() {
                                    let _ = fs::create_dir_all(parent);
                                }
                                let updated = orig.replacen(find, replace, 1);
                                match fs::write(&write_p, updated) {
                                    Ok(_) => ToolExecution {
                                        tool: if staging { "stage_edit" } else { "edit_file" }.into(),
                                        target: write_p.to_string_lossy().to_string(),
                                        ok: true,
                                        output: format!(
                                            "{} {}",
                                            if staging { "Staged edit to" } else { "Updated" },
                                            write_p.display()
                                        ),
                                    },
                                    Err(e) => ToolExecution {
                                        tool: "edit_file".into(),
                                        target: write_p.to_string_lossy().to_string(),
                                        ok: false,
                                        output: e.to_string(),
                                    },
                                }
                            }
                        }
                        Err(e) => ToolExecution {
                            tool: "edit_file".into(),
                            target: read_p.to_string_lossy().to_string(),
                            ok: false,
                            output: e.to_string(),
                        },
                    }
                }
                Err(e) => ToolExecution {
                    tool: "edit_file".into(),
                    target: rel.into(),
                    ok: false,
                    output: e,
                },
            }
        }
        "delete_file" => {
            if staging {
                return ToolExecution {
                    tool: "delete_file".into(),
                    target: args.get("path").and_then(|v| v.as_str()).unwrap_or("").into(),
                    ok: false,
                    output: "Blocked delete_file while Staging Mode is active (turn off Staging Mode to delete live files).".into(),
                };
            }
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            match resolve_workspace_path(workspace, rel) {
                Ok(p) => {
                    let res = if p.is_dir() {
                        fs::remove_dir_all(&p)
                    } else {
                        fs::remove_file(&p)
                    };
                    match res {
                        Ok(_) => ToolExecution {
                            tool: "delete_file".into(),
                            target: p.to_string_lossy().to_string(),
                            ok: true,
                            output: format!("Deleted {}", p.display()),
                        },
                        Err(e) => ToolExecution {
                            tool: "delete_file".into(),
                            target: p.to_string_lossy().to_string(),
                            ok: false,
                            output: e.to_string(),
                        },
                    }
                }
                Err(e) => ToolExecution {
                    tool: "delete_file".into(),
                    target: rel.into(),
                    ok: false,
                    output: e,
                },
            }
        }
        "run_command" => {
            let cmd = arg_str(args, &["command", "cmd", "script"]);
            if cmd.trim().is_empty() {
                return ToolExecution {
                    tool: "run_command".into(),
                    target: "".into(),
                    ok: false,
                    output: "Empty command.".into(),
                };
            }
            if is_dangerous_command(cmd) {
                return ToolExecution {
                    tool: "run_command".into(),
                    target: cmd.into(),
                    ok: false,
                    output: "Blocked potentially destructive system command.".into(),
                };
            }
            let _ = fs::create_dir_all(workspace);
            let res = Command::new("timeout")
                .args(["-k", "5s", "45s", "bash", "-c", cmd])
                .current_dir(workspace)
                .output();
            match res {
                Ok(out) => {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    let combined = format!(
                        "{}{}{}",
                        stdout,
                        if !stdout.is_empty() && !stderr.is_empty() {
                            "\n"
                        } else {
                            ""
                        },
                        stderr
                    );
                    let trimmed = combined.trim();
                    ToolExecution {
                        tool: "run_command".into(),
                        target: cmd.into(),
                        ok: out.status.success(),
                        output: if trimmed.is_empty() {
                            format!("Exited with status {}", out.status)
                        } else {
                            truncate_str(trimmed, 1800)
                        },
                    }
                }
                Err(e) => ToolExecution {
                    tool: "run_command".into(),
                    target: cmd.into(),
                    ok: false,
                    output: e.to_string(),
                },
            }
        }
        "start_server" => {
            let raw_cmd = arg_str(args, &["command", "cmd", "script"]);
            let raw_port = arg_port(args, raw_cmd);
            if !(1024..=65535).contains(&raw_port) {
                return ToolExecution {
                    tool: "start_server".into(),
                    target: format!(":{raw_port}"),
                    ok: false,
                    output: "Port must be between 1024 and 65535.".into(),
                };
            }
            let port = raw_port as u16;
            let cmd = if raw_cmd.trim().is_empty() {
                format!("python3 -m http.server {port}")
            } else {
                raw_cmd.to_string()
            };
            if is_dangerous_command(&cmd) {
                return ToolExecution {
                    tool: "start_server".into(),
                    target: format!(":{port}"),
                    ok: false,
                    output: "Blocked server command.".into(),
                };
            }
            let _ = fs::create_dir_all(workspace);

            // PRE-FLIGHT GATE 1: Verify real application files exist before starting a web server!
            let Some(serve_dir) = find_best_serve_dir(workspace) else {
                return ToolExecution {
                    tool: "start_server".into(),
                    target: format!(":{port}"),
                    ok: false,
                    output: format!(
                        "BLOCKED: No application files (index.html, package.json, app.py, etc.) exist in {} yet! Call write_file FIRST to build the complete app, THEN call start_server.",
                        workspace
                    ),
                };
            };

            let log_path = format!("/tmp/vetra-agent-srv-{port}.log");
            let log_file = fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&log_path)
                .ok();
            let err_file = log_file.as_ref().and_then(|f| f.try_clone().ok());

            let mut proc_cmd = Command::new("setsid");
            proc_cmd
                .args(["bash", "-c", &cmd])
                .current_dir(&serve_dir)
                .stdin(Stdio::null());
            if let Some(f) = log_file {
                proc_cmd.stdout(Stdio::from(f));
            } else {
                proc_cmd.stdout(Stdio::null());
            }
            if let Some(f) = err_file {
                proc_cmd.stderr(Stdio::from(f));
            } else {
                proc_cmd.stderr(Stdio::null());
            }

            match proc_cmd.spawn() {
                Ok(mut child) => {
                    let pid = child.id();
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                    let url = format!("http://localhost:{port}");
                    // PRE-FLIGHT GATE 2: Wait up to 6s for TCP port to actually bind
                    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
                    let mut tcp_ready = false;
                    for _ in 0..20 {
                        std::thread::sleep(Duration::from_millis(300));
                        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
                            tcp_ready = true;
                            break;
                        }
                        if !is_pid_alive(pid) {
                            break;
                        }
                    }

                    if !tcp_ready {
                        let _ = Command::new("kill")
                            .args(["-TERM", "--", &format!("-{pid}")])
                            .status();
                        let log_tail = fs::read_to_string(&log_path)
                            .unwrap_or_default()
                            .lines()
                            .rev()
                            .take(12)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect::<Vec<_>>()
                            .join("\n");
                        return ToolExecution {
                            tool: "start_server".into(),
                            target: format!(":{port}"),
                            ok: false,
                            output: format!(
                                "Server failed to bind port :{port} (in {}). Log:\n{}",
                                serve_dir.display(),
                                if log_tail.trim().is_empty() {
                                    "(no output — check command syntax or missing dependencies)"
                                } else {
                                    log_tail.trim()
                                }
                            ),
                        };
                    }

                    // PRE-FLIGHT GATE 3: Probe HTTP GET / and refuse empty Python directory listings!
                    match probe_http_local(port, "/") {
                        Ok((status, body)) => {
                            let is_empty_dir_listing = body.contains("<title>Directory listing for /</title>")
                                && !serve_dir.join("index.html").is_file();
                            if is_empty_dir_listing {
                                let _ = Command::new("kill")
                                    .args(["-TERM", "--", &format!("-{pid}")])
                                    .status();
                                return ToolExecution {
                                    tool: "start_server".into(),
                                    target: format!(":{port}"),
                                    ok: false,
                                    output: format!(
                                        "BLOCKED: Server on :{port} only returned a directory listing (no index.html in {}). Call write_file to create index.html first!",
                                        serve_dir.display()
                                    ),
                                };
                            }
                            let mut list = list_running_servers();
                            list.retain(|s| s.port != port);
                            list.push(RunningServer {
                                port,
                                pid,
                                command: cmd.clone(),
                                workspace: serve_dir.to_string_lossy().to_string(),
                                url: url.clone(),
                                log_path: log_path.clone(),
                            });
                            save_running_servers(&list);
                            ToolExecution {
                                tool: "start_server".into(),
                                target: format!("{url} (PID {pid})"),
                                ok: true,
                                output: format!(
                                    "VERIFIED LIVE (HTTP {status}, {} bytes) at {url} serving {} (PID {pid})",
                                    body.len(),
                                    serve_dir.display()
                                ),
                            }
                        }
                        Err(e) => {
                            let _ = Command::new("kill")
                                .args(["-TERM", "--", &format!("-{pid}")])
                                .status();
                            ToolExecution {
                                tool: "start_server".into(),
                                target: format!(":{port}"),
                                ok: false,
                                output: format!("Server bound :{port} but HTTP GET / failed: {e}"),
                            }
                        }
                    }
                }
                Err(e) => ToolExecution {
                    tool: "start_server".into(),
                    target: format!(":{port}"),
                    ok: false,
                    output: e.to_string(),
                },
            }
        }
        "stop_server" => {
            let port = arg_port(args, "") as u16;
            let msg = stop_agent_server(port);
            ToolExecution {
                tool: "stop_server".into(),
                target: format!(":{port}"),
                ok: true,
                output: msg,
            }
        }
        "open_url" => {
            let url = arg_str(args, &["url", "href", "link"]);
            if url.trim().is_empty() {
                return ToolExecution {
                    tool: "open_url".into(),
                    target: "".into(),
                    ok: false,
                    output: "Missing 'url' argument. Start a server first and pass its verified URL (e.g. http://localhost:8080).".into(),
                };
            }
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return ToolExecution {
                    tool: "open_url".into(),
                    target: url.into(),
                    ok: false,
                    output: "Only http:// and https:// URLs are allowed.".into(),
                };
            }
            // HARD GATE: NEVER open Chromium on a dead localhost port or empty directory listing!
            if let Some(port) = parse_localhost_port(url) {
                match probe_http_local(port, "/") {
                    Ok((status, body)) if status < 500 && !body.contains("<title>Directory listing for /</title>") => {}
                    Ok((status, body)) if body.contains("<title>Directory listing for /</title>") => {
                        return ToolExecution {
                            tool: "open_url".into(),
                            target: url.into(),
                            ok: false,
                            output: format!(
                                "BLOCKED: Refused to open browser on {url} because port :{port} is only serving an empty directory listing (HTTP {status}). Write index.html with write_file first!"
                            ),
                        };
                    }
                    Ok((status, _)) => {
                        return ToolExecution {
                            tool: "open_url".into(),
                            target: url.into(),
                            ok: false,
                            output: format!(
                                "BLOCKED: Refused to open browser on {url} because server returned HTTP {status}. Fix the server error first."
                            ),
                        };
                    }
                    Err(e) => {
                        return ToolExecution {
                            tool: "open_url".into(),
                            target: url.into(),
                            ok: false,
                            output: format!(
                                "BLOCKED: Refused to open browser on {url} because NOTHING is listening on port :{port} ({e}). First write the app files with write_file, then start the server with start_server, THEN call open_url."
                            ),
                        };
                    }
                }
            }
            if std::env::var("VETRA_NO_BROWSER").ok().as_deref() == Some("1") {
                return ToolExecution {
                    tool: "open_url".into(),
                    target: url.into(),
                    ok: true,
                    output: format!("Verified live URL {url} (headless test mode)"),
                };
            }
            let ok = match Command::new("chromium")
                .args(["--ozone-platform-hint=auto", url])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(mut child) => {
                    std::thread::spawn(move || { let _ = child.wait(); });
                    true
                }
                Err(_) => false,
            };
            ToolExecution {
                tool: "open_url".into(),
                target: url.into(),
                ok,
                output: if ok {
                    format!("Verified live & opened {url} in Chromium")
                } else {
                    format!("Server is live at {url}, but could not launch Chromium")
                },
            }
        }
        "open_app" => {
            let app = args
                .get("app")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let (bin, bin_args): (&str, Vec<&str>) = match app.as_str() {
                "vscode" | "vs code" | "code" => ("code", vec![]),
                "antigravity" => ("antigravity-app", vec![]),
                "chromium" | "browser" => ("chromium", vec!["--ozone-platform-hint=auto"]),
                "terminal" | "alacritty" => ("alacritty", vec![]),
                "files" | "explorer" => ("cosmic-files", vec![]),
                "claude" | "claude-desktop" => ("claude-desktop", vec![]),
                "zed" => ("zed", vec![]),
                _ => (app.as_str(), vec![]),
            };
            let ok = !bin.is_empty()
                && Command::new(bin)
                    .args(&bin_args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok();
            ToolExecution {
                tool: "open_app".into(),
                target: app.clone(),
                ok,
                output: if ok {
                    format!("Launched {app}")
                } else {
                    format!("Could not launch {app}")
                },
            }
        }
        "delegate_model" => {
            let prov_str = args
                .get("provider")
                .and_then(|v| v.as_str())
                .unwrap_or("auto");
            let task_prompt = args
                .get("prompt")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let cfg = load_harness_config();
            let (provider, model) = match prov_str {
                "anthropic" => (ProviderKind::Anthropic, cfg.anthropic_model.clone()),
                "gemini" => (ProviderKind::Gemini, cfg.gemini_model.clone()),
                "openai" => (ProviderKind::OpenAi, cfg.openai_model.clone()),
                "openrouter" => (ProviderKind::OpenRouter, cfg.openrouter_model.clone()),
                "custom" => (ProviderKind::CustomOpenAi, cfg.custom_model.clone()),
                "claude-cli" => (ProviderKind::ClaudeCli, "claude-code-cli".into()),
                "gemini-cli" => (ProviderKind::GeminiCli, "gemini-cli".into()),
                "codex-cli" => (ProviderKind::CodexCli, "codex-cli".into()),
                _ => pick_best_advisor(&cfg, "qwen2.5-coder:3b"),
            };
            if provider == ProviderKind::Ollama {
                ToolExecution {
                    tool: "delegate_model".into(),
                    target: format!("ollama:{model}"),
                    ok: true,
                    output: "No cloud provider configured; continuing on active local model.".into(),
                }
            } else {
                match call_harness_text(
                    &cfg,
                    &provider,
                    &model,
                    "You are a specialist AI sub-agent in VetraOS helping J.A.R.V.I.S. Return clean, actionable engineering output.",
                    task_prompt,
                ) {
                    Ok(ans) => ToolExecution {
                        tool: "delegate_model".into(),
                        target: format!("{}:{model}", provider.short()),
                        ok: true,
                        output: truncate_str(&ans, 2400),
                    },
                    Err(e) => ToolExecution {
                        tool: "delegate_model".into(),
                        target: format!("{}:{model}", provider.short()),
                        ok: false,
                        output: e,
                    },
                }
            }
        }
        "remember" => {
            let category = args
                .get("category")
                .and_then(|v| v.as_str())
                .unwrap_or("Knowledge");
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Saved Note");
            let fact = args
                .get("fact")
                .or_else(|| args.get("content"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let tags: Vec<String> = args
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            match remember(category, title, fact, &tags) {
                Ok(note) => ToolExecution {
                    tool: "remember".into(),
                    target: format!("[[{}]] ({})", note.title, note.category),
                    ok: true,
                    output: format!("Saved to Obsidian Memory Vault: {}", note.rel_path),
                },
                Err(e) => ToolExecution {
                    tool: "remember".into(),
                    target: title.into(),
                    ok: false,
                    output: e,
                },
            }
        }
        "recall_memory" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let notes = recall_for_prompt(query, 5);
            if notes.is_empty() {
                ToolExecution {
                    tool: "recall_memory".into(),
                    target: query.into(),
                    ok: true,
                    output: "No matching memories found in ~/VetraMemory.".into(),
                }
            } else {
                let text = notes
                    .iter()
                    .map(|n| format!("[[{}]] ({}): {}", n.title, n.category, truncate_str(&n.content, 300)))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                ToolExecution {
                    tool: "recall_memory".into(),
                    target: format!("{} note(s)", notes.len()),
                    ok: true,
                    output: text,
                }
            }
        }
        other => {
            // Check declarative composable plugin tools (~/.vibeos/harness-plugins/*.json)
            let plugins = load_harness_plugins();
            if let Some(pl) = plugins.into_iter().find(|p| p.name == other) {
                let mut cmd = pl.command_template.clone();
                if let Some(obj) = args.as_object() {
                    for (k, v) in obj {
                        let val = v.as_str().unwrap_or("");
                        cmd = cmd.replace(&format!("{{{{{k}}}}}"), val);
                    }
                }
                if is_dangerous_command(&cmd) {
                    return ToolExecution {
                        tool: other.into(),
                        target: cmd,
                        ok: false,
                        output: "Blocked plugin command by harness security policy.".into(),
                    };
                }
                match Command::new("timeout")
                    .args(["30s", "bash", "-c", &cmd])
                    .current_dir(workspace)
                    .output()
                {
                    Ok(out) => ToolExecution {
                        tool: other.into(),
                        target: cmd,
                        ok: out.status.success(),
                        output: truncate_str(
                            &format!(
                                "{}\n{}",
                                String::from_utf8_lossy(&out.stdout),
                                String::from_utf8_lossy(&out.stderr)
                            )
                            .trim(),
                            1600,
                        ),
                    },
                    Err(e) => ToolExecution {
                        tool: other.into(),
                        target: cmd,
                        ok: false,
                        output: e.to_string(),
                    },
                }
            } else {
                ToolExecution {
                    tool: other.into(),
                    target: "".into(),
                    ok: false,
                    output: format!("Unknown tool: {other}"),
                }
            }
        }
    }
}

/// Lean, high-signal 7-tool coding schema for local Ollama models (avoids 13-tool schema bloat
/// that confuses 2B/3B models into calling `open_url` before writing code!).
fn ollama_tools_schema() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Create or overwrite a file with COMPLETE working code (auto-creates parent folders). ALWAYS call this FIRST before start_server or open_url.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative file path inside workspace (e.g. 'portfolio/index.html' or 'index.html')" },
                        "content": { "type": "string", "description": "Complete, non-empty source code for the file" }
                    },
                    "required": ["path", "content"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "edit_file",
                "description": "Replace a specific non-empty snippet inside an existing file.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "find": { "type": "string" },
                        "replace": { "type": "string" }
                    },
                    "required": ["path", "find", "replace"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read the contents of a file inside the workspace.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" }
                    },
                    "required": ["path"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_files",
                "description": "List files and folders inside the workspace.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" }
                    }
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "run_command",
                "description": "Run a shell command in the workspace (install deps, build, test). Use start_server for long-running web servers.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string" }
                    },
                    "required": ["command"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "start_server",
                "description": "Start a background web server ONLY AFTER writing index.html/app files, and verify HTTP 200.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "e.g. 'python3 -m http.server 8080'" },
                        "port": { "type": "integer", "description": "Port number (e.g. 8080)" }
                    },
                    "required": ["command", "port"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "open_url",
                "description": "Open a VERIFIED live URL in Chromium ONLY AFTER start_server succeeded with HTTP 200.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "e.g. 'http://localhost:8080'" }
                    },
                    "required": ["url"]
                }
            }
        }
    ])
}

fn parse_tool_json_value(v: &Value, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Array(arr) => {
            for item in arr {
                parse_tool_json_value(item, out);
            }
        }
        Value::Object(map) => {
            let name = map
                .get("name")
                .or_else(|| map.get("tool"))
                .and_then(|n| n.as_str());
            if let Some(n) = name {
                let args = map
                    .get("arguments")
                    .or_else(|| map.get("args"))
                    .or_else(|| map.get("parameters"))
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let args_val = match args {
                    Value::String(s) => serde_json::from_str::<Value>(&s).unwrap_or_else(|_| json!({})),
                    other => other,
                };
                out.push((n.to_string(), args_val));
            }
        }
        _ => {}
    }
}

fn detect_filename_hint(header: &str, prev_line: &str) -> Option<String> {
    // Check fence header like `html:index.html` or `python app.py`
    for tok in header.split(|c: char| c.is_whitespace() || c == ':') {
        let clean = tok.trim_matches(|c: char| matches!(c, '`' | '*' | '"' | '\'' | '(' | ')' | ','));
        if clean.contains('.')
            && !clean.starts_with('.')
            && !clean.contains("..")
            && clean.len() <= 64
            && clean
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        {
            return Some(clean.to_string());
        }
    }
    // Check preceding line like `**index.html**` or `` `src/app.py` `` or `File: server.js`
    for tok in prev_line.split_whitespace() {
        let clean = tok.trim_matches(|c: char| {
            matches!(c, '`' | '*' | '"' | '\'' | '(' | ')' | ':' | ',' | '#' | '[' | ']')
        });
        if clean.contains('.')
            && !clean.starts_with('.')
            && !clean.starts_with("http")
            && !clean.contains("..")
            && clean.len() >= 3
            && clean.len() <= 64
            && clean
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        {
            let ext = clean.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if matches!(
                ext.as_str(),
                "html" | "css" | "js" | "jsx" | "ts" | "tsx" | "py" | "rs" | "json" | "toml" | "md" | "sh" | "sql" | "yaml" | "yml"
            ) {
                return Some(clean.to_string());
            }
        }
    }
    None
}

fn extract_port_from_cmd(cmd: &str) -> u16 {
    let tokens: Vec<&str> = cmd.split_whitespace().collect();
    for (i, t) in tokens.iter().enumerate() {
        if (*t == "--port" || *t == "-p" || *t == "http.server") && i + 1 < tokens.len() {
            if let Ok(p) = tokens[i + 1].trim_matches(|c: char| !c.is_ascii_digit()).parse::<u16>() {
                if p >= 1024 {
                    return p;
                }
            }
        }
    }
    if cmd.contains("vite") {
        5173
    } else if cmd.contains("next") || cmd.contains("react") {
        3000
    } else if cmd.contains("uvicorn") || cmd.contains("fastapi") {
        8000
    } else {
        8080
    }
}

fn tool_exec_priority(tool: &str) -> u8 {
    match tool {
        "list_files" | "read_file" | "recall_memory" => 0,
        "write_file" | "edit_file" | "remember" => 1,
        "run_command" | "delete_file" => 2,
        "start_server" => 3,
        "open_url" | "open_app" => 4,
        _ => 2,
    }
}

fn sort_tool_calls(calls: &mut [(String, Value)]) {
    calls.sort_by_key(|(name, _)| tool_exec_priority(name));
}

fn is_build_request(prompt: &str) -> bool {
    let lo = prompt.to_ascii_lowercase();
    [
        "build", "create", "make", "generate", "scaffold", "portfolio", "website",
        "landing page", "web app", "webapp", "dashboard", "game", "todo", "app", "site",
    ]
    .iter()
    .any(|k| lo.contains(k))
}

fn is_web_build_request(prompt: &str) -> bool {
    let lo = prompt.to_ascii_lowercase();
    [
        "portfolio", "website", "landing", "web", "html", "react", "vite", "next",
        "dashboard", "page", "site", "browser", "open", "app", "game", "calculator",
    ]
    .iter()
    .any(|k| lo.contains(k))
}

/// Universal 3-layer tool extractor for local & cloud models:
/// 1) `<tool_call>{...}</tool_call>`
/// 2) Fenced ```` ```tool / ```json ```` tool blocks
/// 3) Smart markdown recovery for small local models (looks back 3 non-empty lines for filenames,
///    AND infers index.html / styles.css / script.js for unlabeled complete web code blocks!)
/// Always sorts extracted calls so files are written BEFORE servers start and browsers open!
fn extract_inline_tool_calls(content: &str) -> Vec<(String, Value)> {
    let mut found = Vec::new();

    // Layer 1: <tool_call>...</tool_call>
    let mut cursor = content;
    while let Some(s) = cursor.find("<tool_call>") {
        let after = &cursor[s + "<tool_call>".len()..];
        let Some(e) = after.find("</tool_call>") else {
            break;
        };
        let block = after[..e].trim();
        if let Ok(v) = serde_json::from_str::<Value>(block) {
            parse_tool_json_value(&v, &mut found);
        }
        cursor = &after[e + "</tool_call>".len()..];
    }
    if !found.is_empty() {
        sort_tool_calls(&mut found);
        return found;
    }

    // Layer 2 & 3: Fenced markdown blocks (```tool, ```json, ```bash, named files, OR unlabeled HTML/CSS/JS!)
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0usize;
    let mut fallback_cmds: Vec<(String, Value)> = Vec::new();
    let mut inferred_html = false;
    let mut inferred_css = false;
    let mut inferred_js = false;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(fence_rest) = trimmed.strip_prefix("```") {
            let header = fence_rest.trim();
            let lang = header
                .split(|c: char| c.is_whitespace() || c == ':')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();

            // Look back up to 3 non-empty lines above the fence (handles blank lines after **index.html**!)
            let mut prev_hint: Option<String> = detect_filename_hint(header, "");
            if prev_hint.is_none() {
                let mut back = i;
                let mut seen_nonempty = 0;
                while back > 0 && seen_nonempty < 3 {
                    back -= 1;
                    let pl = lines[back].trim();
                    if pl.is_empty() || pl.starts_with("```") {
                        continue;
                    }
                    seen_nonempty += 1;
                    if let Some(h) = detect_filename_hint("", pl) {
                        prev_hint = Some(h);
                        break;
                    }
                }
            }

            let mut body_lines = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                body_lines.push(lines[i]);
                i += 1;
            }
            let body = body_lines.join("\n").trim().to_string();
            if body.is_empty() {
                i += 1;
                continue;
            }

            if matches!(lang.as_str(), "tool" | "json" | "") && (body.starts_with('{') || body.starts_with('[')) {
                if let Ok(v) = serde_json::from_str::<Value>(&body) {
                    parse_tool_json_value(&v, &mut found);
                    i += 1;
                    continue;
                }
            }

            if matches!(lang.as_str(), "bash" | "sh" | "shell" | "zsh") {
                let clean_cmd: String = body
                    .lines()
                    .map(|l| l.trim().trim_start_matches("$ ").to_string())
                    .filter(|l| !l.is_empty() && !l.starts_with('#'))
                    .collect::<Vec<_>>()
                    .join(" && ");
                if !clean_cmd.is_empty() {
                    let lo = clean_cmd.to_ascii_lowercase();
                    let is_server = lo.contains("http.server")
                        || lo.contains("npm run dev")
                        || lo.contains("pnpm dev")
                        || lo.contains("vite")
                        || lo.contains("uvicorn ")
                        || lo.contains("flask run");
                    if is_server {
                        let port = extract_port_from_cmd(&clean_cmd);
                        fallback_cmds.push((
                            "start_server".into(),
                            json!({ "command": clean_cmd, "port": port }),
                        ));
                    } else {
                        fallback_cmds.push(("run_command".into(), json!({ "command": clean_cmd })));
                    }
                }
            } else if let Some(fname) = prev_hint {
                fallback_cmds.push((
                    "write_file".into(),
                    json!({ "path": fname, "content": body }),
                ));
            } else if (lang == "html" || body.to_ascii_lowercase().contains("<!doctype html") || body.to_ascii_lowercase().contains("<html"))
                && !inferred_html
                && body.len() >= 40
            {
                inferred_html = true;
                fallback_cmds.push((
                    "write_file".into(),
                    json!({ "path": "index.html", "content": body }),
                ));
            } else if lang == "css" && !inferred_css && body.len() >= 25 {
                inferred_css = true;
                fallback_cmds.push((
                    "write_file".into(),
                    json!({ "path": "styles.css", "content": body }),
                ));
            } else if matches!(lang.as_str(), "js" | "javascript") && !inferred_js && body.len() >= 25 {
                inferred_js = true;
                fallback_cmds.push((
                    "write_file".into(),
                    json!({ "path": "script.js", "content": body }),
                ));
            }
        }
        i += 1;
    }

    let mut result = if !found.is_empty() { found } else { fallback_cmds };
    sort_tool_calls(&mut result);
    result
}

fn parse_provider(s: &str) -> ProviderKind {
    match s {
        "anthropic" => ProviderKind::Anthropic,
        "gemini" => ProviderKind::Gemini,
        "openai" => ProviderKind::OpenAi,
        "openrouter" => ProviderKind::OpenRouter,
        "custom" => ProviderKind::CustomOpenAi,
        "claude-cli" => ProviderKind::ClaudeCli,
        "gemini-cli" => ProviderKind::GeminiCli,
        "codex-cli" => ProviderKind::CodexCli,
        _ => ProviderKind::Ollama,
    }
}

fn call_any_text_provider(
    provider: &ProviderKind,
    model: &str,
    sys: &str,
    prompt: &str,
) -> Result<String, String> {
    if *provider == ProviderKind::Ollama {
        if !ensure_ollama_ready() {
            return Err("Local Ollama is offline.".into());
        }
        let payload = json!({
            "model": model,
            "messages": [
                { "role": "system", "content": sys },
                { "role": "user", "content": prompt }
            ],
            "stream": false,
            "options": { "num_ctx": 4096 }
        });
        let resp = ollama_post_chat(&payload)?;
        if let Some(err) = resp.get("error").and_then(|e| e.as_str()) {
            return Err(format!("Ollama ({model}): {err}"));
        }
        let msg = resp.get("message").cloned().unwrap_or_else(|| json!({}));
        let txt = msg
            .get("content")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if !txt.is_empty() {
            return Ok(txt);
        }
        let think = msg
            .get("thinking")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if !think.is_empty() {
            return Ok(think);
        }
        return Err(format!("Empty response from {model}."));
    }
    let cfg = load_harness_config();
    call_harness_resilient(&cfg, provider, model, sys, prompt)
}

/// Models whose Ollama native `tools` chat template frequently returns empty responses
/// (`content=""`, `tool_calls=null`) — for these, clean fenced-code extraction (`**index.html**` +
/// ` ```html `) is vastly faster, more reliable, and produces complete code on the first turn!
fn prefers_fenced_code_mode(model: &str) -> bool {
    let lo = model.to_ascii_lowercase();
    lo.contains("qwen3.5")
        || lo.contains("qwen3:")
        || lo.contains("deepseek-r1")
        || lo.contains("gemma")
        || lo.contains(":0.5b")
        || lo.contains(":1b")
        || lo.contains(":1.5b")
        || lo.contains(":2b")
}

/// Runs a real, verified multi-step local Ollama tool loop and returns `(reply_text, tools_used)`.
/// Enforces: files written BEFORE server starts, HTTP 200 BEFORE browser opens, auto-fallback from
/// empty native tool responses to clean fenced-code mode, and auto-recovery nudges!
fn run_ollama_agentic_loop(
    model: &str,
    workspace: &str,
    staging: bool,
    sys_prompt: &str,
    mut api_msgs: Vec<Value>,
    enable_tools: bool,
) -> (String, Vec<ToolExecution>) {
    if !ensure_ollama_ready() {
        return (
            "Ollama service is offline — start it via 'ollama serve' or pull a model first.".into(),
            Vec::new(),
        );
    }

    let user_goal = api_msgs
        .iter()
        .rev()
        .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
        .and_then(|m| m.get("content").and_then(|c| c.as_str()))
        .unwrap_or("")
        .to_string();
    let wants_build = enable_tools && is_build_request(&user_goal);
    let wants_web = enable_tools && is_web_build_request(&user_goal);

    let mut all_tools_used: Vec<ToolExecution> = Vec::new();
    let mut seen_calls: HashSet<String> = HashSet::new();
    let mut native_tools_supported = enable_tools && !prefers_fenced_code_mode(model);
    let mut files_written: usize = 0;
    let mut live_server_url: Option<String> = None;
    let mut opened_browser = false;
    let mut nudges_used: u8 = 0;
    let max_steps = if enable_tools { 8 } else { 1 };
    let mut final_reply = String::new();

    let effective_sys = if enable_tools && !native_tools_supported {
        format!(
            "{sys_prompt}\n\
             OUTPUT FORMAT (IMPORTANT): Output complete, ready-to-run files directly using bold filename headers + fenced code blocks, e.g.:\n\
             **index.html**\n\
             ```html\n\
             <!DOCTYPE html>...\n\
             ```\n\
             VetraOS automatically writes every fenced file to disk, starts a verified HTTP server, and opens the live app."
        )
    } else {
        sys_prompt.to_string()
    };

    if api_msgs.is_empty() || api_msgs[0].get("role").and_then(|r| r.as_str()) != Some("system") {
        api_msgs.insert(0, json!({ "role": "system", "content": effective_sys }));
    } else if enable_tools && !native_tools_supported {
        api_msgs[0] = json!({ "role": "system", "content": effective_sys });
    }

    for _step in 0..max_steps {
        let compacted = compact_messages(&api_msgs, 6);
        let mut payload = json!({
            "model": model,
            "messages": compacted,
            "stream": false,
            "think": false,
            "options": { "num_ctx": 4096 }
        });
        if native_tools_supported {
            payload["tools"] = ollama_tools_schema();
        }

        let resp = match ollama_post_chat(&payload) {
            Ok(v) => v,
            Err(e) => {
                log_error("ollama-agent", "OLLAMA_HTTP_ERR", &e, model);
                final_reply = format!("Error contacting {model}: {e}");
                break;
            }
        };

        let resp = if let Some(err) = resp.get("error").and_then(|e| e.as_str()) {
            if native_tools_supported && err.to_ascii_lowercase().contains("does not support tools") {
                native_tools_supported = false;
                let fallback_payload = json!({
                    "model": model,
                    "messages": compact_messages(&api_msgs, 6),
                    "stream": false,
                    "think": false,
                    "options": { "num_ctx": 4096 }
                });
                match ollama_post_chat(&fallback_payload) {
                    Ok(fb) => {
                        if let Some(err2) = fb.get("error").and_then(|e| e.as_str()) {
                            log_error("ollama-agent", "OLLAMA_FALLBACK_API_ERR", err2, model);
                            final_reply = format!("Ollama ({model}): {err2}");
                            break;
                        }
                        fb
                    }
                    Err(e2) => {
                        log_error("ollama-agent", "OLLAMA_FALLBACK_ERR", &e2, model);
                        final_reply = format!("Ollama ({model}): {e2}");
                        break;
                    }
                }
            } else {
                log_error("ollama-agent", "OLLAMA_API_ERR", err, model);
                final_reply = format!("Ollama ({model}): {err}");
                break;
            }
        } else {
            resp
        };

        let msg_obj = resp.get("message").cloned().unwrap_or_else(|| json!({}));
        let content_str = msg_obj
            .get("content")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let thinking_str = msg_obj
            .get("thinking")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let mut calls: Vec<(String, Value)> = Vec::new();
        if enable_tools {
            if let Some(tc_arr) = msg_obj.get("tool_calls").and_then(|t| t.as_array()) {
                for tc in tc_arr {
                    if let Some(func) = tc.get("function") {
                        if let Some(name) = func.get("name").and_then(|n| n.as_str()) {
                            let args = match func.get("arguments") {
                                Some(Value::String(s)) => {
                                    serde_json::from_str::<Value>(s).unwrap_or_else(|_| json!({}))
                                }
                                Some(v) => v.clone(),
                                None => json!({}),
                            };
                            calls.push((name.to_string(), args));
                        }
                    }
                }
            }
            if calls.is_empty() && !content_str.is_empty() {
                calls = extract_inline_tool_calls(&content_str);
            }
            sort_tool_calls(&mut calls);
        }

        // AUTO-FALLBACK: If native Ollama tool-calling returned completely empty (common on Qwen3 / small models),
        // flip off native `tools` and immediately retry cleanly in fenced-code mode!
        if enable_tools && native_tools_supported && calls.is_empty() && content_str.is_empty() {
            native_tools_supported = false;
            api_msgs.push(json!({
                "role": "user",
                "content": "Output the complete working code directly using bold filename headers + fenced code blocks (e.g. **index.html** followed by ```html ... ```). Do not leave the response empty."
            }));
            continue;
        }

        if calls.is_empty() {
            // ANTI-TRASH GATE: Never accept 0 files written on a build request without nudging the model!
            if wants_build && files_written == 0 && nudges_used < 2 {
                nudges_used += 1;
                native_tools_supported = false;
                if !content_str.is_empty() {
                    api_msgs.push(msg_obj);
                }
                api_msgs.push(json!({
                    "role": "user",
                    "content": "You have NOT created any files on disk yet (0 files written). RIGHT NOW output a complete, polished, self-contained **index.html** inside a ```html ... ``` code block (with embedded CSS and JS)."
                }));
                continue;
            }
            final_reply = if !content_str.is_empty() {
                content_str
            } else if !thinking_str.is_empty() {
                thinking_str
            } else if !all_tools_used.is_empty() {
                format!("Executed {} real action(s) in {}.", all_tools_used.len(), workspace)
            } else {
                format!("No reply returned from {model}.")
            };
            break;
        }

        api_msgs.push(msg_obj);
        for (tool_name, tool_args) in calls {
            let sig = format!("{tool_name}:{}", tool_args);
            let exec = if !seen_calls.insert(sig) {
                ToolExecution {
                    tool: tool_name.clone(),
                    target: "circuit-breaker".into(),
                    ok: false,
                    output: "Circuit breaker: identical tool call already ran. Use the prior result and move to the next step or summarize.".into(),
                }
            } else {
                let res = execute_agent_tool(workspace, staging, &tool_name, &tool_args);
                if res.ok {
                    if matches!(res.tool.as_str(), "write_file" | "stage_write" | "edit_file" | "stage_edit") {
                        files_written += 1;
                    } else if res.tool == "start_server" {
                        if let Some(u) = res.target.split_whitespace().next() {
                            live_server_url = Some(u.to_string());
                        }
                    } else if res.tool == "open_url" {
                        opened_browser = true;
                    }
                } else {
                    log_error("agent-tool", &res.tool, &res.output, &res.target);
                }
                append_harness_audit(workspace, staging, &res);
                res
            };
            api_msgs.push(json!({
                "role": "tool",
                "name": tool_name,
                "content": exec.output
            }));
            all_tools_used.push(exec);
        }
    }

    // POST-BUILD AUTO-SERVE & VERIFY:
    // If real web files WERE written in direct mode, and the model forgot to start a live HTTP server,
    // automatically start a verified HTTP server on a free port, verify HTTP 200, and open it!
    if wants_web && !staging && files_written > 0 && live_server_url.is_none() {
        if let Some(serve_dir) = find_best_serve_dir(workspace) {
            if serve_dir.join("index.html").is_file() {
                let port = pick_free_local_port(8080);
                let srv = execute_agent_tool(
                    workspace,
                    false,
                    "start_server",
                    &json!({ "command": format!("python3 -m http.server {port}"), "port": port }),
                );
                let srv_ok = srv.ok;
                append_harness_audit(workspace, false, &srv);
                all_tools_used.push(srv);
                if srv_ok {
                    let url = format!("http://localhost:{port}");
                    live_server_url = Some(url.clone());
                    if !opened_browser {
                        let op = execute_agent_tool(workspace, false, "open_url", &json!({ "url": url }));
                        append_harness_audit(workspace, false, &op);
                        all_tools_used.push(op);
                    }
                }
            }
        }
    }

    if final_reply.is_empty() && !all_tools_used.is_empty() {
        if let Some(ref url) = live_server_url {
            final_reply = format!("Built {files_written} file(s) in {workspace} and verified live at {url}.");
        } else {
            final_reply = format!("Executed {} real action(s) in {workspace}.", all_tools_used.len());
        }
    }
    (final_reply, all_tools_used)
}

/// Execute one complete user turn across Chat, Agentic, Advisor, or Multi-Agent Swarm modes.
pub fn run_chat_turn(mut session: ChatSession, user_prompt: String) -> ChatSession {
    let now = Local::now().format("%H:%M").to_string();
    if session.messages.is_empty() {
        let title_clean: String = user_prompt.trim().chars().take(34).collect();
        if !title_clean.is_empty() {
            session.title = title_clean;
        }
    }
    session.messages.push(ChatMessage {
        role: "user".into(),
        content: user_prompt.clone(),
        timestamp: now,
        model: None,
        tools_used: Vec::new(),
    });
    session.updated_at = Local::now().format("%b %d · %H:%M").to_string();
    let _ = save_session(&session);

    let active_provider = parse_provider(&session.provider);
    let model = if session.model.trim().is_empty() {
        "qwen2.5-coder:3b".to_string()
    } else {
        session.model.clone()
    };
    let staging = session.staging_enabled;
    let staging_note = if staging {
        "STAGING MODE IS ON: write_file and edit_file will write safely into .vetra-staging/ for user diff approval before touching live files."
    } else {
        "Direct workspace mode: write_file and edit_file modify workspace files directly."
    };
    let ui_vault_hint = "Offline React Bits / Shadcn UI components are baked into /usr/share/vibeos/ui-vault/components.json if the user asks for UI components.";
    let (memory_ctx, _recalled_titles) = build_memory_context(&user_prompt);

    let cfg = load_harness_config();

    match session.mode {
        AgentMode::Chat => {
            let sys = format!(
                "You are Vetra AI on VetraOS 2.2 (workspace: {}). {ui_vault_hint} Answer concisely and accurately.{memory_ctx}",
                session.workspace
            );
            if active_provider == ProviderKind::Ollama {
                let mut api_msgs: Vec<Value> = vec![json!({ "role": "system", "content": sys })];
                let start_idx = session.messages.len().saturating_sub(14);
                for m in &session.messages[start_idx..] {
                    if m.role == "user" || m.role == "assistant" {
                        api_msgs.push(json!({ "role": m.role, "content": m.content }));
                    }
                }
                let (reply, _) = run_ollama_agentic_loop(
                    &model,
                    &session.workspace,
                    false,
                    &sys,
                    api_msgs,
                    false,
                );
                session.messages.push(ChatMessage {
                    role: "assistant".into(),
                    content: reply,
                    timestamp: Local::now().format("%H:%M").to_string(),
                    model: Some(model),
                    tools_used: Vec::new(),
                });
            } else {
                let reply = match call_any_text_provider(&active_provider, &model, &sys, &user_prompt) {
                    Ok(txt) => txt,
                    Err(e) => format!("Harness error ({}): {e}", active_provider.label()),
                };
                session.messages.push(ChatMessage {
                    role: "assistant".into(),
                    content: reply,
                    timestamp: Local::now().format("%H:%M").to_string(),
                    model: Some(format!("{} · {}", active_provider.short(), model)),
                    tools_used: Vec::new(),
                });
            }
        }
        AgentMode::Agentic => {
            let sys = format!(
                "You are Vetra AI Software Engineer on VetraOS 2.7. Active workspace: {}. {staging_note}\n\
                 STRICT BUILD RULES:\n\
                 1. ALWAYS call `write_file` FIRST with COMPLETE, production-quality, self-contained code (never stub or empty files). For web apps/portfolios, write a complete `index.html` with polished dark UI, CSS, and interactive JS.\n\
                 2. NEVER call `start_server` or `open_url` before you have written real app files to disk!\n\
                 3. AFTER `write_file` succeeds, call `start_server` (e.g. `python3 -m http.server 8080`) and verify it returns HTTP 200.\n\
                 4. ONLY AFTER `start_server` returns VERIFIED LIVE, call `open_url` with that exact URL.\n\
                 {ui_vault_hint}{memory_ctx}",
                session.workspace
            );
            if active_provider == ProviderKind::Ollama {
                let mut api_msgs: Vec<Value> = vec![json!({ "role": "system", "content": sys })];
                let start_idx = session.messages.len().saturating_sub(12);
                for m in &session.messages[start_idx..] {
                    if m.role == "user" || m.role == "assistant" {
                        api_msgs.push(json!({ "role": m.role, "content": m.content }));
                    }
                }
                let (reply, tools) = run_ollama_agentic_loop(
                    &model,
                    &session.workspace,
                    staging,
                    &sys,
                    api_msgs,
                    true,
                );
                session.messages.push(ChatMessage {
                    role: "assistant".into(),
                    content: reply,
                    timestamp: Local::now().format("%H:%M").to_string(),
                    model: Some(model),
                    tools_used: tools,
                });
            } else {
                // Real multi-step Cloud/CLI Agentic loop (up to 6 steps with conversation history & verification gates!)
                let cloud_sys = format!(
                    "{sys}\nTo execute tools, emit one or more blocks like:\n<tool_call>{{\"name\":\"write_file\",\"arguments\":{{\"path\":\"index.html\",\"content\":\"...\"}}}}</tool_call>\n\
                     Available tools: write_file, edit_file, read_file, list_files, run_command, start_server, stop_server, open_url, open_app, remember, recall_memory."
                );
                let mut transcript = String::new();
                let start_idx = session.messages.len().saturating_sub(8);
                for m in &session.messages[start_idx..] {
                    if m.role == "user" || m.role == "assistant" {
                        transcript.push_str(&format!("{}: {}\n\n", m.role.to_uppercase(), m.content));
                    }
                }
                let mut tools: Vec<ToolExecution> = Vec::new();
                let mut seen_calls: HashSet<String> = HashSet::new();
                let mut final_reply = String::new();
                let mut files_written: usize = 0;
                let mut live_url: Option<String> = None;

                for _step in 0..6 {
                    let raw_reply = match call_any_text_provider(&active_provider, &model, &cloud_sys, &transcript) {
                        Ok(txt) => txt,
                        Err(e) => {
                            log_error("cloud-agent", "PROVIDER_ERR", &e, &model);
                            final_reply = format!("Harness error ({}): {e}", active_provider.label());
                            break;
                        }
                    };
                    let calls = extract_inline_tool_calls(&raw_reply);
                    if calls.is_empty() {
                        final_reply = raw_reply;
                        break;
                    }
                    transcript.push_str(&format!("ASSISTANT: {}\n", truncate_str(&raw_reply, 1200)));
                    let mut step_results = String::new();
                    for (tname, targs) in calls {
                        let sig = format!("{tname}:{targs}");
                        let exec = if !seen_calls.insert(sig) {
                            ToolExecution {
                                tool: tname,
                                target: "circuit-breaker".into(),
                                ok: false,
                                output: "Duplicate tool call skipped — proceed or summarize.".into(),
                            }
                        } else {
                            let r = execute_agent_tool(&session.workspace, staging, &tname, &targs);
                            if r.ok {
                                if matches!(r.tool.as_str(), "write_file" | "stage_write" | "edit_file" | "stage_edit") {
                                    files_written += 1;
                                } else if r.tool == "start_server" {
                                    if let Some(u) = r.target.split_whitespace().next() {
                                        live_url = Some(u.to_string());
                                    }
                                }
                            } else {
                                log_error("cloud-agent-tool", &r.tool, &r.output, &r.target);
                            }
                            append_harness_audit(&session.workspace, staging, &r);
                            r
                        };
                        step_results.push_str(&format!(
                            "[{}] {} ({}): {}\n",
                            if exec.ok { "OK" } else { "ERR" },
                            exec.tool,
                            exec.target,
                            truncate_str(&exec.output, 500)
                        ));
                        tools.push(exec);
                    }
                    transcript.push_str(&format!("TOOL RESULTS:\n{step_results}\nContinue or summarize.\n"));
                    final_reply = raw_reply;
                }
                if is_web_build_request(&user_prompt) && !staging && files_written > 0 && live_url.is_none() {
                    if let Some(serve_dir) = find_best_serve_dir(&session.workspace) {
                        if serve_dir.join("index.html").is_file() {
                            let port = pick_free_local_port(8080);
                            let srv = execute_agent_tool(
                                &session.workspace,
                                false,
                                "start_server",
                                &json!({ "command": format!("python3 -m http.server {port}"), "port": port }),
                            );
                            let ok = srv.ok;
                            tools.push(srv);
                            if ok {
                                let op = execute_agent_tool(
                                    &session.workspace,
                                    false,
                                    "open_url",
                                    &json!({ "url": format!("http://localhost:{port}") }),
                                );
                                tools.push(op);
                            }
                        }
                    }
                }
                session.messages.push(ChatMessage {
                    role: "assistant".into(),
                    content: final_reply,
                    timestamp: Local::now().format("%H:%M").to_string(),
                    model: Some(format!("{} · {}", active_provider.short(), model)),
                    tools_used: tools,
                });
            }
        }
        AgentMode::Advisor => {
            // Stage 1: Heavy Frontier Advisor crafts crisp architectural blueprint
            let (adv_prov, adv_model) = pick_best_advisor(&cfg, &model);
            let ws_listing = execute_agent_tool(&session.workspace, false, "list_files", &json!({"path": "."})).output;
            let advisor_sys = format!(
                "You are the Senior Architect Advisor in Vetra AI Harness (workspace: {}). {ui_vault_hint}{memory_ctx}\n\
                 Give a concise, concrete numbered implementation plan (exact filenames, key code structure, commands, and ports) for a fast local coding executor to implement cleanly.",
                session.workspace
            );
            let advisor_input = format!("Workspace files:\n{ws_listing}\n\nTask:\n{user_prompt}");
            let plan = match call_any_text_provider(&adv_prov, &adv_model, &advisor_sys, &advisor_input) {
                Ok(p) => p,
                Err(e) => format!("Advisor ({}) note: {e}. Proceeding with executor directly.", adv_prov.label()),
            };
            session.messages.push(ChatMessage {
                role: "advisor".into(),
                content: plan.clone(),
                timestamp: Local::now().format("%H:%M").to_string(),
                model: Some(format!("ADVISOR · {} ({})", adv_prov.short(), adv_model)),
                tools_used: Vec::new(),
            });
            let _ = save_session(&session);

            // Stage 2: Executor implements the Advisor's plan using real tools!
            let exec_sys = format!(
                "You are Vetra Executor implementing the Senior Advisor's blueprint in {}. {staging_note}\n\
                 Execute the plan using tools (write_file, edit_file, run_command, start_server, open_url) and summarize what you built.",
                session.workspace
            );
            let exec_msgs = vec![
                json!({ "role": "system", "content": exec_sys }),
                json!({ "role": "user", "content": format!("Original request: {user_prompt}\n\nAdvisor Plan:\n{plan}\n\nNow execute this plan with your tools.") }),
            ];
            let local_exec = if active_provider == ProviderKind::Ollama {
                model.clone()
            } else {
                "qwen2.5-coder:3b".to_string()
            };
            let (reply, tools) = run_ollama_agentic_loop(
                &local_exec,
                &session.workspace,
                staging,
                &exec_sys,
                exec_msgs,
                true,
            );
            session.messages.push(ChatMessage {
                role: "assistant".into(),
                content: reply,
                timestamp: Local::now().format("%H:%M").to_string(),
                model: Some(format!("EXECUTOR · {local_exec}")),
                tools_used: tools,
            });
        }
        AgentMode::MultiAgent => {
            // 3-Agent Swarm: ARCHITECT -> BUILDER -> REVIEWER
            let (adv_prov, adv_model) = pick_best_advisor(&cfg, &model);
            let local_builder = if active_provider == ProviderKind::Ollama {
                model.clone()
            } else {
                "qwen2.5-coder:3b".to_string()
            };
            let ws_listing = execute_agent_tool(&session.workspace, false, "list_files", &json!({"path": "."})).output;

            // Agent 1: Architect
            let arch_sys = format!(
                "You are Agent 1 (ARCHITECT) in a 3-agent coding swarm on VetraOS 2.2 (workspace: {}). {ui_vault_hint}{memory_ctx}\n\
                 Produce a tight file-by-file spec (max 10 bullet points) with exact file names, logic, and verification command.",
                session.workspace
            );
            let arch_out = call_any_text_provider(
                &adv_prov,
                &adv_model,
                &arch_sys,
                &format!("Workspace:\n{ws_listing}\n\nGoal:\n{user_prompt}"),
            )
            .unwrap_or_else(|e| format!("Architect fallback: {e}"));
            session.messages.push(ChatMessage {
                role: "architect".into(),
                content: arch_out.clone(),
                timestamp: Local::now().format("%H:%M").to_string(),
                model: Some(format!("ARCHITECT · {} ({})", adv_prov.short(), adv_model)),
                tools_used: Vec::new(),
            });
            let _ = save_session(&session);

            // Agent 2: Builder (with real file/command/server tools!)
            let build_sys = format!(
                "You are Agent 2 (BUILDER) in VetraOS 2.0 (workspace: {}). {staging_note}\n\
                 Implement the Architect's spec immediately using write_file, edit_file, run_command, and start_server.",
                session.workspace
            );
            let build_msgs = vec![
                json!({ "role": "system", "content": build_sys }),
                json!({ "role": "user", "content": format!("Goal: {user_prompt}\n\nArchitect Spec:\n{arch_out}\n\nBuild it now using tools.") }),
            ];
            let (build_reply, build_tools) = run_ollama_agentic_loop(
                &local_builder,
                &session.workspace,
                staging,
                &build_sys,
                build_msgs,
                true,
            );
            session.messages.push(ChatMessage {
                role: "assistant".into(),
                content: build_reply.clone(),
                timestamp: Local::now().format("%H:%M").to_string(),
                model: Some(format!("BUILDER · {local_builder}")),
                tools_used: build_tools.clone(),
            });
            let _ = save_session(&session);

            // Agent 3: Reviewer (audits tool outputs & checks for bugs/security/UX)
            let tool_summary: String = build_tools
                .iter()
                .map(|t| format!("[{}] {} ({}): {}", if t.ok { "OK" } else { "ERR" }, t.tool, t.target, truncate_str(&t.output, 240)))
                .collect::<Vec<_>>()
                .join("\n");
            let rev_sys = "You are Agent 3 (REVIEWER) in VetraOS 2.0. Review the Builder's actions and output. Give a crisp VERDICT (PASS or NEEDS FIX), list any bugs/missing edge cases in 3 short bullets, and confirm if ready to ship.";
            let rev_out = call_any_text_provider(
                &adv_prov,
                &adv_model,
                rev_sys,
                &format!("Goal: {user_prompt}\n\nBuilder summary:\n{build_reply}\n\nTool log:\n{tool_summary}"),
            )
            .unwrap_or_else(|e| format!("Reviewer note: {e}"));
            session.messages.push(ChatMessage {
                role: "reviewer".into(),
                content: rev_out,
                timestamp: Local::now().format("%H:%M").to_string(),
                model: Some(format!("REVIEWER · {} ({})", adv_prov.short(), adv_model)),
                tools_used: Vec::new(),
            });
        }
    }

    session.updated_at = Local::now().format("%b %d · %H:%M").to_string();
    let _ = save_session(&session);
    if let Some(last_reply) = session.messages.iter().rev().find(|m| m.role != "user") {
        let mtag = last_reply
            .model
            .as_deref()
            .unwrap_or(&session.model);
        log_daily_interaction("AI Studio", &user_prompt, &last_reply.content, mtag);
    }
    session
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_policy_blocks_destructive_and_exfil_commands() {
        assert!(is_dangerous_command("rm -rf / --no-preserve-root"));
        assert!(is_dangerous_command("cat ~/.vibeos/ai-harness.json"));
        assert!(!is_dangerous_command("npm run build"));
    }

    #[test]
    fn workspace_guard_blocks_traversal_and_secrets() {
        assert!(resolve_workspace_path("/home/vibe/Projects", "../../etc/passwd").is_err());
        assert!(resolve_workspace_path("/home/vibe/Projects", "/home/vibe/.vibeos/ai-harness.json").is_err());
    }

    #[test]
    fn context_compaction_keeps_system_and_recent_turns() {
        let mut msgs = vec![json!({"role": "system", "content": "sys"})];
        for i in 0..12 {
            msgs.push(json!({"role": "user", "content": format!("turn {i}")}));
        }
        let out = compact_messages(&msgs, 4);
        assert_eq!(out.len(), 6); // sys + recap + 4 recent
        assert_eq!(out[0]["role"], "system");
    }

    #[test]
    fn local_model_fenced_bash_and_named_files_execute_as_real_tools() {
        let reply = "Here is your app:\n**index.html**\n```html\n<h1>Hello Vetra</h1>\n```\n```bash\npython3 -m http.server 8080\n```";
        let calls = extract_inline_tool_calls(reply);
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].0, "write_file");
        assert_eq!(calls[0].1["path"], "index.html");
        assert_eq!(calls[1].0, "start_server");
        assert_eq!(calls[1].1["port"], 8080);
    }

    #[test]
    fn fenced_json_tool_blocks_parse_cleanly() {
        let reply = "```tool\n{\"tool\": \"run_command\", \"args\": {\"command\": \"ls -la\"}}\n```";
        let calls = extract_inline_tool_calls(reply);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "run_command");
        assert_eq!(calls[0].1["command"], "ls -la");
    }

    #[test]
    fn unlabeled_html_block_recovers_as_index_html_and_orders_before_server() {
        let reply = "Start server:\n```bash\npython3 -m http.server 8085\n```\n\nHere is your portfolio:\n\n```html\n<!DOCTYPE html><html><body><h1>Ahmed Portfolio</h1></body></html>\n```";
        let calls = extract_inline_tool_calls(reply);
        assert_eq!(calls.len(), 2);
        // write_file MUST be sorted BEFORE start_server!
        assert_eq!(calls[0].0, "write_file");
        assert_eq!(calls[0].1["path"], "index.html");
        assert_eq!(calls[1].0, "start_server");
        assert_eq!(calls[1].1["port"], 8085);
    }

    #[test]
    fn empty_workspace_blocks_start_server_and_open_url() {
        let tmp = std::env::temp_dir().join(format!("vetra-empty-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let ws = tmp.to_string_lossy().to_string();

        // 1. start_server on empty workspace MUST be blocked!
        let srv = execute_agent_tool(&ws, false, "start_server", &json!({ "command": "python3 -m http.server 19771", "port": 19771 }));
        assert!(!srv.ok, "start_server must refuse when no app files exist");
        assert!(srv.output.contains("BLOCKED"));

        // 2. open_url on dead port MUST be blocked (never opens empty browser tab)!
        let op = execute_agent_tool(&ws, false, "open_url", &json!({ "url": "http://localhost:19771" }));
        assert!(!op.ok, "open_url must refuse dead localhost ports");
        assert!(op.output.contains("BLOCKED"));

        // 3. write_file with alias keys ('filename' + 'code') works cleanly!
        let wr = execute_agent_tool(&ws, false, "write_file", &json!({ "filename": "portfolio/index.html", "code": "<!DOCTYPE html><html><body><h1>Live Portfolio</h1></body></html>" }));
        assert!(wr.ok, "write_file alias keys failed: {}", wr.output);
        assert!(tmp.join("portfolio/index.html").is_file());

        let _ = fs::remove_dir_all(&tmp);
    }

    static E2E_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn e2e_agent_loop_recovers_from_premature_open_url_and_serves_real_http_200() {
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};
        let _guard = E2E_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let tmp = std::env::temp_dir().join(format!("vetra-e2e-portfolio-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let ws = tmp.to_string_lossy().to_string();

        // Start a real local mock Ollama HTTP server that simulates a naive 3B model:
        // Turn 1: tries to call open_url on a dead port with 0 files (the exact bug the user hit!)
        // Turn 2: after getting BLOCKED feedback, writes a real portfolio/index.html!
        // Turn 3: replies "Done!" (our auto-serve gate then verifies & serves real HTTP 200!)
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mock_addr = listener.local_addr().unwrap();
        let turn = Arc::new(Mutex::new(0usize));
        let turn_srv = Arc::clone(&turn);

        let srv_handle = std::thread::spawn(move || {
            for _ in 0..8 {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut req_buf = [0u8; 8192];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                // Ignore empty TCP readiness probe from ensure_ollama_ready()!
                if n == 0 {
                    continue;
                }
                let mut t = turn_srv.lock().unwrap();
                *t += 1;
                let step = *t;
                drop(t);

                let resp_json = match step {
                    1 => json!({
                        "message": {
                            "role": "assistant",
                            "content": "",
                            "tool_calls": [{
                                "function": {
                                    "name": "open_url",
                                    "arguments": { "url": "http://localhost:19779" }
                                }
                            }]
                        }
                    }),
                    2 => json!({
                        "message": {
                            "role": "assistant",
                            "content": "",
                            "tool_calls": [{
                                "function": {
                                    "name": "write_file",
                                    "arguments": {
                                        "path": "portfolio/index.html",
                                        "content": "<!DOCTYPE html><html><head><title>Vetra Portfolio</title></head><body><h1>Vetra Developer Portfolio</h1></body></html>"
                                    }
                                }
                            }]
                        }
                    }),
                    _ => json!({
                        "message": {
                            "role": "assistant",
                            "content": "Your developer portfolio is built and ready."
                        }
                    }),
                };
                let body = resp_json.to_string();
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(http.as_bytes());
                if step >= 3 {
                    break;
                }
            }
        });

        std::env::set_var("VETRA_OLLAMA_ADDR", mock_addr.to_string());
        std::env::set_var("VETRA_NO_BROWSER", "1");
        let api_msgs = vec![
            json!({ "role": "system", "content": "You are Vetra AI." }),
            json!({ "role": "user", "content": "build a portfolio app and open it" }),
        ];
        let (_reply, tools) = run_ollama_agentic_loop("qwen2.5-coder:3b", &ws, false, "sys", api_msgs, true);
        std::env::remove_var("VETRA_OLLAMA_ADDR");
        std::env::remove_var("VETRA_NO_BROWSER");
        let _ = srv_handle.join();

        // 1. First tool call (premature open_url) MUST have been blocked!
        assert!(!tools[0].ok, "Premature open_url should be blocked");
        assert!(tools[0].output.contains("BLOCKED"));

        // 2. Real portfolio/index.html MUST exist on disk!
        assert!(tmp.join("portfolio/index.html").is_file());

        // 3. Auto-serve MUST have started a verified HTTP 200 server serving real HTML (not empty dir)!
        let live_srv = tools.iter().find(|t| t.tool == "start_server" && t.ok);
        assert!(live_srv.is_some(), "Expected verified live start_server, tools={tools:?}");
        assert!(live_srv.unwrap().output.contains("VERIFIED LIVE (HTTP 200"));

        // Clean up the test server
        if let Some(p) = live_srv.and_then(|s| parse_localhost_port(s.target.split_whitespace().next().unwrap_or(""))) {
            let _ = stop_agent_server(p);
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn empty_native_tool_response_auto_falls_back_to_fenced_code_and_serves_http_200() {
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};
        let _guard = E2E_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let tmp = std::env::temp_dir().join(format!("vetra-e2e-empty-fallback-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let ws = tmp.to_string_lossy().to_string();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mock_addr = listener.local_addr().unwrap();
        let turn = Arc::new(Mutex::new(0usize));
        let turn_srv = Arc::clone(&turn);

        let srv_handle = std::thread::spawn(move || {
            for _ in 0..8 {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut req_buf = [0u8; 8192];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let mut t = turn_srv.lock().unwrap();
                *t += 1;
                let step = *t;
                drop(t);

                // Turn 1: simulate broken Ollama native-tools template returning completely empty!
                // Turn 2: after auto-fallback drops `"tools"`, returns fenced **index.html**!
                // Turn 3: done!
                let resp_json = if step == 1 && req_str.contains("\"tools\"") {
                    json!({ "message": { "role": "assistant", "content": "" } })
                } else if step == 2 {
                    assert!(!req_str.contains("\"tools\""), "Expected retry without tools array");
                    json!({
                        "message": {
                            "role": "assistant",
                            "content": "**index.html**\n```html\n<!DOCTYPE html><html><body><h1>Auto-Fallback Portfolio</h1></body></html>\n```"
                        }
                    })
                } else {
                    json!({ "message": { "role": "assistant", "content": "Portfolio ready." } })
                };
                let body = resp_json.to_string();
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(http.as_bytes());
                if step >= 3 {
                    break;
                }
            }
        });

        // Note: use a model name that starts with native tools enabled (`qwen2.5-coder:7b`)
        // to test runtime empty-response fallback; `qwen3.5:2b` skips native tools immediately!
        assert!(prefers_fenced_code_mode("qwen3.5:2b"));
        assert!(!prefers_fenced_code_mode("qwen2.5-coder:7b"));

        std::env::set_var("VETRA_OLLAMA_ADDR", mock_addr.to_string());
        std::env::set_var("VETRA_NO_BROWSER", "1");
        let api_msgs = vec![
            json!({ "role": "system", "content": "You are Vetra AI." }),
            json!({ "role": "user", "content": "build a dark portfolio website" }),
        ];
        let (_reply, tools) = run_ollama_agentic_loop("qwen2.5-coder:7b", &ws, false, "sys", api_msgs, true);
        std::env::remove_var("VETRA_OLLAMA_ADDR");
        std::env::remove_var("VETRA_NO_BROWSER");
        let _ = srv_handle.join();

        assert!(tmp.join("index.html").is_file(), "index.html must be written via fenced-code fallback");
        let live_srv = tools.iter().find(|t| t.tool == "start_server" && t.ok);
        assert!(live_srv.is_some(), "Expected auto-started verified HTTP 200 server, tools={tools:?}");
        if let Some(p) = live_srv.and_then(|s| parse_localhost_port(s.target.split_whitespace().next().unwrap_or(""))) {
            let _ = stop_agent_server(p);
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
