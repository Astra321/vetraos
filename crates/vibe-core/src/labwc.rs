//! The window manager's settings file (`rc.xml`), and settings files that updates bring along.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::harness::write_secret_file;

/// The same text with every comment blanked out, so positions stay valid.
fn without_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        let end = rest[start..].find("-->").map_or(rest.len(), |e| start + e + 3);
        out.push_str(&rest[..start]);
        out.extend(std::iter::repeat_n(' ', end - start));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// "S-W-a" and "W-S-A" are the same shortcut.
fn same_key_form(key: &str) -> String {
    let mut parts: Vec<String> = key.split('-').map(str::to_lowercase).collect();
    let last = parts.pop().unwrap_or_default();
    parts.sort();
    parts.push(last);
    parts.join("-")
}

/// Every shortcut as (key as written, the complete `<keybind>` element).
fn shortcuts(xml: &str) -> Vec<(String, String)> {
    let clean = without_comments(xml);
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = clean[at..].find("<keybind ").map(|p| p + at) {
        let Some(end) = clean[start..].find("</keybind>").map(|p| start + p + "</keybind>".len()) else {
            break;
        };
        let head = &clean[start..end];
        if let Some(key) = head.split("key=\"").nth(1).and_then(|k| k.split('"').next()) {
            found.push((key.to_string(), xml[start..end].to_string()));
        }
        at = end;
    }
    found
}

/// Adds shortcuts that are new in `delivered`. One that the person already uses for something else is
/// left alone, and so is one that was in `before` and is missing now: they removed it.
fn add_new_shortcuts(mine: &str, delivered: &str, before: &str) -> (String, Vec<String>) {
    let taken: Vec<String> = shortcuts(mine)
        .iter()
        .chain(&shortcuts(before))
        .map(|(k, _)| same_key_form(k))
        .collect();
    let new: Vec<(String, String)> = shortcuts(delivered)
        .into_iter()
        .filter(|(k, _)| !taken.contains(&same_key_form(k)))
        .collect();
    let Some(at) = without_comments(mine).rfind("</keyboard>") else {
        return (mine.to_string(), Vec::new());
    };
    if new.is_empty() {
        return (mine.to_string(), Vec::new());
    }
    let mut add = String::from("  <!-- Added by a VetraOS update -->\n");
    for (_, element) in &new {
        add.push_str(&format!("    {element}\n"));
    }
    let text = format!("{}{add}  {}", &mine[..at], &mine[at..]);
    (text, new.into_iter().map(|(k, _)| k).collect())
}

/// Files in the home folder that an update may renew.
const DELIVERED: [&str; 7] = [
    ".config/labwc/rc.xml",
    ".config/labwc/menu.xml",
    ".config/mako/config",
    ".config/alacritty/alacritty.toml",
    ".config/gtk-3.0/gtk.css",
    ".config/gtk-4.0/gtk.css",
    ".profile",
];

/// Brings new versions of the delivered settings into an existing home folder. A file the person never
/// changed is replaced; in a changed `rc.xml` only new shortcuts are added, after a copy was made.
/// `store` remembers what was delivered last. Returns what was done.
fn sync_settings_in(home: &Path, skel: &Path, store: &Path) -> Vec<String> {
    let mut done = Vec::new();
    for name in DELIVERED {
        let Ok(new) = fs::read_to_string(skel.join(name)) else { continue };
        let (mine_path, store_path) = (home.join(name), store.join(name));
        let before = fs::read_to_string(&store_path).ok();
        let remember = || {
            if let Some(dir) = store_path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            write_secret_file(&store_path, &new)
        };
        if before.as_deref() == Some(new.as_str()) {
            continue;
        }
        let mine = match fs::read_to_string(&mine_path) {
            Ok(s) => s,
            // Missing: the person may have deleted it on purpose. Unreadable: leave it alone.
            Err(_) => continue,
        };
        let result = if mine == new {
            remember()
        } else if before.as_deref() == Some(mine.as_str()) {
            replace(&mine_path, &new).and_then(|_| {
                done.push(format!("{name}: new version"));
                remember()
            })
        } else if name.ends_with("rc.xml") {
            let (text, keys) = add_new_shortcuts(&mine, &new, before.as_deref().unwrap_or(""));
            let saved = if keys.is_empty() {
                Ok(())
            } else {
                fs::copy(&mine_path, mine_path.with_extension("xml.before-update"))
                    .map_err(|e| e.to_string())
                    .and_then(|_| replace(&mine_path, &text))
                    .map(|_| done.push(format!("{name}: new shortcuts {}", keys.join(", "))))
            };
            saved.and_then(|_| remember())
        } else {
            remember()
        };
        if let Err(e) = result {
            done.push(format!("{name}: not updated ({e})"));
        }
    }
    done
}

