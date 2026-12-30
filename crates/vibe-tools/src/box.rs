use anyhow::{Context, Result};
use clap::Parser;
use std::path::PathBuf;
use std::process::Command;

/// Safe Agent Sandbox (`vibe-box`) powered by Linux Bubblewrap (`bwrap`).
/// Runs autonomous coding agents (`claude`, `opencode`, `aider`, `goose`) with
/// read-write access ONLY to the current workspace directory—blocking access to
/// `~/.ssh`, `~/.gnupg`, and unrelated personal files.
#[derive(Parser)]
#[command(
    name = "vibe-box",
    about = "Run AI coding agents safely inside a project-scoped Linux Bubblewrap sandbox"
)]
struct Cli {
    /// Directory to grant read-write access to (defaults to current directory)
    #[arg(long)]
    dir: Option<PathBuf>,

    /// Command and arguments to execute inside the sandbox (e.g. `claude` or `opencode`)
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    command: Vec<String>,
}

fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-box");
    let cli = Cli::parse();
    let workdir = cli
        .dir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let abs_workdir = std::fs::canonicalize(&workdir).unwrap_or(workdir);
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));

    // Auto-save a KodaOS Time-Machine checkpoint BEFORE launching any autonomous AI agent
    let note = format!("auto pre-agent ({})", cli.command[0]);
    let _ = Command::new("koda-rewind")
        .args(["snap", "--dir", &abs_workdir.to_string_lossy(), "--note", &note])
        .status();

    // Check if Bubblewrap (`bwrap`) is available on Linux
    let has_bwrap = Command::new("bwrap")
        .arg("--version")
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if !has_bwrap {
        eprintln!(
            "[vibe-box] Bubblewrap (bwrap) not available on this host; launching directly in {}",
            abs_workdir.display()
        );
        let status = Command::new(&cli.command[0])
            .args(&cli.command[1..])
            .current_dir(&abs_workdir)
            .status()
            .with_context(|| format!("Failed to launch {}", cli.command[0]))?;
        std::process::exit(status.code().unwrap_or(0));
    }

    println!(
        "[vibe-box] Sandboxing `{}` -> RW only inside {} (blocking ~/.ssh & ~/.gnupg)",
        cli.command.join(" "),
        abs_workdir.display()
    );

    let mut bwrap = Command::new("bwrap");
    bwrap
        .args(["--ro-bind", "/usr", "/usr"])
        .args(["--ro-bind", "/bin", "/bin"])
        .args(["--ro-bind", "/lib", "/lib"])
        .args(["--ro-bind", "/etc", "/etc"])
        .args(["--proc", "/proc"])
        .args(["--dev", "/dev"])
        .args(["--tmpfs", "/tmp"])
        .args(["--tmpfs", &home.to_string_lossy()]);

    // Conditionally bind /lib64 if present
    if std::path::Path::new("/lib64").exists() {
        bwrap.args(["--ro-bind", "/lib64", "/lib64"]);
    }

    // Bind only safe agent config/skills directories read-only and project dir read-write
    for rel in [".agents", ".claude", ".config/opencode", ".gemini/config/skills", ".vibeos"] {
        let p = home.join(rel);
        if p.exists() {
            let s = p.to_string_lossy().to_string();
            bwrap.args(["--ro-bind", &s, &s]);
        }
    }

    let wd = abs_workdir.to_string_lossy().to_string();
    bwrap
        .args(["--bind", &wd, &wd])
        .args(["--chdir", &wd])
        .arg("--")
        .args(&cli.command);

    let status = bwrap.status().context("Failed to execute bwrap sandbox")?;
    std::process::exit(status.code().unwrap_or(0));
}
