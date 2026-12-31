use anyhow::{Context, Result};
use clap::Parser;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use vibe_core::sandbox::{Sandbox, BUILD_TOOL_PATHS};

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

    /// Run the command without any protection when bubblewrap is missing
    #[arg(long)]
    no_sandbox: bool,

    /// Command and arguments to execute inside the sandbox (e.g. `claude` or `opencode`)
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    command: Vec<String>,
}

fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-box");
    let cli = Cli::parse();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"));
    let canon_home = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let workdir = cli
        .dir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| home.join("Projects")));
    let mut abs_workdir = std::fs::canonicalize(&workdir).unwrap_or(workdir);

    // Prevent launching sandbox directly on $HOME (which would expose ~/.ssh & ~/.gnupg!)
    // `/home` or `/` contain it, so they are just as bad.
    if canon_home.starts_with(&abs_workdir) {
        let projects = home.join("Projects");
        let _ = std::fs::create_dir_all(&projects);
        abs_workdir = std::fs::canonicalize(&projects).unwrap_or(projects);
        eprintln!(
            "[vibe-box] Defaulting sandbox workspace to {} (protecting $HOME credentials)",
            abs_workdir.display()
        );
    }

    // Auto-save a VetraOS Time-Machine checkpoint BEFORE launching any autonomous AI agent
    let note = format!("auto pre-agent ({})", cli.command[0]);
    let _ = Command::new("koda-rewind")
        .args(["snap", "--dir", &abs_workdir.to_string_lossy(), "--note", &note])
        // Standard output belongs to the command
        .stdout(std::io::stderr())
        .status();

    // Check if Bubblewrap (`bwrap`) is available on Linux
    let has_bwrap = Command::new("bwrap")
        .arg("--version")
        .stdout(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if !has_bwrap && !cli.no_sandbox {
        anyhow::bail!(
            "bubblewrap (bwrap) is not installed, so `{}` cannot be sandboxed. Install it with `sudo apt install bubblewrap`, or pass --no-sandbox to run without protection.",
            cli.command[0]
        );
    }
    if !has_bwrap {
        eprintln!("[vibe-box] WARNING: running WITHOUT a sandbox in {}", abs_workdir.display());
        let status = Command::new(&cli.command[0])
            .args(&cli.command[1..])
            .current_dir(&abs_workdir)
            .status()
            .with_context(|| format!("Failed to launch {}", cli.command[0]))?;
        std::process::exit(status.code().unwrap_or(1));
    }

    eprintln!(
        "[vibe-box] Sandboxing `{}` -> RW only inside {} (blocking ~/.ssh & ~/.gnupg)",
        cli.command.join(" "),
        abs_workdir.display()
    );

    let mut home_paths = BUILD_TOOL_PATHS.to_vec();
    home_paths.extend([(".agents", false), (".gemini/config/skills", false), (".opencode", false)]);
    // The agents keep their logins and sessions here
    home_paths.extend([
        (".claude", true),
        (".claude.json", true),
        (".config/opencode", true),
        (".local/share/opencode", true),
        (".cache/opencode", true),
    ]);
    let sandbox = Sandbox {
        home,
        git: Sandbox::protect_git(&abs_workdir),
        project: abs_workdir,
        home_paths,
        extra: Vec::new(),
        die_with_parent: true,
        // They also need the API keys the person set for them
        hidden_env: Vec::new(),
    };
    let command: Vec<&str> = cli.command.iter().map(String::as_str).collect();
    let argv = sandbox.wrap(&command);
    // Through `env`, so that the whole line starting with `bwrap` is passed on
    let status = vibe_core::sandbox::add_to(&mut Command::new("env"), &argv)
        .status().context("Failed to execute bwrap sandbox")?;
    std::process::exit(status.code().unwrap_or(1));
}
