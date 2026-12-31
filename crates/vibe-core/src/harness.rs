use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::diagnostics::{log_error, log_warn};
use crate::llm::{Conversation, STOPPED};
use crate::turn;
use crate::vibe_home;

/// Long enough for a full-length answer from a model that thinks first.
const REQUEST_TIMEOUT_SECS: &str = "300";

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
    /// Commands of the AI agent see only the project, not the rest of the home folder
    #[serde(default = "default_sandbox")]
    pub agent_sandbox: bool,
    /// Other folders those commands may use, separated by line breaks or commas
    #[serde(default)]
    pub sandbox_extra: String,
    /// Tokens per month for cloud models, after which AI Studio asks first. 0: no limit
    #[serde(default)]
    pub monthly_token_limit: u64,
}

/// Off in unit tests, which also run where bubblewrap is not installed.
fn default_sandbox() -> bool {
    !cfg!(test)
}

fn default_anthropic_model() -> String {
    "claude-sonnet-5-6".into()
}
fn default_gemini_model() -> String {
    "gemini-2.5-flash".into()
}
fn default_openai_model() -> String {
    "gpt-4.1-mini".into()
}
fn default_openrouter_model() -> String {
    "anthropic/claude-sonnet-5.6".into()
}

/// Model IDs that providers have switched off. A saved config that still names one gets the
/// current model of the same tier; any other ID the user typed is left alone.
fn replace_retired_model(model: &str) -> Option<&'static str> {
    Some(match model.trim() {
        "claude-sonnet-4-5-20250929"
        | "claude-sonnet-4-20250514"
        | "claude-3-7-sonnet-20250219"
        | "claude-3-5-sonnet-20241022"
        | "claude-3-5-sonnet-20240620"
        | "claude-3-sonnet-20240229" => "claude-sonnet-5-6",
        "claude-opus-4-1-20250805" | "claude-opus-4-20250514" | "claude-3-opus-20240229" => {
            "claude-opus-5-6"
        }
        "claude-3-5-haiku-20241022" | "claude-3-haiku-20240307" => "claude-haiku-5-5",
        "anthropic/claude-sonnet-4" => "anthropic/claude-sonnet-5.6",
        _ => return None,
    })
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
            agent_sandbox: default_sandbox(),
            sandbox_extra: String::new(),
            monthly_token_limit: 0,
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
    let mut cfg = match fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<AiHarnessConfig>(&raw) {
            Ok(cfg) => cfg,
            Err(e) => {
                // Falling back to defaults and then saving would erase every stored key,
                // so keep the unreadable file next to the new one.
                let backup = path.with_extension("json.unreadable");
                if !backup.exists() {
                    let _ = write_secret_file(&backup, &raw);
                }
                log_warn("ai-harness", "CONFIG_UNREADABLE", &e.to_string(), "ai-harness.json");
                AiHarnessConfig::default()
            }
        },
        Err(_) => AiHarnessConfig::default(),
    };
    for model in [
        &mut cfg.anthropic_model,
        &mut cfg.openrouter_model,
        &mut cfg.advisor_model,
    ] {
        if let Some(current) = replace_retired_model(model) {
            *model = current.to_string();
        }
    }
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

/// Replaces a file in one step, so a crash or a full disk never leaves half a file behind.
/// The new file is readable by its owner only.
pub fn write_secret_file(path: &Path, content: &str) -> Result<(), String> {
    use std::io::Write;
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(format!(".{}-{n}.tmp", std::process::id()));
    let tmp = path.with_file_name(tmp_name);

    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let written = opts.open(&tmp).and_then(|mut f| {
        f.write_all(content.as_bytes())?;
        f.sync_all()
    });
    let result = written.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| format!("Could not save {}: {e}", path.display()))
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
    write_secret_file(&env_path, &(lines.join("\n") + "\n"))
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

/// Added to an answer the provider cut short, so nobody mistakes half a file for a whole one.
pub const TRUNCATED_NOTE: &str = "\n\n[Reply cut off: the model reached its output limit]";
pub const BROKEN_NOTE: &str = "\n\n[Reply incomplete: the connection was lost]";

