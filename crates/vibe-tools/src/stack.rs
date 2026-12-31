use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use vibe_core::skills::{discover_skills, load_state, save_state};

/// Written when the image is built: what every VetraOS has anyway.
const BASE_PACKAGES: &str = "/usr/share/vibeos/base-packages.txt";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct VibeStackFile {
    name: String,
    description: String,
    apt_packages: Vec<String>,
    flatpak_apps: Vec<String>,
    vscode_extensions: Vec<String>,
    enabled_skills: Vec<String>,
    disabled_skills: Vec<String>,
    extra_skill_repos: Vec<String>,
    /// VS Code's settings.json as text, because TOML has no `null`.
    vscode_settings: String,
}

/// A whole setup in one file: programs, editor and AI skills.
#[derive(Parser)]
#[command(name = "vibe-stack", about = "Save this setup in one file, or set up a computer from one")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Save the added programs, VS Code setup and AI skills of this computer
    Export {
        #[arg(default_value = "my-stack.vibe.toml")]
        output: PathBuf,
        #[arg(long, default_value = "My VetraOS stack")]
        name: String,
    },
    /// Show what a stack file would change, and nothing else
    Show { file: PathBuf },
    /// Show what a stack file changes, ask, and then do it
    Apply {
        file: PathBuf,
        /// Do not ask
        #[arg(long)]
        yes: bool,
    },
}

fn main() -> Result<()> {
    vibe_core::diagnostics::install_panic_hook("vibe-stack");
    let res = match Cli::parse().command {
        Commands::Export { output, name } => export(&output, name),
        Commands::Show { file } => read_stack(&file).map(|s| print!("{}", summary(&s))),
        Commands::Apply { file, yes } => apply(&file, yes),
    };
    if let Err(ref e) = res {
        vibe_core::diagnostics::log_error("vibe-stack", "cli_error", &format!("{e:#}"), "");
    }
    res
}

fn export(output: &Path, name: String) -> Result<()> {
    let (enabled, disabled): (Vec<_>, Vec<_>) = discover_skills().into_iter().partition(|s| s.enabled);
    let base = fs::read_to_string(BASE_PACKAGES).unwrap_or_default();
    let (vscode_settings, left_out) = fs::read_to_string(vscode_settings_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Map<String, Value>>(&raw).ok())
        .map(public_settings)
        .unwrap_or_default();
    let stack = VibeStackFile {
        name,
        description: "A VetraOS setup".into(),
        apt_packages: added_packages(&output_lines("apt-mark", &["showmanual"]), &base),
        flatpak_apps: output_lines("flatpak", &["list", "--app", "--columns=application"]),
        vscode_extensions: output_lines("code", &["--list-extensions"]),
        enabled_skills: enabled.into_iter().map(|s| s.id).collect(),
        disabled_skills: disabled.into_iter().map(|s| s.id).collect(),
        extra_skill_repos: vec![],
        vscode_settings,
    };
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, toml::to_string_pretty(&stack)?)?;
    println!("Saved to {}", output.display());
    print!("{}", summary(&stack));
    if !left_out.is_empty() {
        println!("Left out, because they look private: {}", left_out.join(", "));
    }
    Ok(())
}

fn read_stack(file: &Path) -> Result<VibeStackFile> {
    let raw = fs::read_to_string(file)
        .with_context(|| format!("Could not read stack file {}", file.display()))?;
    let stack: VibeStackFile = toml::from_str(&raw)?;
    // The names end up as arguments of installers that run as administrator
    let lists: [(&str, &[String], fn(&str) -> bool); 4] = [
        ("APT package", &stack.apt_packages, is_apt_name),
        ("Flatpak app", &stack.flatpak_apps, is_plain_id),
        ("VS Code extension", &stack.vscode_extensions, is_plain_id),
        ("skill source", &stack.extra_skill_repos, is_repo),
    ];
    for (kind, names, ok) in lists {
        if let Some(bad) = names.iter().find(|n| !ok(n)) {
            bail!("This is not a valid {kind} name: {bad:?}. Nothing was changed.");
        }
    }
    if !stack.vscode_settings.is_empty() {
        serde_json::from_str::<Map<String, Value>>(&stack.vscode_settings)
            .context("The VS Code settings in this file are damaged. Nothing was changed.")?;
    }
    Ok(stack)
}

