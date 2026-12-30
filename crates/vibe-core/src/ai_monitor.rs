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
    let harness_cfg = crate::harness::load_harness_config();
    let mut snap = AiRadarSnapshot {
        anthropic_key: !harness_cfg.anthropic_key.trim().is_empty(),
        gemini_key: !harness_cfg.gemini_key.trim().is_empty(),
        openai_key: !harness_cfg.openai_key.trim().is_empty(),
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
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"));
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

/// Decodes raw HTTP/1.1 bytes (plain or `Transfer-Encoding: chunked`) into a UTF-8 `String`
/// without ever slicing a `&str` mid-character.
pub fn decode_http_bytes(raw: &[u8]) -> Option<String> {
    let hdr_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let headers = String::from_utf8_lossy(&raw[..hdr_end]).to_lowercase();
    let body = &raw[hdr_end + 4..];

    if !headers.contains("transfer-encoding: chunked") {
        return Some(String::from_utf8_lossy(body).into_owned());
    }

    let mut out: Vec<u8> = Vec::with_capacity(body.len());
    let mut rem = body;
    while !rem.is_empty() {
        let Some(crlf) = rem.windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&rem[..crlf]);
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(size_hex, 16) else {
            break;
        };
        if chunk_len == 0 {
            break;
        }
        let after_size = &rem[crlf + 2..];
        if after_size.len() < chunk_len {
            out.extend_from_slice(after_size);
            break;
        }
        out.extend_from_slice(&after_size[..chunk_len]);
        rem = &after_size[chunk_len..];
        if rem.starts_with(b"\r\n") {
            rem = &rem[2..];
        }
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

fn ollama_get(path: &str) -> Option<Value> {
    let addr: SocketAddr = "127.0.0.1:11434".parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(200)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(900)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));

    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let body = decode_http_bytes(&buf)?;
    let json_start = body.find('{')?;
    let json_end = body.rfind('}')?;
    if json_start > json_end {
        return None;
    }
    serde_json::from_str(&body[json_start..=json_end]).ok()
}
