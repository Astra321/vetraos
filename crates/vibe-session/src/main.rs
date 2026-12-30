use anyhow::{Context, Result};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;
use vibe_core::telemetry::TelemetryMonitor;
use vibe_core::vibe_home;

/// Minimal Rust Wayland session supervisor for KodaOS 1.0.
/// Ensures XDG_RUNTIME_DIR + GPU/Wayland env are set, then starts `labwc -s /usr/local/bin/koda-desktop-start`
/// (or `cosmic-comp`) so `WAYLAND_DISPLAY` and XWayland `DISPLAY` are exported to `vibe-shell` and all apps.
fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-session");
    let started = Instant::now();
    println!("[vetra-session] Starting VetraOS 2.0 (Obsidian) Rust Wayland session...");

    load_vibe_env();

    // Ensure XDG_RUNTIME_DIR always exists (safety belt if pam_systemd didn't create it)
    if std::env::var("XDG_RUNTIME_DIR").is_err() {
        let uid = Command::new("id")
            .arg("-u")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "1000".to_string());
        let runtime_dir = format!("/tmp/koda-runtime-{uid}");
        let _ = fs::create_dir_all(&runtime_dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&runtime_dir, fs::Permissions::from_mode(0o700));
        }
        std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);
    }

    let mut telemetry = TelemetryMonitor::new();
    let snap = telemetry.sample();
    println!(
        "[vetra-session] Boot memory: {} MB / {} MB | /dev/ntsync: {} | Wine: {}",
        snap.used_ram_mb,
        snap.total_ram_mb,
        if snap.ntsync_ready { "READY" } else { "fallback" },
        if snap.wine_available { "READY" } else { "missing" }
    );

    // Sync unified Agent Skills vault in background
    let _ = Command::new("vibe-skills")
        .arg("sync")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    // Configure Wayland + Wine + Electron + Hybrid AMD/NVIDIA + EN/AR keyboard layout
    std::env::set_var("XDG_CURRENT_DESKTOP", "VetraOS:wlroots");
    std::env::set_var("XDG_SESSION_TYPE", "wayland");
    std::env::set_var("MOZ_ENABLE_WAYLAND", "1");
    std::env::set_var("ELECTRON_OZONE_PLATFORM_HINT", "auto");
    std::env::set_var("WLR_NO_HARDWARE_CURSORS", "1");
    if std::env::var("XKB_DEFAULT_LAYOUT").is_err() {
        std::env::set_var("XKB_DEFAULT_LAYOUT", "us,ara");
        std::env::set_var("XKB_DEFAULT_OPTIONS", "grp:alt_shift_toggle");
    }
    if Path::new("/dev/ntsync").exists() {
        std::env::set_var("WINE_NTSYNC", "1");
        std::env::set_var("PROTON_USE_NTSYNC", "1");
    }

    // Prefer labwc with `-s /usr/local/bin/koda-desktop-start` so WAYLAND_DISPLAY & DISPLAY
    // are guaranteed to be set inside koda-shell, swaybg, Chromium, VS Code, Antigravity, and Wine!
    let status = if Path::new("/usr/bin/labwc").exists() {
        println!("[vetra-session] Launching labwc Wayland compositor...");
        Command::new("labwc")
            .args(["-s", "/usr/local/bin/koda-desktop-start"])
            .status()
            .context("Failed to execute labwc")?
    } else {
        println!("[vetra-session] Launching cosmic-comp Wayland compositor...");
        Command::new("cosmic-comp")
            .status()
            .context("Neither labwc nor cosmic-comp could be launched")?
    };

    println!(
        "[vetra-session] Session exited after {:.1}s with status: {status}",
        started.elapsed().as_secs_f32()
    );
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

fn load_vibe_env() {
    let env_path = vibe_home().join("env");
    if let Ok(content) = fs::read_to_string(env_path) {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let cleaned = trimmed.strip_prefix("export ").unwrap_or(trimmed);
            if let Some((k, v)) = cleaned.split_once('=') {
                let val = v.trim().trim_matches('"').trim_matches('\'');
                std::env::set_var(k.trim(), val);
            }
        }
    }
}
