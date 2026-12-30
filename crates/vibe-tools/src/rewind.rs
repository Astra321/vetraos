use anyhow::{bail, Context, Result};
use chrono::Local;
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use vibe_core::vibe_home;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RewindEntry {
    pub id: String,
    pub timestamp: String,
    pub project_dir: String,
    pub note: String,
    pub archive_path: String,
}

#[derive(Parser)]
#[command(
    name = "koda-rewind",
    about = "KodaOS Time-Machine — instant workspace checkpoints & 1-click undo before AI agent sessions"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Save an instant rewind checkpoint of a project directory (excludes node_modules/target/.git)
    Snap {
        /// Directory to snapshot (defaults to current directory)
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Human-readable label (e.g. "before claude refactor")
        #[arg(long, default_value = "manual checkpoint")]
        note: String,
    },
    /// List saved KodaOS Time-Machine checkpoints
    List,
    /// Restore a workspace back to a saved checkpoint by id
    Restore { id: String },
}

fn rewind_dir() -> PathBuf {
    vibe_home().join("rewind")
}

fn index_path() -> PathBuf {
    rewind_dir().join("index.json")
}

fn load_index() -> Vec<RewindEntry> {
    fs::read_to_string(index_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_index(entries: &[RewindEntry]) -> Result<()> {
    fs::create_dir_all(rewind_dir())?;
    fs::write(index_path(), serde_json::to_string_pretty(entries)?)?;
    Ok(())
}

fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("koda-rewind");
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::Snap { dir, note } => cmd_snap(dir, &note),
        Commands::List => cmd_list(),
        Commands::Restore { id } => cmd_restore(&id),
    };
    if let Err(ref e) = res {
        vibe_core::diagnostics::log_error("koda-rewind", "cli_error", &format!("{e:#}"), None);
    }
    res
}

fn cmd_snap(dir: Option<PathBuf>, note: &str) -> Result<()> {
    let target = dir.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let abs_dir = fs::canonicalize(&target).unwrap_or(target);
    let folder_name = abs_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("workspace")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .collect::<String>();

    let now = Local::now();
    let id = format!("{}-{}", now.format("%Y%m%d-%H%M%S"), folder_name);
    let dir_root = rewind_dir();
    fs::create_dir_all(&dir_root)?;
    let archive = dir_root.join(format!("{id}.tar.gz"));

    let status = Command::new("tar")
        .args([
            "--exclude=node_modules",
            "--exclude=target",
            "--exclude=.git",
            "--exclude=dist",
            "--exclude=.next",
            "--exclude=__pycache__",
            "--exclude=.venv",
            "-czf",
            &archive.to_string_lossy(),
            "-C",
            &abs_dir.to_string_lossy(),
            ".",
        ])
        .status()
        .context("Failed to create rewind archive via tar")?;

    if !status.success() {
        bail!("tar exited with status {status}");
    }

    let mut entries = load_index();
    entries.insert(
        0,
        RewindEntry {
            id: id.clone(),
            timestamp: now.format("%Y-%m-%d %H:%M:%S").to_string(),
            project_dir: abs_dir.to_string_lossy().to_string(),
            note: note.to_string(),
            archive_path: archive.to_string_lossy().to_string(),
        },
    );
    // Keep latest 30 checkpoints automatically to stay ultra-light on disk
    while entries.len() > 30 {
        if let Some(old) = entries.pop() {
            let _ = fs::remove_file(&old.archive_path);
        }
    }
    save_index(&entries)?;

    println!("[koda-rewind] ✓ Saved checkpoint '{id}' ({note}) for {}", abs_dir.display());
    Ok(())
}

fn cmd_list() -> Result<()> {
    let entries = load_index();
    if entries.is_empty() {
        println!("No KodaOS Rewind checkpoints yet. Run `koda-rewind snap` or launch an agent via `koda-box`.");
        return Ok(());
    }
    for e in entries {
        println!("  {} | {} | {} — {}", e.id, e.timestamp, e.project_dir, e.note);
    }
    Ok(())
}

fn cmd_restore(id: &str) -> Result<()> {
    let entries = load_index();
    let Some(entry) = entries.into_iter().find(|e| e.id == id) else {
        bail!("Checkpoint '{id}' not found. Run `koda-rewind list` to view checkpoints.");
    };

    let dest = PathBuf::from(&entry.project_dir);
    fs::create_dir_all(&dest)?;
    println!(
        "[koda-rewind] Restoring '{}' ({}) into {}...",
        entry.id,
        entry.note,
        dest.display()
    );

    let status = Command::new("tar")
        .args(["-xzf", &entry.archive_path, "-C", &entry.project_dir])
        .status()
        .context("Failed to extract rewind checkpoint")?;
    if !status.success() {
        bail!("tar restore exited with status {status}");
    }
    println!("[koda-rewind] ✓ Workspace restored to '{}'!", entry.id);
    Ok(())
}