/// Writes in one step and keeps the file's permissions.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    // A settings file that is a link (into a dotfiles folder) stays one
    let real = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let mode = fs::metadata(&real).map_err(|e| e.to_string())?.permissions();
    write_secret_file(&real, text)?;
    fs::set_permissions(&real, mode).map_err(|e| e.to_string())
}

/// Runs at every start of the session, before the window manager reads its settings.
pub fn sync_settings() -> Vec<String> {
    let Some(home) = dirs::home_dir() else { return Vec::new() };
    sync_settings_in(&home, Path::new("/etc/skel"), &crate::vibe_home().join("delivered"))
}

fn rc_path() -> Result<PathBuf, String> {
    Ok(dirs::home_dir().ok_or("No home folder")?.join(".config/labwc/rc.xml"))
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointerSettings {
    pub natural_scroll: bool,
    pub tap: bool,
    pub left_handed: bool,
    pub speed: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Mouse,
    Touchpad,
}

impl Pointer {
    fn category(self) -> &'static str {
        match self {
            Pointer::Mouse => "non-touch",
            Pointer::Touchpad => "touchpad",
        }
    }
}

fn device_range(clean: &str, category: &str) -> Option<(usize, usize)> {
    let start = clean.find(&format!("<device category=\"{category}\">"))?;
    let end = start + clean[start..].find("</device>")?;
    Some((clean[start..].find('>')? + start + 1, end))
}

fn device_option(xml: &str, category: &str, option: &str) -> Option<String> {
    let clean = without_comments(xml);
    let (from, to) = device_range(&clean, category)?;
    let body = &clean[from..to];
    let value = body.split(&format!("<{option}>")).nth(1)?.split("</").next()?;
    Some(value.trim().to_string())
}

fn set_device_option(xml: &str, category: &str, option: &str, value: &str) -> Result<String, String> {
    let clean = without_comments(xml);
    let line = format!("<{option}>{value}</{option}>");
    if let Some((from, to)) = device_range(&clean, category) {
        let (open, close) = (format!("<{option}>"), format!("</{option}>"));
        if let Some(a) = clean[from..to].find(&open).map(|p| from + p) {
            if let Some(b) = clean[a..to].find(&close).map(|p| a + p + close.len()) {
                return Ok(format!("{}{line}{}", &xml[..a], &xml[b..]));
            }
        }
        return Ok(format!("{}\n      {line}{}", &xml[..from], &xml[from..]));
    }
    let device = format!("\n    <device category=\"{category}\">\n      {line}\n    </device>");
    if let Some(p) = clean.find("<libinput>").map(|p| p + "<libinput>".len()) {
        return Ok(format!("{}{device}{}", &xml[..p], &xml[p..]));
    }
    let end = ["</labwc_config>", "</openbox_config>"]
        .iter()
        .find_map(|e| clean.rfind(e))
        .ok_or("rc.xml has a form that Settings does not understand.")?;
    Ok(format!("{}\n  <libinput>{device}\n  </libinput>\n{}", &xml[..end], &xml[end..]))
}

pub fn pointer_settings(which: Pointer) -> PointerSettings {
    let xml = rc_path().ok().and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    let yes = |o: &str| device_option(&xml, which.category(), o).is_some_and(|v| v == "yes" || v == "true");
    PointerSettings {
        natural_scroll: yes("naturalScroll"),
        // Touchpads tap by default in labwc
        tap: device_option(&xml, which.category(), "tap").is_none_or(|v| v == "yes" || v == "true"),
        left_handed: yes("leftHanded"),
        speed: device_option(&xml, which.category(), "accelSpeed")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0),
    }
}

/// `option` is labwc's own name, such as `naturalScroll`. The change applies at once.
pub fn set_pointer(which: Pointer, option: &str, value: &str) -> Result<(), String> {
    let path = rc_path()?;
    let xml = fs::read_to_string(&path).map_err(|e| format!("rc.xml could not be read: {e}"))?;
    replace(&path, &set_device_option(&xml, which.category(), option, value)?)?;
    reconfigure()
}

