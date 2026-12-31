//! Sound devices, keyboard layouts, time zone and default programs for the Settings pages.

use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn answer_of(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{cmd} is not available: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if why.is_empty() { format!("{cmd} did not succeed.") } else { why })
}

// ---- Sound ----------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundDevice {
    /// The lasting name, which the sound system remembers across restarts.
    pub name: String,
    pub label: String,
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoundDevices {
    pub outputs: Vec<SoundDevice>,
    pub inputs: Vec<SoundDevice>,
}

fn parse_sound(json: &str, active: &str) -> Vec<SoundDevice> {
    let list: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let name = d.get("name")?.as_str()?.to_string();
            // Every output also appears as an input that records what is played
            if name.ends_with(".monitor") {
                return None;
            }
            let label = d
                .get("description")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && *s != "(null)")
                .unwrap_or(&name)
                .to_string();
            Some(SoundDevice { active: name == active, name, label })
        })
        .collect()
}

pub fn sound_devices() -> SoundDevices {
    let read = |list: &str, default: &str| {
        let active = answer_of("pactl", &[default]).unwrap_or_default();
        answer_of("pactl", &["-f", "json", "list", list])
            .map(|j| parse_sound(&j, active.trim()))
            .unwrap_or_default()
    };
    SoundDevices {
        outputs: read("sinks", "get-default-sink"),
        inputs: read("sources", "get-default-source"),
    }
}

pub fn use_sound_device(name: &str, is_output: bool) -> Result<(), String> {
    let what = if is_output { "set-default-sink" } else { "set-default-source" };
    answer_of("pactl", &[what, name]).map(|_| ())
}

// ---- Keyboard -------------------------------------------------------------------------------

/// The key that changes between two layouts, in the keyboard system's own words.
pub const LAYOUT_SWITCHES: [(&str, &str); 4] = [
    ("grp:alt_shift_toggle", "Alt+Shift"),
    ("grp:ctrl_shift_toggle", "Ctrl+Shift"),
    ("grp:caps_toggle", "Caps Lock"),
    ("grp:toggle", "Right Alt"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardSettings {
    pub layouts: Vec<String>,
    pub switch: String,
}

fn parse_layouts(lst: &str) -> Vec<(String, String)> {
    lst.lines()
        .skip_while(|l| l.trim() != "! layout")
        .skip(1)
        .take_while(|l| !l.starts_with('!'))
        .filter_map(|l| {
            let (code, name) = l.trim().split_once(char::is_whitespace)?;
            Some((code.to_string(), name.trim().to_string()))
        })
        .filter(|(code, _)| code != "custom")
        .collect()
}

/// Every layout this system knows, as (code, name).
pub fn known_layouts() -> Vec<(String, String)> {
    ["/usr/share/X11/xkb/rules/evdev.lst", "/usr/share/X11/xkb/rules/base.lst"]
        .iter()
        .find_map(|p| fs::read_to_string(p).ok())
        .map(|s| parse_layouts(&s))
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| {
            [("us", "English (US)"), ("ara", "Arabic"), ("fr", "French"), ("de", "German")]
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .to_vec()
        })
}

pub fn keyboard_settings() -> KeyboardSettings {
    let env = fs::read_to_string(env_file()).unwrap_or_default();
    // `vibe-session` uses the same two values when nothing was chosen
    let layouts = env_value(&env, "XKB_DEFAULT_LAYOUT").unwrap_or_else(|| "us,ara".into());
    KeyboardSettings {
        layouts: layouts.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect(),
        switch: env_value(&env, "XKB_DEFAULT_OPTIONS").unwrap_or_else(|| LAYOUT_SWITCHES[0].0.into()),
    }
}

/// Applies at the next login: the window manager reads these values only when it starts.
pub fn save_keyboard(s: &KeyboardSettings) -> Result<(), String> {
    let safe = |v: &str| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "_:,-".contains(c));
    if s.layouts.is_empty() || !s.layouts.iter().all(|l| safe(l)) || !safe(&s.switch) {
        return Err("At least one keyboard layout is needed.".into());
    }
    let path = env_file();
    let old = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        // This file also holds API keys: never write over something that could not be read
        Err(e) => return Err(format!("{} could not be read: {e}", path.display())),
    };
    let text = with_env_value(&old, "XKB_DEFAULT_LAYOUT", &s.layouts.join(","));
    let text = with_env_value(&text, "XKB_DEFAULT_OPTIONS", &s.switch);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::harness::write_secret_file(&path, &text)
}

