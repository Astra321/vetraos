//! Screens: what is connected, changing it safely, and keeping the choice.
//!
//! A new mode can leave the screen black, and then nobody can press a button. The change is therefore
//! made by a separate program (`vetra-display-try`) that takes it back unless it hears "keep".

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::runtime::runtime_path;

const TRY_PROGRAM: &str = "/usr/local/bin/vetra-display-try";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayOutput {
    pub name: String,
    pub enabled: bool,
    pub current_mode: String,
    pub scale: String,
    pub position: String,
    pub transform: String,
    pub modes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDisplay {
    pub output: String,
    pub value: String,
    pub seconds_left: u64,
}

pub fn list_displays() -> Vec<DisplayOutput> {
    let Ok(out) = Command::new("wlr-randr").output() else {
        return Vec::new();
    };
    parse_displays(&String::from_utf8_lossy(&out.stdout))
}

fn parse_displays(txt: &str) -> Vec<DisplayOutput> {
    let mut displays: Vec<DisplayOutput> = Vec::new();
    for line in txt.lines().filter(|l| !l.trim().is_empty()) {
        if !line.starts_with(char::is_whitespace) {
            displays.push(DisplayOutput {
                name: line.split_whitespace().next().unwrap_or("").to_string(),
                enabled: true,
                current_mode: "Auto".into(),
                scale: "1.0".into(),
                position: String::new(),
                transform: "normal".into(),
                modes: Vec::new(),
            });
            continue;
        }
        let Some(d) = displays.last_mut() else { continue };
        let line = line.trim();
        if let Some(v) = line.strip_prefix("Scale:") {
            d.scale = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Enabled:") {
            d.enabled = v.trim() == "yes";
        } else if let Some(v) = line.strip_prefix("Position:") {
            d.position = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Transform:") {
            d.transform = v.trim().to_string();
        } else if line.contains("px,") && line.contains("Hz") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let mode = format!("{}@{}", parts[0], parts[2].trim_end_matches(','));
                // "(current)" alone, or "(preferred, current)"
                if line.contains("current)") {
                    d.current_mode = mode.clone();
                }
                if !d.modes.contains(&mode) && d.modes.len() < 8 {
                    d.modes.push(mode);
                }
            }
        }
    }
    displays
}

/// Changes the mode (`what` = "mode") or the size of everything ("scale") for 15 seconds.
pub fn try_display(output: &str, what: &str, new: &str, old: &str) -> Result<(), String> {
    let out = Command::new(TRY_PROGRAM)
        .args([output, what, new, old])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("The display settings program is missing: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if why.is_empty() { "The display did not accept this setting.".into() } else { why })
}

/// The change that still waits for an answer, also when the panel was closed in between.
pub fn pending_display() -> Option<PendingDisplay> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    parse_pending(&fs::read_to_string(runtime_path("vetra-display.pending")).ok()?, now)
}

fn parse_pending(raw: &str, now: u64) -> Option<PendingDisplay> {
    let mut parts = raw.trim_end().split('\t');
    let deadline: u64 = parts.next()?.parse().ok()?;
    let output = parts.next()?.to_string();
    let value = parts.next()?.to_string();
    (deadline > now).then(|| PendingDisplay { output, value, seconds_left: deadline - now })
}

/// "Keep" saves the arrangement for the next start; otherwise the old setting returns at once.
pub fn answer_display(keep: bool) -> Result<String, String> {
    if pending_display().is_none() {
        return Err("The time was over, and the old setting is back.".into());
    }
    fs::write(runtime_path("vetra-display.answer"), if keep { "keep" } else { "back" })
        .map_err(|e| e.to_string())?;
    // The helper removes its note as soon as it has read the answer
    for _ in 0..20 {
        if pending_display().is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !keep {
        return Ok("The old display setting is back.".into());
    }
    let folder = dirs::home_dir().ok_or("No home folder")?.join(".config/kanshi");
    save_arrangement(&folder, &list_displays())?;
    restart_kanshi();
    Ok("Kept. This setting also applies after a restart.".into())
}

/// `kanshi` uses the first profile that names exactly the connected screens. One profile per set of
/// screens is kept in our own file; the person's own file only gets a line that includes it.
fn save_arrangement(folder: &Path, displays: &[DisplayOutput]) -> Result<(), String> {
    let (name, profile) = kanshi_profile(displays)?;
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let ours = folder.join("vetra.conf");
    let mut text = String::from("# Written by VetraOS Settings. Your own profiles belong in the file `config`.\n");
    let old = fs::read_to_string(&ours).unwrap_or_default();
    for block in old.split_inclusive("}\n") {
        let Some(start) = block.find("profile ") else { continue };
        if !block[start..].starts_with(&format!("profile {name} ")) {
            text.push_str(&block[start..]);
        }
    }
    text.push_str(&profile);
    crate::harness::write_secret_file(&ours, &text)?;

    let config = folder.join("config");
    let mine = match fs::read_to_string(&config) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{} could not be read: {e}", config.display())),
    };
    let include = format!("include {}", ours.display());
    if mine.lines().any(|l| l.trim() == include) {
        return Ok(());
    }
    let sep = if mine.is_empty() || mine.ends_with('\n') { "" } else { "\n" };
    // Added at the end: a profile of the person's own keeps its precedence
    crate::harness::write_secret_file(&config, &format!("{mine}{sep}{include}\n"))
}

