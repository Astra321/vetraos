use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use vibe_core::skills::{
    agent_sync_targets, discover_skills, load_curated_manifest, load_state, save_state,
};
use vibe_core::vibe_home;

#[derive(Parser)]
#[command(
    name = "vibe-skills",
    about = "VibeOS universal Agent Skills vault & multi-agent syncer"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// List all discovered SKILL.md entries across VibeOS & local agents
    List {
        #[arg(long)]
        category: Option<String>,
    },
    /// Search discovered skills by name or description
    Search { query: String },
    /// Enable a skill by id and re-sync across all agents
    Enable { id: String },
    /// Disable a skill by id and remove its symlinks
    Disable { id: String },
    /// Sync all enabled skills into Claude Code, Antigravity, OpenCode, Codex, Cursor
    Sync,
    /// Clone/update all curated top-starred GitHub skill repositories into ~/.vibeos/skills/curated
    PullCurated {
        /// Destination directory (defaults to ~/.vibeos/skills/curated)
        #[arg(long)]
        dest: Option<PathBuf>,
    },
    /// Show summary counts by category and curated repos
    Stats,
}

fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-skills");
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::List { category } => cmd_list(category.as_deref()),
        Commands::Search { query } => cmd_search(&query),
        Commands::Enable { id } => cmd_toggle(&id, true),
        Commands::Disable { id } => cmd_toggle(&id, false),
        Commands::Sync => cmd_sync(),
        Commands::PullCurated { dest } => cmd_pull_curated(dest),
        Commands::Stats => cmd_stats(),
    };
    if let Err(ref e) = res {
        vibe_core::diagnostics::log_error("vibe-skills", "cli_error", &format!("{e:#}"), "");
    }
    res
}

fn cmd_list(category_filter: Option<&str>) -> Result<()> {
    let skills = discover_skills();
    let mut shown = 0;
    for s in skills {
        if let Some(cat) = category_filter {
            if !s.category.eq_ignore_ascii_case(cat) {
                continue;
            }
        }
        let marker = if s.enabled { "●" } else { "○" };
        println!(
            "{marker} {:<28} [{:<16}] ({}) — {}",
            s.id,
            s.category,
            s.source,
            truncate(&s.description, 72)
        );
        shown += 1;
    }
    println!("\nTotal shown: {shown}");
    Ok(())
}

fn cmd_search(query: &str) -> Result<()> {
    let q = query.to_lowercase();
    let skills = discover_skills();
    let matches: Vec<_> = skills
        .into_iter()
        .filter(|s| {
            s.id.to_lowercase().contains(&q)
                || s.name.to_lowercase().contains(&q)
                || s.description.to_lowercase().contains(&q)
                || s.category.to_lowercase().contains(&q)
        })
        .collect();

    for s in &matches {
        println!(
            "{} {:<28} [{}] — {}",
            if s.enabled { "●" } else { "○" },
            s.id,
            s.category,
            truncate(&s.description, 80)
        );
    }
    println!("\nMatches: {}", matches.len());
    Ok(())
}

fn cmd_toggle(id: &str, enable: bool) -> Result<()> {
    let mut state = load_state();
    if enable {
        state.disabled.retain(|x| x != id);
        println!("Enabled skill '{id}'.");
    } else if !state.disabled.contains(&id.to_string()) {
        state.disabled.push(id.to_string());
        println!("Disabled skill '{id}'.");
    }
    save_state(&state)?;
    cmd_sync()
}

fn cmd_sync() -> Result<()> {
    let skills = discover_skills();
    let targets = agent_sync_targets();
    let mut linked = 0usize;

    for (agent_name, target_dir) in &targets {
        fs::create_dir_all(target_dir)
            .with_context(|| format!("Failed creating target dir for {agent_name}"))?;

        for skill in &skills {
            let link_path = target_dir.join(&skill.id);
            if link_path == skill.path {
                continue;
            }
            if !skill.enabled {
                if link_path.symlink_metadata().is_ok() {
                    let _ = remove_link(&link_path);
                }
                continue;
            }
            if link_path.exists() {
                continue;
            }
            // Repair dangling symlinks cleanly
            if link_path.symlink_metadata().is_ok() {
                let _ = remove_link(&link_path);
            }
            if create_dir_link(&skill.path, &link_path).is_ok() {
                linked += 1;
            }
        }
    }

    println!(
        "Synced {} discovered skills across {} agent directories ({} new links created).",
        skills.len(),
        targets.len(),
        linked
    );
    Ok(())
}