fn env_file() -> PathBuf {
    crate::vibe_home().join("env")
}

fn env_name(line: &str) -> Option<&str> {
    let line = line.trim_start();
    line.strip_prefix("export ").unwrap_or(line).split_once('=').map(|(k, _)| k.trim())
}

fn env_value(env: &str, key: &str) -> Option<String> {
    let line = env.lines().rfind(|l| env_name(l) == Some(key))?;
    let value = line.split_once('=')?.1.trim().trim_matches(['"', '\'']);
    (!value.is_empty()).then(|| value.to_string())
}

fn with_env_value(env: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = env.lines().filter(|l| env_name(l) != Some(key)).map(String::from).collect();
    lines.push(format!("export {key}='{value}'"));
    lines.join("\n") + "\n"
}

// ---- Time zone ------------------------------------------------------------------------------

pub fn time_zone() -> String {
    answer_of("timedatectl", &["show", "-p", "Timezone", "--value"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn time_zones() -> Vec<String> {
    answer_of("timedatectl", &["list-timezones"])
        .map(|s| s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

/// The system asks for the password in its own window.
pub fn set_time_zone(zone: &str) -> Result<(), String> {
    answer_of("timedatectl", &["set-timezone", zone]).map(|_| ())
}

// ---- Default programs -----------------------------------------------------------------------

pub struct FileRole {
    pub label: &'static str,
    /// The first type decides which programs are offered and which one is shown as chosen.
    pub types: &'static [&'static str],
}

pub const FILE_ROLES: [FileRole; 8] = [
    FileRole { label: "Web pages", types: &["x-scheme-handler/https", "x-scheme-handler/http", "text/html"] },
    FileRole { label: "E-mail", types: &["x-scheme-handler/mailto"] },
    FileRole { label: "Folders", types: &["inode/directory"] },
    FileRole { label: "Text", types: &["text/plain"] },
    FileRole { label: "PDF", types: &["application/pdf"] },
    FileRole { label: "Pictures", types: &["image/png", "image/jpeg", "image/webp", "image/gif"] },
    FileRole { label: "Video", types: &["video/mp4", "video/x-matroska", "video/webm"] },
    FileRole { label: "Music", types: &["audio/mpeg", "audio/flac", "audio/ogg", "audio/x-wav"] },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opener {
    pub id: String,
    pub name: String,
    pub types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChoice {
    pub current: String,
    pub openers: Vec<Opener>,
}

fn openers_in(folders: &[PathBuf]) -> Vec<Opener> {
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for folder in folders {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let id = entry.file_name().to_string_lossy().into_owned();
            // The person's own folder comes first and replaces the system's file of the same name
            if !id.ends_with(".desktop") || !seen.insert(id.clone()) {
                continue;
            }
            if let Some(o) = fs::read_to_string(entry.path()).ok().and_then(|raw| parse_opener(&id, &raw)) {
                all.push(o);
            }
        }
    }
    all.sort_by_key(|o| o.name.to_lowercase());
    all
}

fn parse_opener(id: &str, raw: &str) -> Option<Opener> {
    let main = raw.split("[Desktop Entry]").nth(1)?;
    let main = main.split("\n[").next()?;
    let get = |k: &str| {
        main.lines().find_map(|l| l.split_once('=').filter(|(n, _)| n.trim() == k).map(|(_, v)| v.trim()))
    };
    if get("Hidden") == Some("true") {
        return None;
    }
    let types: Vec<String> =
        get("MimeType")?.split(';').filter(|t| !t.is_empty()).map(String::from).collect();
    Some(Opener { id: id.to_string(), name: get("Name")?.to_string(), types })
}

/// For each entry of `FILE_ROLES`: the program in use and all that can take its place.
pub fn default_programs() -> Vec<RoleChoice> {
    let all = openers_in(&crate::apps::desktop_folders());
    FILE_ROLES
        .iter()
        .map(|role| RoleChoice {
            current: answer_of("xdg-mime", &["query", "default", role.types[0]])
                .map(|s| s.trim().to_string())
                .unwrap_or_default(),
            openers: all.iter().filter(|o| o.types.iter().any(|t| t == role.types[0])).cloned().collect(),
        })
        .collect()
}

/// Only the types that the program itself names: a picture viewer without WebP does not get WebP.
fn types_to_set<'a>(role: &'a FileRole, opener: &Opener) -> Vec<&'a str> {
    role.types.iter().copied().filter(|t| opener.types.iter().any(|o| o == t)).collect()
}

pub fn set_default_program(role: usize, opener: &Opener) -> Result<(), String> {
    let role = FILE_ROLES.get(role).ok_or("Unknown kind of file")?;
    let mut args = vec!["default", opener.id.as_str()];
    args.extend(types_to_set(role, opener));
    answer_of("xdg-mime", &args)?;
    // `xdg-mime` reports success even when it could not write the file
    let now = answer_of("xdg-mime", &["query", "default", role.types[0]])?;
    if now.trim() == opener.id {
        Ok(())
    } else {
        Err(format!("{} could not be made the default.", opener.name))
    }
}

/// True when the computer signs in by itself, so that "Log out" leads straight back to the desktop.
pub fn signs_in_automatically() -> bool {
    let dir = Path::new("/etc/systemd/system/getty@tty1.service.d");
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .any(|s| s.lines().any(|l| !l.trim_start().starts_with('#') && l.contains("--autologin")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_devices_leave_out_the_echo_of_outputs() {
        let json = r#"[
          {"index":1,"name":"alsa_output.usb","description":"USB Headset"},
          {"index":2,"name":"alsa_output.usb.monitor","description":"Monitor of USB Headset"},
          {"index":3,"name":"alsa_input.pci","description":"(null)"}]"#;
        let got = parse_sound(json, "alsa_input.pci");
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].label.as_str(), got[0].active), ("USB Headset", false));
        assert_eq!((got[1].label.as_str(), got[1].active), ("alsa_input.pci", true));
        assert!(parse_sound("not json", "").is_empty());
    }

    #[test]
    fn layouts_come_from_their_own_part_of_the_list() {
        let lst = "! model\n  pc105  Generic\n\n! layout\n  us              English (US)\n  custom  A user-defined custom Layout\n  ara             Arabic\n\n! variant\n  chr  us: Cherokee\n";
        assert_eq!(
            parse_layouts(lst),
            [("us".into(), "English (US)".into()), ("ara".into(), "Arabic".into())]
        );
    }

    #[test]
    fn the_keyboard_choice_keeps_the_keys_in_the_same_file() {
        fs::create_dir_all(crate::vibe_home()).unwrap();
        fs::write(env_file(), "# mine\nexport ANTHROPIC_API_KEY='abc=1'\nXKB_DEFAULT_LAYOUT=\"de\"\n").unwrap();
        assert_eq!(keyboard_settings().layouts, ["de"]);
        let new = KeyboardSettings { layouts: vec!["fr".into(), "ara".into()], switch: "grp:caps_toggle".into() };
        save_keyboard(&new).unwrap();
        assert_eq!(keyboard_settings(), new);
        let text = fs::read_to_string(env_file()).unwrap();
        assert!(text.starts_with("# mine\nexport ANTHROPIC_API_KEY='abc=1'\n"), "{text}");
        assert_eq!(text.matches("XKB_DEFAULT_LAYOUT").count(), 1);
        let bad = KeyboardSettings { layouts: vec!["us'; rm".into()], switch: new.switch };
        assert!(save_keyboard(&bad).is_err());
        assert!(save_keyboard(&KeyboardSettings { layouts: vec![], switch: "grp:toggle".into() }).is_err());
        let _ = fs::remove_file(env_file());
    }

    #[test]
    fn a_program_gets_only_the_types_it_can_open() {
        let raw = "[Desktop Entry]\nName=Viewer\nMimeType=image/png;image/jpeg;\n\n[Desktop Action x]\nName=Other\nMimeType=image/gif;\n";
        let o = parse_opener("viewer.desktop", raw).unwrap();
        assert_eq!(o.name, "Viewer");
        let pictures = FILE_ROLES.iter().find(|r| r.label == "Pictures").unwrap();
        assert_eq!(types_to_set(pictures, &o), ["image/png", "image/jpeg"]);
        assert_eq!(parse_opener("a.desktop", "[Desktop Entry]\nName=A\nHidden=true\nMimeType=text/plain;"), None);
        assert_eq!(parse_opener("b.desktop", "[Desktop Entry]\nName=B\n"), None);
    }
}
