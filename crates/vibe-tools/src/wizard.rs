use anyhow::Result;
use std::fs;
use std::io::{self, Write};
use std::process::Command;
use vibe_core::telemetry::TelemetryMonitor;
use vibe_core::vibe_home;

/// 60-Second First-Boot Onboarding Wizard for starting programmers & vibe coders.
/// Sets up Git identity, GitHub CLI auth, unified API keys (or Free Local Ollama mode),
/// and syncs all Agent Skills across every installed IDE and CLI agent.
fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-wizard");
    println!("╔══════════════════════════════════════════════════════════════╗");
    println!("║             Welcome to VibeOS · First-Boot Wizard            ║");
    println!("║       Ultra-lightweight Rust OS for Vibe Coders (v0.1)       ║");
    println!("╚══════════════════════════════════════════════════════════════╝\n");

    let mut telemetry = TelemetryMonitor::new();
    let snap = telemetry.sample();
    println!(
        "Detected hardware: {} MB total RAM ({} MB used) | Linux ntsync: {}\n",
        snap.total_ram_mb,
        snap.used_ram_mb,
        if snap.ntsync_ready { "ACTIVE" } else { "fallback" }
    );

    // Step 1: Git identity
    let git_name = prompt("1/4 Your name for Git commits (leave blank to skip): ")?;
    let git_email = prompt("    Your email for Git commits (leave blank to skip): ")?;
    if !git_name.is_empty() {
        let _ = Command::new("git")
            .args(["config", "--global", "user.name", &git_name])
            .status();
    }
    if !git_email.is_empty() {
        let _ = Command::new("git")
            .args(["config", "--global", "user.email", &git_email])
            .status();
    }

    // Step 2: AI Mode — Unified Cloud API Keys OR Free Local Ollama Model
    println!("\n2/4 Choose your AI coding mode:");
    println!("    [1] Cloud API Keys (Anthropic / Gemini / OpenAI — synced across all agents)");
    println!("    [2] Free Local Mode (auto-pulls right-sized Qwen2.5-Coder in Ollama)");
    println!("    [3] Both Cloud + Local Ollama");
    println!("    [4] Skip for now");
    let choice = prompt("    Pick [1-4]: ")?;

    let vibe_dir = vibe_home();
    fs::create_dir_all(&vibe_dir)?;
    let env_file = vibe_dir.join("env");

    // Preserve existing ~/.vibeos/env variables instead of wiping them on re-run!
    let mut existing_lines: Vec<String> = fs::read_to_string(&env_file)
        .unwrap_or_default()
        .lines()
        .map(|s| s.to_string())
        .collect();
    let sq = |v: &str| v.replace('\'', "'\\''");
    let mut upsert = |key: &str, val: &str| {
        let prefix = format!("export {key}=");
        let line = format!("export {key}='{}'", sq(val));
        if let Some(slot) = existing_lines.iter_mut().find(|l| l.trim_start().starts_with(&prefix)) {
            *slot = line;
        } else {
            existing_lines.push(line);
        }
    };
    if snap.ntsync_ready {
        upsert("WINE_NTSYNC", "1");
        upsert("PROTON_USE_NTSYNC", "1");
    }

    if choice == "1" || choice == "3" {
        let anthropic = prompt("    ANTHROPIC_API_KEY (blank to keep/skip): ")?;
        let gemini = prompt("    GEMINI_API_KEY (blank to keep/skip): ")?;
        let openai = prompt("    OPENAI_API_KEY (blank to keep/skip): ")?;
        if !anthropic.is_empty() {
            upsert("ANTHROPIC_API_KEY", &anthropic);
        }
        if !gemini.is_empty() {
            upsert("GEMINI_API_KEY", &gemini);
        }
        if !openai.is_empty() {
            upsert("OPENAI_API_KEY", &openai);
        }
    }

    if choice == "2" || choice == "3" {
        let recommended_model = if snap.total_ram_mb >= 24_000 {
            "qwen2.5-coder:14b"
        } else if snap.total_ram_mb >= 12_000 {
            "qwen2.5-coder:7b"
        } else {
            "qwen2.5-coder:3b"
        };
        println!("    Recommended local model for your RAM: {recommended_model}");
        let confirm = prompt("    Pull this model via Ollama now? [y/N]: ")?;
        if confirm.eq_ignore_ascii_case("y") {
            let _ = Command::new("ollama").args(["pull", recommended_model]).status();
        }
    }

    // Write unified env file with strict 0o600 permissions on Unix
    let content = existing_lines.join("\n") + "\n";
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&env_file)?;
        f.write_all(content.as_bytes())?;
    }
    #[cfg(not(unix))]
    {
        fs::write(&env_file, content)?;
    }
    println!("    ✓ Saved unified environment to {} (mode 0600)", env_file.display());

    // Step 3: GitHub CLI login
    let gh_login = prompt("\n3/4 Sign into GitHub CLI now (`gh auth login`)? [y/N]: ")?;
    if gh_login.eq_ignore_ascii_case("y") {
        let _ = Command::new("gh").args(["auth", "login"]).status();
    }

    // Step 4: Sync all bundled local + curated GitHub skills
    println!("\n4/4 Syncing VibeOS Skills Vault across Claude, Antigravity, OpenCode, Codex & Cursor...");
    let _ = Command::new("vibe-skills").arg("sync").status();
    let _ = Command::new("vibe-skills").arg("stats").status();

    // Mark wizard complete
    fs::write(vibe_dir.join(".wizard-complete"), "done\n")?;
    println!("\n✓ VibeOS setup complete! Press Enter to close.");
    let _ = prompt("")?;
    Ok(())
}

fn prompt(msg: &str) -> Result<String> {
    print!("{msg}");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim().to_string())
}