fn cmd_pull_curated(dest_override: Option<PathBuf>) -> Result<()> {
    let manifest = load_curated_manifest();
    if manifest.repos.is_empty() {
        println!("No curated repositories found in skills-manifest.toml.");
        return Ok(());
    }
    let dest = dest_override.unwrap_or_else(|| vibe_home().join("skills").join("curated"));
    fs::create_dir_all(&dest)?;

    println!(
        "Pulling {} curated top-starred GitHub skill repos into {}...",
        manifest.repos.len(),
        dest.display()
    );

    for repo in &manifest.repos {
        if repo.id.contains('/') || repo.id.contains('\\') || repo.id.contains("..") {
            eprintln!("    ! Skipping invalid repo id: {}", repo.id);
            continue;
        }
        let target = dest.join(&repo.id);
        let url = format!("https://github.com/{}.git", repo.repo);
        if target.join(".git").exists() {
            println!("  ↻ Updating {} ({})...", repo.name, repo.repo);
            match Command::new("git")
                .args(["-C", &target.to_string_lossy(), "pull", "--ff-only"])
                .status()
            {
                Ok(st) if st.success() => {}
                Ok(st) => {
                    let msg = format!("git pull failed for {} (exit {:?})", repo.repo, st.code());
                    eprintln!("    ! {msg}");
                    vibe_core::diagnostics::log_error("vibe-skills", "GIT_PULL_FAIL", &msg, &repo.repo);
                }
                Err(err) => {
                    let msg = format!("Failed to update {}: {err}", repo.repo);
                    eprintln!("    ! {msg}");
                    vibe_core::diagnostics::log_error("vibe-skills", "GIT_PULL_ERR", &msg, &repo.repo);
                }
            }
        } else {
            println!("  ↓ Cloning {} ({}) [{}]...", repo.name, repo.repo, repo.stars_hint);
            match Command::new("git")
                .args([
                    "clone",
                    "--depth",
                    "1",
                    &url,
                    &target.to_string_lossy(),
                ])
                .status()
            {
                Ok(st) if st.success() => {}
                Ok(st) => {
                    let msg = format!("git clone failed for {} (exit {:?})", repo.repo, st.code());
                    eprintln!("    ! {msg}");
                    vibe_core::diagnostics::log_error("vibe-skills", "GIT_CLONE_FAIL", &msg, &repo.repo);
                }
                Err(err) => {
                    let msg = format!("Failed to clone {}: {err}", repo.repo);
                    eprintln!("    ! {msg}");
                    vibe_core::diagnostics::log_error("vibe-skills", "GIT_CLONE_ERR", &msg, &repo.repo);
                }
            }
        }
    }

    cmd_sync()?;
    Ok(())
}

fn cmd_stats() -> Result<()> {
    let skills = discover_skills();
    let manifest = load_curated_manifest();
    let mut by_cat: BTreeMap<String, usize> = BTreeMap::new();
    let mut enabled_count = 0usize;

    for s in &skills {
        *by_cat.entry(s.category.clone()).or_insert(0) += 1;
        if s.enabled {
            enabled_count += 1;
        }
    }

    println!("VibeOS Skills Vault Summary");
    println!("───────────────────────────");
    println!("  Discovered skills : {} ({} enabled)", skills.len(), enabled_count);
    println!("  Curated GitHub    : {} top-starred packs in manifest", manifest.repos.len());
    for (cat, count) in by_cat {
        println!("    · {:<18}: {}", cat, count);
    }
    Ok(())
}

fn create_dir_link(src: &Path, dst: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(src, dst)?;
        Ok(())
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(src, dst)?;
        Ok(())
    }
}

fn remove_link(path: &Path) -> Result<()> {
    // Safety: NEVER recursively delete real user directories — only remove symlinks!
    if let Ok(meta) = path.symlink_metadata() {
        if meta.file_type().is_symlink() {
            fs::remove_file(path).or_else(|_| fs::remove_dir(path))?;
        }
    }
    Ok(())
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