pub fn reconfigure() -> Result<(), String> {
    let ok = Command::new("labwc")
        .arg("--reconfigure")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    ok.then_some(()).ok_or_else(|| "Saved. It applies after the next login.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELIVERED_RC: &str = include_str!("../../../os/mkosi.extra/etc/skel/.config/labwc/rc.xml");

    struct Home(PathBuf);
    impl Home {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("vetra-labwc-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            for f in DELIVERED {
                for part in ["home", "skel"] {
                    fs::create_dir_all(d.join(part).join(f).parent().unwrap()).unwrap();
                }
            }
            Self(d)
        }
        fn put(&self, part: &str, text: &str) {
            fs::write(self.0.join(part).join(DELIVERED[0]), text).unwrap();
        }
        fn mine(&self) -> String {
            fs::read_to_string(self.0.join("home").join(DELIVERED[0])).unwrap()
        }
        fn sync(&self) -> Vec<String> {
            sync_settings_in(&self.0.join("home"), &self.0.join("skel"), &self.0.join("store"))
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn rc(keys: &[(&str, &str)]) -> String {
        let binds: String = keys
            .iter()
            .map(|(k, c)| format!("<keybind key=\"{k}\"><action name=\"Execute\" command=\"{c}\"/></keybind>\n"))
            .collect();
        format!("<labwc_config>\n<keyboard>\n<!-- <keybind key=\"W-z\"></keybind> -->\n{binds}</keyboard>\n</labwc_config>\n")
    }

    #[test]
    fn a_new_shortcut_arrives_and_an_own_one_is_never_lost() {
        let h = Home::new("shortcuts");
        let own = rc(&[("W-e", "thunar"), ("S-W-n", "my-notes")]);
        h.put("home", &own);
        h.put("skel", &rc(&[("W-e", "vetra-files"), ("W-S-N", "other"), ("W-n", "notices"), ("W-z", "z")]));
        let done = h.sync();
        assert_eq!(done, [".config/labwc/rc.xml: new shortcuts W-n, W-z"]);
        let mine = h.mine();
        assert!(mine.contains("thunar") && mine.contains("my-notes") && mine.contains("notices"));
        assert!(!mine.contains("vetra-files") && !mine.contains("\"other\""));
        let copy = h.0.join("home/.config/labwc/rc.xml.before-update");
        assert_eq!(fs::read_to_string(copy).unwrap(), own);
        // Nothing twice
        assert!(h.sync().is_empty());
        assert_eq!(h.mine(), mine);
    }

    #[test]
    fn a_removed_shortcut_stays_removed() {
        let h = Home::new("removed");
        h.put("home", &rc(&[("W-a", "a"), ("W-b", "b")]));
        h.put("skel", &rc(&[("W-a", "a"), ("W-b", "b")]));
        assert!(h.sync().is_empty());
        h.put("home", &rc(&[("W-a", "a")]));
        h.put("skel", &rc(&[("W-a", "a"), ("W-b", "b"), ("W-c", "c")]));
        assert_eq!(h.sync(), [".config/labwc/rc.xml: new shortcuts W-c"]);
        assert!(!h.mine().contains("W-b"));
    }

    #[test]
    fn an_unchanged_file_is_replaced_and_a_deleted_one_stays_away() {
        let h = Home::new("unchanged");
        let (v1, v2) = (rc(&[("W-a", "a")]), rc(&[("W-a", "better")]));
        h.put("home", &v1);
        h.put("skel", &v1);
        h.sync();
        h.put("skel", &v2);
        assert_eq!(h.sync(), [".config/labwc/rc.xml: new version"]);
        assert_eq!(h.mine(), v2);
        fs::remove_file(h.0.join("home").join(DELIVERED[0])).unwrap();
        h.put("skel", &v1);
        assert!(h.sync().is_empty());
        assert!(!h.0.join("home").join(DELIVERED[0]).exists());
    }

    #[test]
    fn pointer_settings_change_only_their_own_line() {
        let touchpad = set_device_option(DELIVERED_RC, "touchpad", "accelSpeed", "0.5").unwrap();
        assert_eq!(device_option(&touchpad, "touchpad", "accelSpeed").as_deref(), Some("0.5"));
        assert_eq!(touchpad.replace("0.5</accelSpeed>", "0.2</accelSpeed>"), DELIVERED_RC);

        let mouse = set_device_option(DELIVERED_RC, "non-touch", "leftHanded", "yes").unwrap();
        assert_eq!(device_option(&mouse, "non-touch", "leftHanded").as_deref(), Some("yes"));
        assert_eq!(device_option(&mouse, "touchpad", "leftHanded"), None);
        let both = set_device_option(&mouse, "non-touch", "accelSpeed", "-0.3").unwrap();
        assert_eq!(both.matches("category=\"non-touch\"").count(), 1);

        let bare = "<labwc_config>\n<!-- <libinput> -->\n</labwc_config>";
        let made = set_device_option(bare, "non-touch", "leftHanded", "yes").unwrap();
        assert_eq!(device_option(&made, "non-touch", "leftHanded").as_deref(), Some("yes"));
        assert!(set_device_option("no xml", "touchpad", "tap", "yes").is_err());
    }

    #[test]
    fn the_delivered_file_has_no_shortcut_twice() {
        let mut keys: Vec<String> = shortcuts(DELIVERED_RC).iter().map(|(k, _)| same_key_form(k)).collect();
        let all = keys.len();
        assert!(all > 30);
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all);
    }
}
