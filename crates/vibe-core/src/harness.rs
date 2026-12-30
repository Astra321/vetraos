use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::diagnostics::log_error;
use crate::vibe_home;

/// Declarative composable plugin tool loaded from `~/.vibeos/harness-plugins/*.json`
/// (inspired by DeepSeek Harness's "Everything is a plugin" architecture).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessPluginTool {
    pub name: String,
    pub description: String,
    pub command_template: String, // e.g. "rg -n {{query}} ."
    #[serde(default = "default_plugin_enabled")]
    pub enabled: bool,
}

fn default_plugin_enabled() -> bool {
    true
}

pub fn harness_plugins_dir() -> PathBuf {
    let dir = vibe_home().join("harness-plugins");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_harness_plugins() -> Vec<HarnessPluginTool> {
    let dir = harness_plugins_dir();
    let mut plugins = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(tool) = serde_json::from_str::<HarnessPluginTool>(&raw) {
                        if tool.enabled && !tool.name.trim().is_empty() {
                            plugins.push(tool);
                        }
                    }
                }
            }
        }
    }
    plugins
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ProviderKind {
    Ollama,
    Anthropic,
    Gemini,
    OpenAi,
    OpenRouter,
    CustomOpenAi,
    ClaudeCli,
    GeminiCli,
    CodexCli,
}

