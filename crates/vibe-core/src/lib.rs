pub mod agent;
pub mod ai_monitor;
pub mod apps;
pub mod blueprints;
pub mod clipboard;
pub mod devtools;
pub mod diagnostics;
pub mod harness;
pub mod jarvis;
pub mod memory;
pub mod ports;
pub mod skills;
pub mod system_controls;
pub mod telemetry;
pub mod ui_vault;
pub mod updater;

use std::path::PathBuf;

/// Root directory for KodaOS/VibeOS user state (`~/.vibeos`).
pub fn vibe_home() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("/root"))
        .join(".vibeos")
}

/// System-wide VibeOS/KodaOS data directory (`/usr/share/vibeos`).
pub fn system_vibe_dir() -> PathBuf {
    PathBuf::from("/usr/share/vibeos")
}