fn kanshi_profile(displays: &[DisplayOutput]) -> Result<(String, String), String> {
    let safe = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.,@".contains(c));
    let mut sorted: Vec<&DisplayOutput> = displays.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    if sorted.is_empty() || !sorted.iter().any(|d| d.enabled) {
        return Err("No active display was found, so nothing was saved.".into());
    }
    let mut lines = String::new();
    for d in &sorted {
        if !safe(&d.name) {
            return Err(format!("The display name \"{}\" cannot be saved.", d.name));
        }
        if !d.enabled {
            lines.push_str(&format!("\toutput {} disable\n", d.name));
            continue;
        }
        lines.push_str(&format!("\toutput {} enable", d.name));
        if d.current_mode != "Auto" && safe(&d.current_mode) {
            lines.push_str(&format!(" mode {}Hz", d.current_mode));
        }
        for (key, value) in [("position", &d.position), ("transform", &d.transform), ("scale", &d.scale)] {
            if safe(value) {
                lines.push_str(&format!(" {key} {value}"));
            }
        }
        lines.push('\n');
    }
    let name = format!("vetra_{}", sorted.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join("_"));
    let block = format!("profile {name} {{\n{lines}}}\n");
    Ok((name, block))
}

fn restart_kanshi() {
    let reloaded = Command::new("kanshictl")
        .arg("reload")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !reloaded {
        // It ends by itself when there is no settings file, so it may not be running yet
        let _ = Command::new("setsid")
            .args(["-f", "sh", "-c", "pkill -x -u \"$(id -u)\" kanshi; exec kanshi"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = r#"eDP-1 "AU Optronics 0x82ED (eDP-1)"
  Make: AU Optronics
  Physical size: 344x193 mm
  Enabled: yes
  Modes:
    1920x1080 px, 60.001999 Hz
    1920x1080 px, 144.003006 Hz (preferred, current)
  Position: 0,0
  Transform: normal
  Scale: 1.250000
  Adaptive Sync: disabled
HDMI-A-1 "TV"
  Enabled: no
  Modes:
    3840x2160 px, 60.000000 Hz (preferred)
"#;

    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vetra-displays-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn screens_are_read_with_everything_a_profile_needs() {
        let d = parse_displays(TWO);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].current_mode, "1920x1080@144.003006");
        assert_eq!((d[0].position.as_str(), d[0].scale.as_str()), ("0,0", "1.250000"));
        assert_eq!(d[0].modes.len(), 2);
        assert!(!d[1].enabled);
        assert_eq!(d[1].current_mode, "Auto");
    }

    #[test]
    fn a_kept_setting_names_every_screen_and_leaves_the_own_file_alone() {
        let dir = folder("keep");
        fs::write(dir.join("config"), "profile mine {\n\toutput DP-9 enable\n}").unwrap();
        let both = parse_displays(TWO);
        save_arrangement(&dir, &both).unwrap();
        save_arrangement(&dir, &both[..1]).unwrap();
        // The same screens again replace their own profile only
        let mut changed = both.clone();
        changed[0].scale = "1.000000".into();
        save_arrangement(&dir, &changed).unwrap();

        let ours = fs::read_to_string(dir.join("vetra.conf")).unwrap();
        assert_eq!(ours.matches("profile ").count(), 2, "{ours}");
        assert!(ours.contains("output HDMI-A-1 disable"));
        assert!(ours.contains(
            "output eDP-1 enable mode 1920x1080@144.003006Hz position 0,0 transform normal scale 1.000000"
        ));
        let config = fs::read_to_string(dir.join("config")).unwrap();
        assert!(config.starts_with("profile mine {\n\toutput DP-9 enable\n}\ninclude "), "{config}");
        assert_eq!(config.matches("include ").count(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_strange_name_never_reaches_the_file() {
        let mut d = parse_displays(TWO);
        d[0].name = "x } exec rm".into();
        assert!(kanshi_profile(&d).is_err());
        assert!(kanshi_profile(&[]).is_err());
    }

    #[test]
    fn the_question_ends_with_the_time() {
        let raw = "115\teDP-1\t1920x1080@60\n";
        assert_eq!(parse_pending(raw, 100).unwrap().seconds_left, 15);
        assert_eq!(parse_pending(raw, 115), None);
        assert_eq!(parse_pending("broken", 1), None);
    }
}
