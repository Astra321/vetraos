use anyhow::{Context, Result};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;
use vibe_core::telemetry::TelemetryMonitor;
use vibe_core::vibe_home;

/// Minimal Rust Wayland session supervisor for VetraOS.
/// Ensures XDG_RUNTIME_DIR + GPU/Wayland env are set, then starts `labwc -s /usr/local/bin/koda-desktop-start`
/// (or `cosmic-comp`) so `WAYLAND_DISPLAY` and XWayland `DISPLAY` are exported to `vibe-shell` and all apps.
fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-session");
    // Also called by `vetra-update`
    if std::env::args().nth(1).as_deref() == Some("--sync-settings") {
        for line in vibe_core::labwc::sync_settings() {
            println!("[vetra-session] Settings: {line}");
        }
        return Ok(());
    }
    let started = Instant::now();
    println!("[vetra-session] Starting the VetraOS Wayland session...");

    // Settings that an update brought. In a process of its own: a crash there must not stop the login.
    if let Ok(me) = std::env::current_exe() {
        let _ = Command::new(me).arg("--sync-settings").status();
    }
    load_vibe_env();

    // Ensure XDG_RUNTIME_DIR always exists and is non-empty
    let needs_rt = match std::env::var("XDG_RUNTIME_DIR") {
        Ok(v) => v.trim().is_empty() || !Path::new(v.trim()).is_dir(),
        Err(_) => true,
    };
    if needs_rt {
        let uid = Command::new("id")
            .arg("-u")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "1000".to_string());
        let run_user = format!("/run/user/{uid}");
        let runtime_dir = if Path::new(&run_user).is_dir() {
            run_user
        } else {
            // In the home folder: anyone could prepare a folder of this name in /tmp
            let fallback = vibe_core::vibe_home().join("run").display().to_string();
            let _ = fs::create_dir_all(&fallback);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&fallback, fs::Permissions::from_mode(0o700));
            }
            fallback
        };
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

    // Sync unified Agent Skills vault in background (reaped so no zombie lingers)
    if let Ok(mut child) = Command::new("vibe-skills")
        .arg("sync")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }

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

    // Prefer labwc (on PATH or /usr/bin) with `-s /usr/local/bin/koda-desktop-start`
    let has_labwc = Path::new("/usr/bin/labwc").exists()
        || Path::new("/usr/local/bin/labwc").exists()
        || Command::new("which")
            .arg("labwc")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    let status = if has_labwc {
        println!("[vetra-session] Launching labwc Wayland compositor...");
        match Command::new("labwc")
            .args(["-s", "/usr/local/bin/koda-desktop-start"])
            .status()
        {
            Ok(s) => s,
            Err(e) => {
                vibe_core::diagnostics::log_error("vibe-session", "LABWC_SPAWN_ERR", &e.to_string(), "");
                return Err(e).context("Failed to execute labwc");
            }
        }
    } else {
        println!("[vetra-session] Launching cosmic-comp Wayland compositor...");
        match Command::new("cosmic-comp").status() {
            Ok(s) => s,
            Err(e) => {
                vibe_core::diagnostics::log_error("vibe-session", "COMPOSITOR_MISSING", &e.to_string(), "");
                return Err(e).context("Neither labwc nor cosmic-comp could be launched");
            }
        }
    };

    println!(
        "[vetra-session] Session exited after {:.1}s with status: {status}",
        started.elapsed().as_secs_f32()
    );
    if !status.success() {
        let code = status.code().unwrap_or(1);
        vibe_core::diagnostics::log_error("vibe-session", "COMPOSITOR_EXIT", &format!("Compositor exited with code {code}"), "");
        std::process::exit(code);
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
                let key = k.trim();
                let val = v.trim().trim_matches('"').trim_matches('\'');
                if !key.is_empty() && !key.contains('=') && !key.contains('\0') && !val.contains('\0') {
                    std::env::set_var(key, val);
                }
            }
        }
    }
}
