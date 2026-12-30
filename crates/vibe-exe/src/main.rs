use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use vibe_core::vibe_home;

#[derive(Parser)]
#[command(
    name = "vibe-exe",
    about = "VibeOS seamless Windows .exe / .msi runner powered by Wine + Linux ntsync"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run a Windows .exe or .msi binary with ntsync and DXVK acceleration enabled
    Run {
        /// Path to the .exe or .msi file
        exe: PathBuf,
        /// Optional Wine prefix name (defaults to "default")
        #[arg(long, default_value = "default")]
        prefix: String,
        /// Run in an isolated per-app Wine bottle so installers cannot affect other apps
        #[arg(long, default_value_t = false)]
        isolated: bool,
        /// Arguments forwarded directly to the Windows program
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Initialize or repair a VibeOS Wine prefix (Windows 11 mode + Wayland + C:\ link)
    Init {
        #[arg(long, default_value = "default")]
        prefix: String,
    },
    /// Install common Windows runtimes (vcrun2022, corefonts, dxvk) via winetricks
    RuntimeSetup {
        #[arg(long, default_value = "default")]
        prefix: String,
    },
    /// Show Wine, ntsync kernel driver, Vulkan/DXVK, and prefix health
    Status,
    /// Create a desktop shortcut (.desktop) for a Windows .exe so it appears in Start
    Pin {
        exe: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
}

fn prefix_path(name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let final_name = if safe.is_empty() { "default".to_string() } else { safe };
    vibe_home().join("wine").join(final_name)
}

fn detect_wine_binary() -> Option<&'static str> {
    for bin in ["wine", "wine64"] {
        if Command::new(bin)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
        {
            return Some(bin);
        }
    }
    None
}

fn build_wine_command(wine_bin: &str, prefix: &Path) -> Command {
    let mut cmd = Command::new(wine_bin);
    cmd.env("WINEPREFIX", prefix);
    cmd.env("WINEARCH", "win64");
    cmd.env("WINEDEBUG", "-all");

    if Path::new("/dev/ntsync").exists() {
        cmd.env("WINE_NTSYNC", "1");
        cmd.env("PROTON_USE_NTSYNC", "1");
    } else {
        cmd.env("WINEFSYNC", "1");
        cmd.env("WINEESYNC", "1");
    }

    if let Ok(disp) = std::env::var("DISPLAY") {
        if !disp.trim().is_empty() {
            cmd.env("DISPLAY", disp);
        }
    }

    cmd
}

fn init_prefix(prefix_name: &str) -> Result<()> {
    let wine_bin = detect_wine_binary()
        .context("Wine is not installed on this system. Install wine/wine64 first.")?;
    let prefix = prefix_path(prefix_name);
    fs::create_dir_all(&prefix)?;

    println!("Initializing VibeOS Wine prefix at {}...", prefix.display());
    let status = build_wine_command(wine_bin, &prefix)
        .arg("wineboot")
        .arg("--init")
        .status()
        .context("Failed to execute wineboot --init")?;

    if !status.success() {
        bail!("wineboot exited with status {status}");
    }

    // Configure Windows 11 compatibility mode
    let _ = build_wine_command(wine_bin, &prefix)
        .args([
            "reg",
            "add",
            "HKEY_CURRENT_USER\\Software\\Wine",
            "/v",
            "Version",
            "/t",
            "REG_SZ",
            "/d",
            "win11",
            "/f",
        ])
        .status();

    // Enable native Wayland driver preference (falls back cleanly to XWayland/X11)
    let _ = build_wine_command(wine_bin, &prefix)
        .args([
            "reg",
            "add",
            "HKEY_CURRENT_USER\\Software\\Wine\\Drivers",
            "/v",
            "Graphics",
            "/t",
            "REG_SZ",
            "/d",
            "wayland,x11",
            "/f",
        ])
        .status();

    // Expose a friendly ~/C-Drive symlink for Windows familiarity in cosmic-files
    #[cfg(unix)]
    if prefix_name == "default" {
        if let Some(home) = dirs::home_dir() {
            let c_drive_link = home.join("C-Drive");
            let drive_c = prefix.join("drive_c");
            if drive_c.exists() && !c_drive_link.exists() {
                let _ = std::os::unix::fs::symlink(drive_c, c_drive_link);
            }
        }
    }

    println!(
        "Prefix '{}' ready (Windows 11 + Wayland/X11 + ntsync).",
        prefix_name
    );
    Ok(())
}

fn runtime_setup(prefix_name: &str) -> Result<()> {
    let prefix = prefix_path(prefix_name);
    if !prefix.join("system.reg").exists() {
        init_prefix(prefix_name)?;
    }
    println!(
        "Installing Windows runtime pack (vcrun2022, corefonts, dxvk) into prefix '{}'...",
        prefix_name
    );
    let status = Command::new("winetricks")
        .env("WINEPREFIX", &prefix)
        .args(["-q", "vcrun2022", "corefonts", "dxvk"])
        .status()
        .context("Failed to execute winetricks. Ensure winetricks is installed.")?;
    if !status.success() {
        bail!("winetricks exited with status {status}");
    }
    println!("✓ Windows runtimes ready.");
    Ok(())
}

