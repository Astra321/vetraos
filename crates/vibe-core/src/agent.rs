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

fn ensure_ollama_ready() -> bool {
    let addr: SocketAddr = "127.0.0.1:11434".parse().unwrap();
    if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
        return true;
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
    let addr: SocketAddr = "127.0.0.1:11434".parse().unwrap();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|_| "Could not connect to Ollama on 127.0.0.1:11434".to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let body = payload.to_string();
    let req = format!(
        "POST /api/chat HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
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
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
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
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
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
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let find = args.get("find").and_then(|v| v.as_str()).unwrap_or("");
            let replace = args.get("replace").and_then(|v| v.as_str()).unwrap_or("");
            if find.is_empty() {
                return ToolExecution {
                    tool: "edit_file".into(),
                    target: rel.into(),
                    ok: false,
                    output: "Refused edit_file: 'find' snippet cannot be empty.".into(),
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
            let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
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
            let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
            let raw_port = args.get("port").and_then(|v| v.as_u64()).unwrap_or(8080);
            if !(1024..=65535).contains(&raw_port) {
                return ToolExecution {
                    tool: "start_server".into(),
                    target: format!(":{raw_port}"),
                    ok: false,
                    output: "Port must be between 1024 and 65535.".into(),
                };
            }
            let port = raw_port as u16;
            if cmd.trim().is_empty() || is_dangerous_command(cmd) {
                return ToolExecution {
                    tool: "start_server".into(),
                    target: format!(":{port}"),
                    ok: false,
                    output: "Invalid or blocked server command.".into(),
                };
            }
            let _ = fs::create_dir_all(workspace);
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
                .args(["bash", "-c", cmd])
                .current_dir(workspace)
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
                    // Wait briefly for server port to open
                    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
                    let mut ready = false;
                    for _ in 0..10 {
                        std::thread::sleep(Duration::from_millis(300));
                        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
                            ready = true;
                            break;
                        }
                    }
                    let mut list = list_running_servers();
                    list.retain(|s| s.port != port);
                    list.push(RunningServer {
                        port,
                        pid,
                        command: cmd.into(),
                        workspace: workspace.into(),
                        url: url.clone(),
                        log_path: log_path.clone(),
                    });
                    save_running_servers(&list);
                    ToolExecution {
                        tool: "start_server".into(),
                        target: format!("{url} (PID {pid})"),
                        ok: true,
                        output: if ready {
                            format!("Server is LIVE at {url} (PID {pid}, log: {log_path})")
                        } else {
                            format!("Server started in background (PID {pid}) targeting {url} — check {log_path} if still warming up.")
                        },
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
            let port = args.get("port").and_then(|v| v.as_u64()).unwrap_or(8080) as u16;
            let msg = stop_agent_server(port);
            ToolExecution {
                tool: "stop_server".into(),
                target: format!(":{port}"),
                ok: true,
                output: msg,
            }
        }
        "open_url" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("http://localhost:8080");
            let ok = Command::new("chromium")
                .args(["--ozone-platform-hint=auto", url])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok();
            ToolExecution {
                tool: "open_url".into(),
                target: url.into(),
                ok,
                output: if ok {
                    format!("Opened {url} in Chromium")
                } else {
                    format!("Failed to open {url}")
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

fn ollama_tools_schema() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "list_files",
                "description": "List files and folders inside the workspace or a subdirectory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative or absolute directory path (default '.')" }
                    }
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
                        "path": { "type": "string", "description": "Path to file" }
                    },
                    "required": ["path"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Create or overwrite a file with the given content (auto-creates parent folders).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative or absolute file path" },
                        "content": { "type": "string", "description": "Full file content to write" }
                    },
                    "required": ["path", "content"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "edit_file",
                "description": "Replace a specific snippet inside an existing file.",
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
                "name": "delete_file",
                "description": "Delete a file or directory inside the workspace.",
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
                "name": "run_command",
                "description": "Run a shell command in the workspace (install packages, git, build, run scripts). Use start_server for long-running servers.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "Bash command to run" }
                    },
                    "required": ["command"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "start_server",
                "description": "Start a long-running background dev server (e.g. python3 -m http.server 8080, npm run dev) and return its localhost URL.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "Server start command" },
                        "port": { "type": "integer", "description": "Port number the server listens on" }
                    },
                    "required": ["command", "port"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "stop_server",
                "description": "Stop a running background server by port number.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "port": { "type": "integer" }
                    },
                    "required": ["port"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "open_url",
                "description": "Open a localhost or web URL in Chromium.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string" }
                    },
                    "required": ["url"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "open_app",
                "description": "Launch a VetraOS desktop application (vscode, antigravity, chromium, terminal, files, claude, zed).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "app": { "type": "string" }
                    },
                    "required": ["app"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "delegate_model",
                "description": "Delegate a hard architecture, design, or coding sub-task to another connected AI model in Vetra Harness (anthropic, gemini, openai, openrouter, claude-cli, gemini-cli, codex-cli, or auto).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "provider": { "type": "string", "description": "Provider name or 'auto' for strongest connected model" },
                        "prompt": { "type": "string", "description": "Clear engineering prompt for the specialist model" }
                    },
                    "required": ["prompt"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "remember",
                "description": "Save a permanent long-term memory note into the user's Obsidian Memory Vault (~/VetraMemory/) with wikilinks and tags.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "category": { "type": "string", "description": "Profile | Preferences | Projects | People | Knowledge" },
                        "title": { "type": "string", "description": "Short note title (becomes an Obsidian [[wikilink]])" },
                        "fact": { "type": "string", "description": "The fact, preference, decision, or technical detail to remember permanently" }
                    },
                    "required": ["category", "title", "fact"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "recall_memory",
                "description": "Search the user's Obsidian long-term Memory Vault (~/VetraMemory/) for past facts, preferences, or project notes.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" }
                    },
                    "required": ["query"]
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

