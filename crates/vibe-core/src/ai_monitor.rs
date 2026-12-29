use serde_json::Value;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct OllamaModel {
    pub name: String,
    pub size_gb: f32,
    pub loaded: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AiRadarSnapshot {
    pub anthropic_key: bool,
    pub gemini_key: bool,
    pub openai_key: bool,
    pub ollama_online: bool,
    pub ollama_models: Vec<OllamaModel>,
    pub claude_sessions_found: usize,
    pub active_local_model: Option<String>,
}

/// Zero-dependency live AI & local Ollama monitor (uses raw std TcpStream on localhost:11434).
pub fn sample_ai_radar() -> AiRadarSnapshot {
    let mut snap = AiRadarSnapshot {
        anthropic_key: std::env::var("ANTHROPIC_API_KEY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false),
        gemini_key: std::env::var("GEMINI_API_KEY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false),
        openai_key: std::env::var("OPENAI_API_KEY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false),
        ..Default::default()
    };

    // Check Ollama running models (/api/ps) and installed models (/api/tags)
    let mut loaded_names = Vec::new();
    if let Some(ps_json) = ollama_get("/api/ps") {
        snap.ollama_online = true;
        if let Some(arr) = ps_json.get("models").and_then(|m| m.as_array()) {
            for item in arr {
                if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                    loaded_names.push(name.to_string());
                }
            }
        }
        snap.active_local_model = loaded_names.first().cloned();
    }

    if let Some(tags_json) = ollama_get("/api/tags") {
        snap.ollama_online = true;
        if let Some(arr) = tags_json.get("models").and_then(|m| m.as_array()) {
            for item in arr {
                if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                    let size_bytes = item.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
                    let size_gb = (size_bytes as f32) / (1024.0 * 1024.0 * 1024.0);
                    let loaded = loaded_names.iter().any(|l| l == name);
                    snap.ollama_models.push(OllamaModel {
                        name: name.to_string(),
                        size_gb,
                        loaded,
                    });
                }
            }
        }
    }

    // Count local Claude Code session transcripts in ~/.claude/projects
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));
    let claude_projects = home.join(".claude").join("projects");
    if claude_projects.exists() {
        snap.claude_sessions_found = WalkDir::new(claude_projects)
            .max_depth(3)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_type().is_file()
                    && e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        .map(|x| x == "jsonl")
                        .unwrap_or(false)
            })
            .count();
    }

    snap
}

fn ollama_get(path: &str) -> Option<Value> {
    let addr: SocketAddr = "127.0.0.1:11434".parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(120)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(180)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(120)));

    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = String::new();
    let _ = stream.read_to_string(&mut buf);
    let (_, body) = buf.split_once("\r\n\r\n")?;
    // Handle chunked or plain JSON body
    let json_start = body.find('{')?;
    let json_end = body.rfind('}')?;
    serde_json::from_str(&body[json_start..=json_end]).ok()
}