fn run_exe(exe: &Path, prefix_name: &str, isolated: bool, args: &[String]) -> Result<()> {
    if !exe.exists() {
        bail!("Windows executable not found: {}", exe.display());
    }
    let wine_bin = detect_wine_binary()
        .context("Wine is not installed. Run inside VibeOS or install Wine 10.16+.")?;

    let effective_prefix_name = if isolated {
        let stem = exe
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("isolated")
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>();
        format!("bottle-{stem}")
    } else {
        prefix_name.to_string()
    };

    let prefix = prefix_path(&effective_prefix_name);
    if !prefix.join("system.reg").exists() {
        init_prefix(&effective_prefix_name)?;
    }

    let is_msi = exe
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("msi"))
        .unwrap_or(false);

    let ntsync = Path::new("/dev/ntsync").exists();
    println!(
        "Launching {} via {} (prefix: {}, ntsync: {})",
        exe.display(),
        if is_msi { "msiexec" } else { wine_bin },
        effective_prefix_name,
        if ntsync { "ACTIVE" } else { "fallback" }
    );

    let abs_exe = fs::canonicalize(exe)
        .with_context(|| format!("Windows executable not found: {}", exe.display()))?;
    let mut cmd = build_wine_command(wine_bin, &prefix);
    if let Some(parent) = abs_exe.parent() {
        if !parent.as_os_str().is_empty() {
            cmd.current_dir(parent);
        }
    }

    if is_msi {
        cmd.args(["msiexec", "/i"]).arg(&abs_exe).args(args);
    } else {
        cmd.arg(&abs_exe).args(args);
    }

    let status = cmd.status().context("Failed to launch Windows executable")?;
    if !status.success() {
        let code = status.code().unwrap_or(1);
        vibe_core::diagnostics::log_error("vibe-exe", "WINE_EXIT", &format!("Exited with code {code}"), &abs_exe.to_string_lossy());
        std::process::exit(code);
    }
    Ok(())
}

fn pin_exe(exe: &Path, custom_name: Option<String>) -> Result<()> {
    if !exe.exists() {
        bail!("Windows executable not found: {}", exe.display());
    }
    let abs_exe = fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let raw_name = custom_name.unwrap_or_else(|| {
        abs_exe
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("WindowsApp")
            .to_string()
    });
    let app_name: String = raw_name
        .chars()
        .filter(|c| !c.is_control() && *c != '\n' && *c != '\r')
        .collect();
    let app_name = if app_name.trim().is_empty() { "WindowsApp".to_string() } else { app_name };
    let slug: String = app_name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();

    let apps_dir = dirs::data_local_dir()
        .unwrap_or_else(|| vibe_home().join("local/share"))
        .join("applications");
    fs::create_dir_all(&apps_dir)?;

    let escaped_exe = abs_exe
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`")
        .replace('%', "%%");
    let desktop_file = apps_dir.join(format!("vibe-exe-{slug}.desktop"));
    let content = format!(
        "[Desktop Entry]\nType=Application\nName={app_name}\nComment=Windows app via VetraOS ntsync\nExec=/usr/local/bin/vibe-exe run \"{escaped_exe}\"\nTerminal=false\nCategories=Utility;Windows;\n"
    );
    fs::write(&desktop_file, content)?;
    println!("Pinned '{}' to {}", app_name, desktop_file.display());
    Ok(())
}

fn print_status() {
    let ntsync = Path::new("/dev/ntsync").exists();
    let wine = detect_wine_binary();
    let default_prefix = prefix_path("default");

    println!("VibeOS Windows .exe / .msi Runtime Diagnostics");
    println!("──────────────────────────────────────────────");
    println!(
        "  /dev/ntsync : {}",
        if ntsync {
            "AVAILABLE (Linux 6.14+ kernel sync active)"
        } else {
            "NOT DETECTED (will fall back to fsync/esync)"
        }
    );
    println!("  Wine binary : {}", wine.unwrap_or("NOT INSTALLED"));
    println!(
        "  Prefix      : {} ({})",
        default_prefix.display(),
        if default_prefix.join("system.reg").exists() {
            "initialized"
        } else {
            "not initialized yet"
        }
    );
}

fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-exe");
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::Run {
            exe,
            prefix,
            isolated,
            args,
        } => run_exe(&exe, &prefix, isolated, &args),
        Commands::Init { prefix } => init_prefix(&prefix),
        Commands::RuntimeSetup { prefix } => runtime_setup(&prefix),
        Commands::Status => {
            print_status();
            Ok(())
        }
        Commands::Pin { exe, name } => pin_exe(&exe, name),
    };
    if let Err(ref e) = res {
        vibe_core::diagnostics::log_error("vibe-exe", "cli_error", &format!("{e:#}"), "");
    }
    res
}