/// Asks a connected cloud API or subscription CLI one question.
pub fn call_harness_text(
    cfg: &AiHarnessConfig,
    provider: &ProviderKind,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, String> {
    match provider {
        ProviderKind::ClaudeCli => run_cli_prompt("claude", &["-p"], system_prompt, user_prompt),
        ProviderKind::GeminiCli => run_cli_prompt("gemini", &["-p"], system_prompt, user_prompt),
        ProviderKind::CodexCli => run_cli_prompt("codex", &["exec"], system_prompt, user_prompt),
        ProviderKind::Ollama => Err("Use local Ollama chat loop for Ollama provider.".into()),
        _ => {
            let mut chat = Conversation::new(cfg, provider, model, system_prompt, Vec::new());
            chat.push_text(true, user_prompt);
            let reply = chat.send()?;
            Ok(format!("{}{}", reply.text, reply.stop.note()))
        }
    }
}

fn run_cli_prompt(bin: &str, base_args: &[&str], sys: &str, prompt: &str) -> Result<String, String> {
    let combined = format!("{sys}\n\nUser request:\n{prompt}");
    let mut stdout = String::new();
    let done = turn::stream_lines(
        Command::new("timeout")
            .args(["-k", "5s", &format!("{REQUEST_TIMEOUT_SECS}s"), bin])
            .args(base_args)
            .arg(&combined),
        None,
        |line| {
            stdout.push_str(line);
            stdout.push('\n');
            turn::publish(line);
            turn::publish("\n");
        },
    )
    .map_err(|e| format!("Failed launching {bin}: {e}"))?;
    if done.stopped {
        return Err(STOPPED.into());
    }
    let stdout = stdout.trim().to_string();
    if done.status.success() && !stdout.is_empty() {
        Ok(stdout)
    } else if !done.stderr.is_empty() {
        Err(done.stderr)
    } else if !stdout.is_empty() {
        Err(format!("{bin} failed (exit {:?}): {}", done.status.code(), stdout.chars().take(240).collect::<String>()))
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
        // An explicit local choice means the prompt must stay on this machine
        "ollama" => return (ProviderKind::Ollama, pick_m(fallback_local)),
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

pub(crate) fn is_transient_provider_error(err: &str) -> bool {
    let lo = err.to_ascii_lowercase();
    lo.contains("429")
        || lo.contains("rate limit")
        || lo.contains("502")
        || lo.contains("503")
        || lo.contains("529")
        || lo.contains("overloaded")
        || lo.contains("timed out")
        || lo.contains("timeout")
        || lo.contains("could not resolve host")
        || lo.contains("failed to connect")
        || lo.contains("connection reset")
}

/// DeepSeek-Harness-inspired resilient provider call:
/// retries transient 429/5xx blips with backoff, then fails over to the next connected cloud provider.
/// Any other error (wrong key, unknown model, a refusal) is returned as is: sending the same prompt
/// to a different company would hide the problem and share data the user aimed elsewhere.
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
            if turn::cancelled() {
                return Err(first_err);
            }
            if is_transient_provider_error(&first_err) {
                thread::sleep(Duration::from_millis(900));
                if let Ok(retry_res) =
                    call_harness_text(cfg, primary, primary_model, system_prompt, user_prompt)
                {
                    return Ok(retry_res);
                }
            } else {
                log_error(
                    "ai-harness",
                    "PROVIDER_FAIL",
                    &first_err,
                    &format!("{}:{}", primary.short(), primary_model),
                );
                return Err(first_err);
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
                if &fb_prov == primary || turn::cancelled() {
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
        assert!(is_transient_provider_error("curl: (28) Operation timed out after 300001 ms"));
        assert!(!is_transient_provider_error("invalid api key"));
    }

    #[test]
    fn retired_models_are_replaced_and_custom_choices_kept() {
        assert_eq!(replace_retired_model("claude-sonnet-4-20250514"), Some("claude-sonnet-5-6"));
        assert_eq!(replace_retired_model("claude-opus-4-1-20250805"), Some("claude-opus-5-6"));
        assert_eq!(replace_retired_model("claude-opus-5-5"), None);
        assert_eq!(replace_retired_model("my/finetune"), None);
    }

    #[test]
    fn local_advisor_choice_is_never_overridden_by_a_cloud_key() {
        let cfg = AiHarnessConfig {
            anthropic_key: "k".into(),
            advisor_provider: "ollama".into(),
            advisor_model: String::new(),
            ..AiHarnessConfig::default()
        };
        assert_eq!(pick_best_advisor(&cfg, "llama3"), (ProviderKind::Ollama, "llama3".to_string()));
    }

    #[test]
    fn secret_file_is_replaced_whole() {
        let p = std::env::temp_dir().join(format!("vetra-secret-{}.json", std::process::id()));
        write_secret_file(&p, "a much longer first version").unwrap();
        write_secret_file(&p, "short").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "short");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = fs::remove_file(&p);
    }
}