/// Universal 3-layer tool extractor for local & cloud models:
/// 1) `<tool_call>{...}</tool_call>`
/// 2) Fenced ```` ```tool / ```json ```` tool blocks
/// 3) Direct execution fallback for small local models that print ```` ```bash ```` commands or named file blocks!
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
        return found;
    }

    // Layer 2 & 3: Fenced markdown blocks (```tool, ```json, ```bash, or named files!)
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0usize;
    let mut fallback_cmds: Vec<(String, Value)> = Vec::new();
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(fence_rest) = trimmed.strip_prefix("```") {
            let header = fence_rest.trim();
            let lang = header
                .split(|c: char| c.is_whitespace() || c == ':')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let prev_line = if i > 0 { lines[i - 1].trim() } else { "" };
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
                // Skip obvious placeholder comments-only blocks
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
            } else if let Some(fname) = detect_filename_hint(header, prev_line) {
                fallback_cmds.push((
                    "write_file".into(),
                    json!({ "path": fname, "content": body }),
                ));
            }
        }
        i += 1;
    }

    if !found.is_empty() {
        found
    } else {
        fallback_cmds
    }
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

/// Runs a multi-step local Ollama tool loop and returns `(reply_text, tools_used)`.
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

    let mut all_tools_used: Vec<ToolExecution> = Vec::new();
    let mut seen_calls: HashSet<String> = HashSet::new();
    let mut native_tools_supported = enable_tools;
    let max_steps = if enable_tools { 8 } else { 1 };
    let mut final_reply = String::new();

    if api_msgs.is_empty() || api_msgs[0].get("role").and_then(|r| r.as_str()) != Some("system") {
        api_msgs.insert(0, json!({ "role": "system", "content": sys_prompt }));
    }

    for step in 0..max_steps {
        let compacted = compact_messages(&api_msgs, 6);
        let mut payload = json!({
            "model": model,
            "messages": compacted,
            "stream": false,
            "options": { "num_ctx": 8192 }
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
                    "options": { "num_ctx": 8192 }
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
        }

        if calls.is_empty() {
            // If step 0 produced no tool calls at all in Agentic mode, give the model 1 sharp nudge if it looks like a build/code request
            if enable_tools && step == 0 && all_tools_used.is_empty() && content_str.contains("```") {
                api_msgs.push(msg_obj);
                api_msgs.push(json!({
                    "role": "user",
                    "content": "Execute the files and commands now by calling write_file or run_command tools directly (or wrap commands in a ```bash block and files with their filename like ```html:index.html)."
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
                    output: "Circuit breaker: identical tool call already ran. Use the prior result and proceed to the next step or summarize.".into(),
                }
            } else {
                let res = execute_agent_tool(workspace, staging, &tool_name, &tool_args);
                if !res.ok {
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

    if final_reply.is_empty() && !all_tools_used.is_empty() {
        final_reply = "Finished executing tool steps.".into();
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
                "You are Vetra AI Agent running on VetraOS 2.2 with real filesystem, shell, multi-model, and Obsidian Memory Vault tools. Active workspace: {}. {staging_note} {ui_vault_hint} \
                 ACTUALLY CALL THE TOOLS (write_file, edit_file, list_files, read_file, run_command, start_server, stop_server, open_url, open_app, delegate_model, remember, recall_memory) instead of just printing code blocks.{memory_ctx}",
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
                // Cloud/CLI model emits <tool_call> JSON instructions -> executed locally by Vetra Harness!
                let cloud_sys = format!(
                    "{sys}\nTo execute tools, emit one or more blocks like:\n<tool_call>{{\"name\":\"write_file\",\"arguments\":{{\"path\":\"index.html\",\"content\":\"...\"}}}}</tool_call>\n\
                     Available tools: list_files, read_file, write_file, edit_file, delete_file, run_command, start_server, stop_server, open_url."
                );
                let raw_reply = match call_any_text_provider(&active_provider, &model, &cloud_sys, &user_prompt) {
                    Ok(txt) => txt,
                    Err(e) => format!("Harness error ({}): {e}", active_provider.label()),
                };
                let calls = extract_inline_tool_calls(&raw_reply);
                let mut tools = Vec::new();
                for (tname, targs) in calls {
                    tools.push(execute_agent_tool(&session.workspace, staging, &tname, &targs));
                }
                session.messages.push(ChatMessage {
                    role: "assistant".into(),
                    content: raw_reply,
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
}
