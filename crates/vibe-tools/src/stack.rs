use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use vibe_core::skills::{discover_skills, load_state, save_state};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VibeStackFile {
    name: String,
    description: String,
    enabled_skills: Vec<String>,
    disabled_skills: Vec<String>,
    #[serde(default)]
    extra_skill_repos: Vec<String>,
}

/// Shareable `.vibe.toml` OS Stack Blueprints.
/// Export your exact VibeOS skills & setup into one file, or apply a creator's stack in 1 click.
#[derive(Parser)]
#[command(
    name = "vibe-stack",
    about = "Export and apply shareable .vibe.toml VibeOS coding stacks"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Export your current VibeOS skills setup into a shareable .vibe.toml file
    Export {
        #[arg(default_value = "my-stack.vibe.toml")]
        output: PathBuf,
        #[arg(long, default_value = "My VibeOS Stack")]
        name: String,
    },
    /// Apply a .vibe.toml stack file (installs listed skill repos and syncs enabled/disabled state)
    Apply { file: PathBuf },
}

fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-stack");
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::Export { output, name } => {
            let skills = discover_skills();
            let enabled_skills: Vec<String> = skills
                .iter()
                .filter(|s| s.enabled)
                .map(|s| s.id.clone())
                .collect();
            let disabled_skills: Vec<String> = skills
                .iter()
                .filter(|s| !s.enabled)
                .map(|s| s.id.clone())
                .collect();

            let stack = VibeStackFile {
                name,
                description: "Shareable VibeOS stack blueprint".into(),
                enabled_skills,
                disabled_skills,
                extra_skill_repos: vec![],
            };
            if let Some(parent) = output.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            let content = toml::to_string_pretty(&stack)?;
            fs::write(&output, content)?;
            println!("✓ Exported VetraOS stack to {}", output.display());
            Ok(())
        }
        Commands::Apply { file } => {
            let raw = fs::read_to_string(&file)
                .with_context(|| format!("Could not read stack file {}", file.display()))?;
            let stack: VibeStackFile = toml::from_str(&raw)?;
            println!("Applying VetraOS Stack: {} — {}", stack.name, stack.description);

            for repo in &stack.extra_skill_repos {
                let r = repo.trim();
                if r.is_empty() || r.starts_with('-') || r.contains("..") {
                    eprintln!("  ! Skipping unsafe skill repo spec: {r}");
                    continue;
                }
                println!("  ↓ Installing skill repo via skills.sh: {r}");
                let st = Command::new("npx").args(["skills", "add", "--", r]).status();
                if !st.map(|s| s.success()).unwrap_or(false) {
                    vibe_core::diagnostics::log_error("vibe-stack", "NPX_SKILL_FAIL", "npx skills add failed", r);
                }
            }

            let mut state = load_state();
            state.disabled = stack.disabled_skills;
            save_state(&state)?;

            let sync_ok = Command::new("vibe-skills")
                .arg("sync")
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !sync_ok {
                vibe_core::diagnostics::log_error("vibe-stack", "SYNC_FAIL", "vibe-skills sync failed", &stack.name);
            }
            println!(
                "✓ Stack '{}' applied ({} skills enabled).",
                stack.name,
                stack.enabled_skills.len()
            );
            Ok(())
        }
    };
    if let Err(ref e) = res {
        vibe_core::diagnostics::log_error("vibe-stack", "cli_error", &format!("{e:#}"), "");
    }
    res
}
