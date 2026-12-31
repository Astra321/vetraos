pub mod agent;
pub mod ai_monitor;
pub mod apps;
pub mod blueprints;
pub mod calendar;
pub mod clipboard;
pub mod commands;
pub mod devtools;
pub mod diagnostics;
pub mod diff;
pub mod displays;
pub mod fileops;
pub mod harness;
pub mod jarvis;
pub mod labwc;
mod llm;
pub mod lookback;
pub mod memory;
pub mod notices;
pub mod ports;
pub mod prefs;
pub mod runtime;
pub mod sandbox;
pub mod skills;
pub mod system_controls;
pub mod talk;
pub mod telemetry;
pub mod turn;
pub mod ui_vault;
pub mod updater;
pub mod usage;
pub mod voice;

use std::path::PathBuf;

/// The one place the version comes from: `[workspace.package] version` in `Cargo.toml`.
pub const OS_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Name and version as shown to the user, e.g. "VetraOS 2.8.0 Obsidian".
pub fn os_label() -> String {
    format!("VetraOS {OS_VERSION} Obsidian")
}

/// Root directory for KodaOS/VibeOS user state (`~/.vibeos`).
pub fn vibe_home() -> PathBuf {
    // Unit tests must never read or write the developer's own settings
    #[cfg(test)]
    {
        std::env::temp_dir().join(format!("vibe-core-tests-{}", std::process::id()))
    }
    #[cfg(not(test))]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("/root"))
            .join(".vibeos")
    }
}

/// System-wide VibeOS/KodaOS data directory (`/usr/share/vibeos`).
pub fn system_vibe_dir() -> PathBuf {
    PathBuf::from("/usr/share/vibeos")
}