impl ProviderKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Ollama => "Ollama (Local GPU)",
            Self::Anthropic => "Anthropic Claude",
            Self::Gemini => "Google Gemini",
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter (200+)",
            Self::CustomOpenAi => "Custom OpenAI API",
            Self::ClaudeCli => "Claude Code CLI",
            Self::GeminiCli => "Gemini CLI",
            Self::CodexCli => "Codex CLI",
        }
    }

    pub fn short(&self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
            Self::CustomOpenAi => "custom",
            Self::ClaudeCli => "claude-cli",
            Self::GeminiCli => "gemini-cli",
            Self::CodexCli => "codex-cli",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiHarnessConfig {
    #[serde(default)]
    pub anthropic_key: String,
    #[serde(default = "default_anthropic_model")]
    pub anthropic_model: String,
    #[serde(default)]
    pub gemini_key: String,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    #[serde(default)]
    pub openai_key: String,
    #[serde(default = "default_openai_model")]
    pub openai_model: String,
    #[serde(default)]
    pub openrouter_key: String,
    #[serde(default = "default_openrouter_model")]
    pub openrouter_model: String,
    #[serde(default)]
    pub custom_base_url: String,
    #[serde(default)]
    pub custom_key: String,
    #[serde(default)]
    pub custom_model: String,
    #[serde(default)]
    pub advisor_provider: String, // e.g. "anthropic", "gemini", "openai", "openrouter", "ollama"
    #[serde(default)]
    pub advisor_model: String,
}

fn default_anthropic_model() -> String {
    "claude-sonnet-4-20250514".into()
}
fn default_gemini_model() -> String {
    "gemini-2.5-flash".into()
}
fn default_openai_model() -> String {
    "gpt-4.1-mini".into()
}
fn default_openrouter_model() -> String {
    "anthropic/claude-sonnet-4".into()
}

impl Default for AiHarnessConfig {
    fn default() -> Self {
        Self {
            anthropic_key: std::env::var("ANTHROPIC_API_KEY").unwrap_or_default(),
            anthropic_model: default_anthropic_model(),
            gemini_key: std::env::var("GEMINI_API_KEY").unwrap_or_default(),
            gemini_model: default_gemini_model(),
            openai_key: std::env::var("OPENAI_API_KEY").unwrap_or_default(),
            openai_model: default_openai_model(),
            openrouter_key: std::env::var("OPENROUTER_API_KEY").unwrap_or_default(),
            openrouter_model: default_openrouter_model(),
            custom_base_url: "https://api.groq.com/openai/v1".into(),
            custom_key: String::new(),
            custom_model: "llama-3.3-70b-versatile".into(),
            advisor_provider: "auto".into(),
            advisor_model: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HarnessModelOption {
    pub provider: ProviderKind,
    pub model_id: String,
    pub display: String,
    pub connected: bool,
}

pub fn harness_config_path() -> PathBuf {
    let dir = vibe_home();
    let _ = fs::create_dir_all(&dir);
    dir.join("ai-harness.json")
}

pub fn load_harness_config() -> AiHarnessConfig {
    let path = harness_config_path();
    let mut cfg: AiHarnessConfig = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if cfg.anthropic_key.is_empty() {
        cfg.anthropic_key = std::env::var("ANTHROPIC_API_KEY").unwrap_or_default();
    }
    if cfg.gemini_key.is_empty() {
        cfg.gemini_key = std::env::var("GEMINI_API_KEY").unwrap_or_default();
    }
    if cfg.openai_key.is_empty() {
        cfg.openai_key = std::env::var("OPENAI_API_KEY").unwrap_or_default();
    }
    if cfg.openrouter_key.is_empty() {
        cfg.openrouter_key = std::env::var("OPENROUTER_API_KEY").unwrap_or_default();
    }
    cfg
}

fn write_secret_file(path: &PathBuf, content: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| e.to_string())?;
        f.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(not(unix))]
    {
        fs::write(path, content).map_err(|e| e.to_string())
    }
}

pub fn save_harness_config(cfg: &AiHarnessConfig) -> Result<(), String> {
    let path = harness_config_path();
    let raw = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    write_secret_file(&path, &raw)?;
    // Also write ~/.vibeos/ai-env.sh (sourced by .bashrc) so Claude Code, OpenCode, Aider, VS Code share keys!
    let env_path = vibe_home().join("ai-env.sh");
    let mut lines = vec!["# Auto-generated by Vetra AI Harness".to_string()];
    if !cfg.anthropic_key.trim().is_empty() {
        lines.push(format!("export ANTHROPIC_API_KEY='{}'", cfg.anthropic_key.trim().replace('\'', "")));
    }
    if !cfg.gemini_key.trim().is_empty() {
        lines.push(format!("export GEMINI_API_KEY='{}'", cfg.gemini_key.trim().replace('\'', "")));
    }
    if !cfg.openai_key.trim().is_empty() {
        lines.push(format!("export OPENAI_API_KEY='{}'", cfg.openai_key.trim().replace('\'', "")));
    }
    if !cfg.openrouter_key.trim().is_empty() {
        lines.push(format!("export OPENROUTER_API_KEY='{}'", cfg.openrouter_key.trim().replace('\'', "")));
    }
    let _ = write_secret_file(&env_path, &(lines.join("\n") + "\n"));
    Ok(())
}

pub fn cli_available(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Lists all ready cloud, CLI, and local model targets across the user's connected AI Harness.
pub fn list_harness_models(cfg: &AiHarnessConfig, ollama_models: &[String]) -> Vec<HarnessModelOption> {
    let mut list = Vec::new();
    for m in ollama_models {
        list.push(HarnessModelOption {
            provider: ProviderKind::Ollama,
            model_id: m.clone(),
            display: format!("Local · {m}"),
            connected: true,
        });
    }
    if !cfg.anthropic_key.trim().is_empty() {
        list.push(HarnessModelOption {
            provider: ProviderKind::Anthropic,
            model_id: cfg.anthropic_model.clone(),
            display: format!("Claude · {}", cfg.anthropic_model),
            connected: true,
        });
    }
    if !cfg.gemini_key.trim().is_empty() {
        list.push(HarnessModelOption {
            provider: ProviderKind::Gemini,
            model_id: cfg.gemini_model.clone(),
            display: format!("Gemini · {}", cfg.gemini_model),
            connected: true,
        });
    }
    if !cfg.openai_key.trim().is_empty() {
        list.push(HarnessModelOption {
            provider: ProviderKind::OpenAi,
            model_id: cfg.openai_model.clone(),
            display: format!("OpenAI · {}", cfg.openai_model),
            connected: true,
        });
    }
    if !cfg.openrouter_key.trim().is_empty() {
        list.push(HarnessModelOption {
            provider: ProviderKind::OpenRouter,
            model_id: cfg.openrouter_model.clone(),
            display: format!("OpenRouter · {}", cfg.openrouter_model),
            connected: true,
        });
    }
    if !cfg.custom_key.trim().is_empty() && !cfg.custom_base_url.trim().is_empty() {
        list.push(HarnessModelOption {
            provider: ProviderKind::CustomOpenAi,
            model_id: cfg.custom_model.clone(),
            display: format!("Custom · {}", cfg.custom_model),
            connected: true,
        });
    }
    if cli_available("claude") {
        list.push(HarnessModelOption {
            provider: ProviderKind::ClaudeCli,
            model_id: "claude-code-cli".into(),
            display: "Claude Code Subscription CLI".into(),
            connected: true,
        });
    }
    if cli_available("gemini") {
        list.push(HarnessModelOption {
            provider: ProviderKind::GeminiCli,
            model_id: "gemini-cli".into(),
            display: "Gemini Subscription CLI".into(),
            connected: true,
        });
    }
    if cli_available("codex") {
        list.push(HarnessModelOption {
            provider: ProviderKind::CodexCli,
            model_id: "codex-cli".into(),
            display: "Codex Subscription CLI".into(),
            connected: true,
        });
    }
    list
}

/// Calls any connected Cloud API or CLI subscription harness using `curl` (TLS native, zero extra Rust TLS deps!).
pub fn call_harness_text(
    cfg: &AiHarnessConfig,
    provider: &ProviderKind,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, String> {
    match provider {
        ProviderKind::Anthropic => {
            if cfg.anthropic_key.trim().is_empty() {
                return Err("Anthropic API key not connected in AI Harness.".into());
            }
            let payload = json!({
                "model": model,
                "max_tokens": 2048,
                "system": system_prompt,
                "messages": [{ "role": "user", "content": user_prompt }]
            });
            let resp = curl_post_json(
                "https://api.anthropic.com/v1/messages",
                &[
                    ("x-api-key", cfg.anthropic_key.trim()),
                    ("anthropic-version", "2023-06-01"),
                ],
                &payload,
            )?;
            if let Some(err) = resp.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
                return Err(format!("Anthropic: {err}"));
            }
            let joined: String = resp
                .get("content")
                .and_then(|c| c.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter(|item| item.get("type").and_then(|t| t.as_str()) != Some("thinking"))
                        .filter_map(|item| item.get("text").and_then(|t| t.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default()
                .trim()
                .to_string();
            if joined.is_empty() {
                Err("Empty response from Anthropic.".into())
            } else {
                Ok(joined)
            }
        }
        ProviderKind::Gemini => {
            if cfg.gemini_key.trim().is_empty() {
                return Err("Gemini API key not connected in AI Harness.".into());
            }
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
                model
            );
            let payload = json!({
                "systemInstruction": { "parts": [{ "text": system_prompt }] },
                "contents": [{ "role": "user", "parts": [{ "text": user_prompt }] }]
            });
            let resp = curl_post_json(&url, &[("x-goog-api-key", cfg.gemini_key.trim())], &payload)?;
            if let Some(err) = resp.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
                return Err(format!("Gemini: {err}"));
            }
            let joined: String = resp
                .get("candidates")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .and_then(|c| c.get("content"))
                .and_then(|c| c.get("parts"))
                .and_then(|p| p.as_array())
                .map(|parts| {
                    parts
                        .iter()
                        .filter(|p| !p.get("thought").and_then(|t| t.as_bool()).unwrap_or(false))
                        .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default()
                .trim()
                .to_string();
            if joined.is_empty() {
                Err("Empty response from Gemini.".into())
            } else {
                Ok(joined)
            }
        }
        ProviderKind::OpenAi | ProviderKind::OpenRouter | ProviderKind::CustomOpenAi => {
            let (url, key) = match provider {
                ProviderKind::OpenAi => (
                    "https://api.openai.com/v1/chat/completions".to_string(),
                    cfg.openai_key.trim().to_string(),
                ),
                ProviderKind::OpenRouter => (
                    "https://openrouter.ai/api/v1/chat/completions".to_string(),
                    cfg.openrouter_key.trim().to_string(),
                ),
                ProviderKind::CustomOpenAi => (
                    format!(
                        "{}/chat/completions",
                        cfg.custom_base_url.trim().trim_end_matches('/')
                    ),
                    cfg.custom_key.trim().to_string(),
                ),
                _ => unreachable!(),
            };
            if key.is_empty() {
                return Err(format!("{} API key not connected.", provider.label()));
            }
            let auth = format!("Bearer {key}");
            let payload = json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            });
            let resp = curl_post_json(&url, &[("Authorization", &auth)], &payload)?;
            if let Some(err) = resp.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
                return Err(format!("{}: {err}", provider.label()));
            }
            resp.get("choices")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(|t| t.as_str())
                .map(|s| s.trim().to_string())
                .ok_or_else(|| format!("Empty response from {}.", provider.label()))
        }
        ProviderKind::ClaudeCli => run_cli_prompt("claude", &["-p"], system_prompt, user_prompt),
        ProviderKind::GeminiCli => run_cli_prompt("gemini", &["-p"], system_prompt, user_prompt),
        ProviderKind::CodexCli => run_cli_prompt("codex", &["exec"], system_prompt, user_prompt),
        ProviderKind::Ollama => Err("Use local Ollama chat loop for Ollama provider.".into()),
    }
}

fn curl_post_json(url: &str, headers: &[(&str, &str)], payload: &Value) -> Result<Value, String> {
    use std::io::Write;
    use std::process::Stdio;
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time",
        "90",
        "-X",
        "POST",
        url,
        "-H",
        "Content-Type: application/json",
    ]);
    for (k, v) in headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    cmd.args(["--data-binary", "@-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| format!("curl failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.to_string().as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("curl wait failed: {e}"))?;
    let body = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if body.is_empty() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Empty response from provider".into()
        } else {
            err
        });
    }
    let preview: String = body.chars().take(180).collect();
    serde_json::from_str::<Value>(&body)
        .map_err(|e| format!("Invalid JSON from provider ({e}): {preview}"))
}