fn apply(file: &Path, yes: bool) -> Result<()> {
    let stack = read_stack(file)?;
    println!("{}: {}", stack.name, stack.description);
    print!("{}", summary(&stack));
    if !yes {
        print!("Set this up now? Only do this with a file from someone you trust. [y/N] ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if !matches!(answer.trim(), "y" | "Y" | "yes") {
            println!("Nothing was changed.");
            return Ok(());
        }
    }

    let mut failed: Vec<String> = Vec::new();
    if !stack.apt_packages.is_empty() {
        // One unknown name would make apt install nothing at all
        let (known, unknown): (Vec<_>, Vec<_>) = stack
            .apt_packages
            .iter()
            .cloned()
            .partition(|p| !output_lines("apt-cache", &["show", "--no-all-versions", p]).is_empty());
        failed.extend(unknown);
        if !known.is_empty() && !run("sudo", &["apt-get", "install", "-y", "--"], &known) {
            failed.push("APT packages".into());
        }
    }
    for app in &stack.flatpak_apps {
        if !run("flatpak", &["install", "-y", "--noninteractive", "flathub", app], &[]) {
            failed.push(app.clone());
        }
    }
    for ext in &stack.vscode_extensions {
        if !run("code", &["--install-extension", ext], &[]) {
            failed.push(ext.clone());
        }
    }
    if !stack.vscode_settings.is_empty() {
        if let Err(e) = apply_vscode_settings(&vscode_settings_path(), &stack.vscode_settings) {
            failed.push(format!("VS Code settings ({e:#})"));
        }
    }
    for repo in &stack.extra_skill_repos {
        if !run("npx", &["skills", "add", "--", repo], &[]) {
            failed.push(repo.clone());
        }
    }
    let mut state = load_state();
    state.disabled = stack.disabled_skills;
    save_state(&state)?;
    if !run("vibe-skills", &["sync"], &[]) {
        failed.push("AI skills".into());
    }

    if failed.is_empty() {
        println!("Done: {} is set up.", stack.name);
        Ok(())
    } else {
        bail!("Set up, except for: {}", failed.join(", "))
    }
}

fn summary(stack: &VibeStackFile) -> String {
    let mut text = String::new();
    for (title, names) in [
        ("APT packages", &stack.apt_packages),
        ("Flatpak apps", &stack.flatpak_apps),
        ("VS Code extensions", &stack.vscode_extensions),
        ("Skill sources", &stack.extra_skill_repos),
        ("AI skills switched off", &stack.disabled_skills),
    ] {
        if !names.is_empty() {
            text += &format!("  {title} ({}): {}\n", names.len(), names.join(", "));
        }
    }
    if !stack.vscode_settings.is_empty() {
        text += &format!("  VS Code settings:\n{}\n", stack.vscode_settings);
    }
    if text.is_empty() {
        text = "  Nothing beyond what every VetraOS has.\n".into();
    }
    text
}

/// What the person added: without the image's own packages and those for one computer's hardware.
fn added_packages(manual: &[String], base: &str) -> Vec<String> {
    let base: BTreeSet<&str> = base.lines().map(str::trim).collect();
    let hardware = ["linux-", "firmware-", "nvidia-", "grub-", "shim-"];
    manual
        .iter()
        .filter(|p| !base.contains(p.as_str()) && !hardware.iter().any(|h| p.starts_with(h)))
        .cloned()
        .collect()
}

/// The settings as text without anything that looks like a password, and the names left out.
fn public_settings(all: Map<String, Value>) -> (String, Vec<String>) {
    let private = |key: &str| {
        let key = key.to_lowercase();
        ["token", "password", "secret", "apikey", "api_key", "credential", ".env"]
            .iter()
            .any(|w| key.contains(w))
    };
    let (hidden, open): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|(k, v)| private(k) || private(&v.to_string()));
    let open: Map<String, Value> = open.into_iter().collect();
    let text = if open.is_empty() {
        String::new()
    } else {
        serde_json::to_string_pretty(&open).unwrap_or_default()
    };
    (text, hidden.into_iter().map(|(k, _)| k).collect())
}