fn run_cli_prompt(bin: &str, base_args: &[&str], sys: &str, prompt: &str) -> Result<String, String> {
    let combined = format!("{sys}\n\nUser request:\n{prompt}");
    let out = Command::new("timeout")
        .args(["-k", "5s", "90s", bin])
        .args(base_args)
        .arg(&combined)
        .output()
        .map_err(|e| format!("Failed launching {bin}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() && !stdout.is_empty() {
        Ok(stdout)
    } else if !stderr.is_empty() {
        Err(stderr)
    } else if !stdout.is_empty() {
        Err(format!("{bin} failed (exit {:?}): {}", out.status.code(), stdout.chars().take(240).collect::<String>()))
    } else {
        Err(format!("{bin} returned no output (run Login in Accounts panel first)."))
    }
}

/// Picks the strongest connected frontier model for Advisor / Architect roles (falls back to active local model).
pub fn pick_best_advisor(cfg: &AiHarnessConfig, fallback_local: &str) -> (ProviderKind, String) {
    let custom_model = cfg.advisor_model.trim();
    let pick_m = |default_m: &str| -> String {
        if !custom_model.is_empty() {
            custom_model.to_string()
        } else {
            default_m.to_string()
        }
    };
    match cfg.advisor_provider.as_str() {
        "anthropic" if !cfg.anthropic_key.trim().is_empty() => {
            return (ProviderKind::Anthropic, pick_m(&cfg.anthropic_model))
        }
        "gemini" if !cfg.gemini_key.trim().is_empty() => {
            return (ProviderKind::Gemini, pick_m(&cfg.gemini_model))
        }
        "openai" if !cfg.openai_key.trim().is_empty() => {
            return (ProviderKind::OpenAi, pick_m(&cfg.openai_model))
        }
        "openrouter" if !cfg.openrouter_key.trim().is_empty() => {
            return (ProviderKind::OpenRouter, pick_m(&cfg.openrouter_model))
        }
        "custom" if !cfg.custom_key.trim().is_empty() => {
            return (ProviderKind::CustomOpenAi, pick_m(&cfg.custom_model))
        }
        "claude-cli" if cli_available("claude") => {
            return (ProviderKind::ClaudeCli, "claude-code-cli".into())
        }
        "gemini-cli" if cli_available("gemini") => {
            return (ProviderKind::GeminiCli, "gemini-cli".into())
        }
        "codex-cli" if cli_available("codex") => {
            return (ProviderKind::CodexCli, "codex-cli".into())
        }
        _ => {}
    }

    if !cfg.anthropic_key.trim().is_empty() {
        (ProviderKind::Anthropic, cfg.anthropic_model.clone())
    } else if !cfg.gemini_key.trim().is_empty() {
        (ProviderKind::Gemini, cfg.gemini_model.clone())
    } else if !cfg.openai_key.trim().is_empty() {
        (ProviderKind::OpenAi, cfg.openai_model.clone())
    } else if !cfg.openrouter_key.trim().is_empty() {
        (ProviderKind::OpenRouter, cfg.openrouter_model.clone())
    } else if !cfg.custom_key.trim().is_empty() {
        (ProviderKind::CustomOpenAi, cfg.custom_model.clone())
    } else {
        (ProviderKind::Ollama, fallback_local.to_string())
    }
}

fn is_transient_provider_error(err: &str) -> bool {
    let lo = err.to_ascii_lowercase();
    lo.contains("429")
        || lo.contains("rate limit")
        || lo.contains("502")
        || lo.contains("503")
        || lo.contains("529")
        || lo.contains("overloaded")
        || lo.contains("timed out")
        || lo.contains("connection reset")
}

/// DeepSeek-Harness-inspired resilient provider call:
/// retries transient 429/5xx blips with backoff, then fails over to the next connected cloud provider.
pub fn call_harness_resilient(
    cfg: &AiHarnessConfig,
    primary: &ProviderKind,
    primary_model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, String> {
    match call_harness_text(cfg, primary, primary_model, system_prompt, user_prompt) {
        Ok(res) => return Ok(res),
        Err(first_err) => {
            if is_transient_provider_error(&first_err) {
                thread::sleep(Duration::from_millis(900));
                if let Ok(retry_res) =
                    call_harness_text(cfg, primary, primary_model, system_prompt, user_prompt)
                {
                    return Ok(retry_res);
                }
            }
            // Failover across other connected cloud providers
            let mut candidates: Vec<(ProviderKind, String)> = Vec::new();
            if !cfg.anthropic_key.trim().is_empty() {
                candidates.push((ProviderKind::Anthropic, cfg.anthropic_model.clone()));
            }
            if !cfg.gemini_key.trim().is_empty() {
                candidates.push((ProviderKind::Gemini, cfg.gemini_model.clone()));
            }
            if !cfg.openai_key.trim().is_empty() {
                candidates.push((ProviderKind::OpenAi, cfg.openai_model.clone()));
            }
            if !cfg.openrouter_key.trim().is_empty() {
                candidates.push((ProviderKind::OpenRouter, cfg.openrouter_model.clone()));
            }
            if !cfg.custom_key.trim().is_empty() && !cfg.custom_base_url.trim().is_empty() {
                candidates.push((ProviderKind::CustomOpenAi, cfg.custom_model.clone()));
            }

            for (fb_prov, fb_model) in candidates {
                if &fb_prov == primary {
                    continue;
                }
                if let Ok(ans) =
                    call_harness_text(cfg, &fb_prov, &fb_model, system_prompt, user_prompt)
                {
                    return Ok(ans);
                }
            }
            log_error(
                "ai-harness",
                "PROVIDER_FAIL",
                &first_err,
                &format!("{}:{}", primary.short(), primary_model),
            );
            Err(first_err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_error_classifier_detects_rate_limits() {
        assert!(is_transient_provider_error("HTTP 429 rate limit exceeded"));
        assert!(is_transient_provider_error("upstream 503 overloaded"));
        assert!(!is_transient_provider_error("invalid api key"));
    }
}