/// Adds to the person's settings and keeps the old file next to it.
fn apply_vscode_settings(path: &Path, new: &str) -> Result<()> {
    let new: Map<String, Value> = serde_json::from_str(new)?;
    let mut all = match fs::read_to_string(path) {
        Ok(raw) if !raw.trim().is_empty() => {
            let old = serde_json::from_str::<Map<String, Value>>(&raw)
                .context("your settings.json has comments, so it was left as it is")?;
            fs::write(path.with_extension("json.before-stack"), &raw)?;
            old
        }
        _ => Map::new(),
    };
    all.extend(new);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(&all)? + "\n")?;
    Ok(())
}

fn vscode_settings_path() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("Code/User/settings.json")
}

fn is_apt_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+.-:".contains(c))
        // apt reads a trailing minus as "remove this package"
        && !s.ends_with(['-', '+'].as_slice())
        || s.ends_with("++") && is_apt_name(s.trim_end_matches('+'))
}

fn is_plain_id(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn is_repo(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !s.contains("..")
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:@".contains(c))
}

fn output_lines(program: &str, args: &[&str]) -> Vec<String> {
    let Ok(out) = Command::new(program).args(args).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn run(program: &str, args: &[&str], more: &[String]) -> bool {
    Command::new(program).args(args).args(more).status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_person_added_is_saved() {
        let manual = ["labwc", "htop", "linux-image-amd64", "firmware-realtek", "gimp"].map(String::from);
        assert_eq!(added_packages(&manual, "labwc\nbash\n"), ["htop", "gimp"]);
    }

    #[test]
    fn private_settings_stay_here() {
        let all = serde_json::from_str(
            r#"{"editor.fontSize":14,"foo.apiToken":"x","terminal.env":{"MY_SECRET":"y"}}"#,
        )
        .unwrap();
        let (text, hidden) = public_settings(all);
        assert!(text.contains("editor.fontSize") && !text.contains("SECRET") && !text.contains("apiToken"));
        assert_eq!(hidden.len(), 2);
    }

    #[test]
    fn names_cannot_become_options_or_removals() {
        for good in ["htop", "g++", "libstdc++6", "python3.13", "gcc:amd64"] {
            assert!(is_apt_name(good), "{good}");
        }
        for bad in ["-y", "htop-", "htop+", "a b", "", "/etc/x.deb", "Foo;rm"] {
            assert!(!is_apt_name(bad), "{bad}");
        }
        assert!(is_plain_id("org.gimp.GIMP") && !is_plain_id("--uninstall") && !is_plain_id("a/b"));
        assert!(is_repo("owner/repo") && !is_repo("../x") && !is_repo("-g"));
    }

    #[test]
    fn stack_files_are_checked_and_old_ones_still_read() {
        let dir = std::env::temp_dir().join(format!("vetra-stack-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.toml");
        fs::write(&file, "name='a'\ndescription='b'\nenabled_skills=[]\ndisabled_skills=['x']\n").unwrap();
        assert_eq!(read_stack(&file).unwrap().disabled_skills, ["x"]);
        fs::write(&file, "name='a'\napt_packages=['htop','-oDpkg::Pre-Invoke=sh']\n").unwrap();
        assert!(read_stack(&file).is_err());

        let full = VibeStackFile {
            apt_packages: vec!["htop".into()],
            vscode_settings: "{\n  \"a\": null\n}".into(),
            ..Default::default()
        };
        fs::write(&file, toml::to_string_pretty(&full).unwrap()).unwrap();
        assert_eq!(read_stack(&file).unwrap().vscode_settings, full.vscode_settings);

        let settings = dir.join("settings.json");
        fs::write(&settings, r#"{"a":1,"keep":2}"#).unwrap();
        apply_vscode_settings(&settings, r#"{"a":3}"#).unwrap();
        let now: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(now, serde_json::json!({"a":3,"keep":2}));
        assert!(dir.join("settings.json.before-stack").is_file());
        fs::write(&settings, "// mine\n{\"a\":1}").unwrap();
        assert!(apply_vscode_settings(&settings, r#"{"a":3}"#).is_err());
        assert!(fs::read_to_string(&settings).unwrap().starts_with("// mine"));
        let _ = fs::remove_dir_all(&dir);
    }
}
