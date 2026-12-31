mod glyphs;
mod theme;
mod ui;
#[path = "installer_view.rs"]
mod view;

use iced::{window, Alignment, Color, Element, Length, Padding, Task, Theme};
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use std::thread;
use theme::*;

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vetra-install-gui");
    let settings = window::Settings {
        size: iced::Size::new(960.0, 660.0),
        min_size: Some(iced::Size::new(780.0, 520.0)),
        position: window::Position::Centered,
        decorations: true,
        resizable: true,
        platform_specific: ui::window_named("vetra-install-gui"),
        ..window::Settings::default()
    };

    iced::application("VetraOS Setup", InstallerApp::update, InstallerApp::view)
    .theme(|_| Theme::Dark)
    .window(settings)
    .font(ICON_FONT)
    .default_font(INTER)
    .run_with(InstallerApp::new)
}

fn spawn_bg<T, F>(f: F, on_panic: T) -> Task<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            thread::spawn(move || {
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
                    .unwrap_or(on_panic);
                let _ = tx.send(res);
            });
            rx.await.ok()
        },
        |opt| opt,
    )
    .then(|opt| match opt {
        Some(v) => Task::done(v),
        None => Task::none(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Welcome,
    Region,
    Disk,
    Account,
    Confirm,
}

#[derive(Debug, Clone)]
struct Scan {
    parts: Vec<PartEntry>,
    has_bitlocker: bool,
}

#[derive(Debug, Clone, Default)]
struct PartEntry {
    path: String,
    size_gb: f64,
    fstype: String,
    label: String,
    mountpoint: String,
    is_efi: bool,
    is_windows: bool,
    is_live_medium: bool,
    is_removable: bool,
    /// Holds encrypted, RAID, LVM or other data that formatting would break
    is_protected_fs: bool,
}

/// Smallest partition the installer accepts, in GB (the same limit as `koda-installer`)
const MIN_ROOT_GB: f64 = 18.0;

impl PartEntry {
    fn can_be_root(&self) -> bool {
        !self.is_windows
            && !self.is_efi
            && !self.is_live_medium
            && !self.is_protected_fs
            && self.size_gb >= MIN_ROOT_GB
    }

    /// Nothing to lose here: no filesystem at all.
    fn is_empty(&self) -> bool {
        self.fstype == "unformatted"
    }

    /// An earlier installation, with the person's files in it.
    fn is_vetraos(&self) -> bool {
        !self.is_empty() && self.label.to_ascii_lowercase().contains("vetraos")
    }

    fn erase_warning(&self) -> String {
        let at = format!("{} ({:.1} GB", self.path, self.size_gb);
        if self.is_empty() {
            format!("{at}) will be formatted.")
        } else if self.is_vetraos() {
            format!("{at}) holds an installed VetraOS. That system and ALL FILES in it will be erased. This cannot be undone.")
        } else {
            let label = if self.label.is_empty() { String::new() } else { format!(", \"{}\"", self.label) };
            format!("EVERYTHING on {at}, {}{label}) will be erased. This cannot be undone.", self.fstype)
        }
    }
}

/// Language, its name, and the keyboard and time zone that usually go with it
const LANGUAGES: [(&str, &str, &str, &str); 8] = [
    ("en_US.UTF-8", "English (US)", "us", "America/New_York"),
    ("en_GB.UTF-8", "English (UK)", "gb", "Europe/London"),
    ("ar_EG.UTF-8", "Arabic (Egypt)", "us,ara", "Africa/Cairo"),
    ("ar_SA.UTF-8", "Arabic (Saudi Arabia)", "us,ara", "Asia/Riyadh"),
    ("fr_FR.UTF-8", "French", "fr", "Europe/Paris"),
    ("de_DE.UTF-8", "German", "de", "Europe/Berlin"),
    ("es_ES.UTF-8", "Spanish", "es", "Europe/Madrid"),
    ("tr_TR.UTF-8", "Turkish", "tr", "Europe/Istanbul"),
];

/// Layouts without Latin letters: with one of them first, nobody could type a username.
/// Keep in step with `koda-installer`.
const NON_LATIN: [&str; 32] = [
    "af", "am", "ara", "bd", "bg", "by", "et", "ge", "gr", "il", "in", "iq", "ir", "kg", "kh", "kz", "la", "lk",
    "ma", "mk", "mm", "mn", "mv", "np", "pk", "rs", "ru", "sy", "th", "tj", "ua", "custom",
];

fn put_latin_first(layouts: &mut Vec<String>) {
    match layouts.iter().position(|l| !NON_LATIN.contains(&l.as_str())) {
        Some(i) => layouts.swap(0, i),
        None => {
            layouts.insert(0, "us".into());
            layouts.truncate(4);
        }
    }
}

/// The part of a device path a person types to confirm, such as `nvme0n1p7`.
fn short_dev(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[derive(Debug, Clone)]
enum Message {
    LoadedDisks(Result<Scan, String>),
    LoadedRegions(Vec<String>, Vec<(String, String)>),
    RefreshDisks,
    GoStep(Step),
    SelectRoot(String),
    SelectEfi(String),
    OpenGParted,
    AutoPrepDisk,
    UsernameChanged(String),
    PasswordChanged(String),
    PasswordAgainChanged(String),
    EraseConfirmChanged(String),
    HostnameChanged(String),
    SetFsType(String),
    SetTimezone(String),
    SetLanguage(usize),
    ZoneSearch(String),
    LayoutSearch(String),
    ToggleLayout(String),
    ToggleAutologin,
    ToggleShowPassword,
    ToggleRecoveryKey,
    LaunchInstall,
    InstallFinished(Result<(), String>),
}

struct InstallerApp {
    step: Step,
    is_live_boot: bool,
    is_uefi: bool,
    installing: bool,
    partitions: Vec<PartEntry>,
    selected_root: String,
    selected_efi: String,
    username: String,
    password: String,
    password_again: String,
    erase_confirm: String,
    hostname: String,
    fs_type: String,
    timezone: String,
    language: usize,
    layouts: Vec<String>,
    zones: Vec<String>,
    known_layouts: Vec<(String, String)>,
    zone_search: String,
    layout_search: String,
    autologin: bool,
    show_password: bool,
    has_bitlocker: bool,
    recovery_key_ready: bool,
    status: String,
}

fn scan_partitions() -> Result<Scan, String> {
    let out = Command::new("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "NAME,PATH,SIZE,FSTYPE,LABEL,MOUNTPOINT,MOUNTPOINTS,PARTTYPE,PARTTYPENAME,TYPE,RM",
        ])
        .output()
        .map_err(|e| format!("lsblk did not start: {e}"))?;
    if !out.status.success() {
        return Err("lsblk returned an error.".into());
    }
    let json = serde_json::from_slice::<Value>(&out.stdout)
        .map_err(|e| format!("Failed parsing lsblk output: {e}"))?;
    let mut results = Vec::new();
    let Some(devices) = json.get("blockdevices").and_then(|v| v.as_array()) else {
        return Ok(Scan { parts: results, has_bitlocker: false });
    };

    fn has_bitlocker(dev: &Value) -> bool {
        dev.get("fstype").and_then(|v| v.as_str()).is_some_and(|f| f.eq_ignore_ascii_case("bitlocker"))
            || dev.get("children").and_then(|v| v.as_array()).is_some_and(|c| c.iter().any(has_bitlocker))
    }

    fn walk(dev: &Value, out: &mut Vec<PartEntry>) {
        if dev.get("type").and_then(|v| v.as_str()) == Some("part") {
            let path = dev
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let size_bytes = dev
                .get("size")
                .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok())))
                .unwrap_or(0);
            let size_gb = (size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
            let fstype = dev
                .get("fstype")
                .and_then(|v| v.as_str())
                .unwrap_or("unformatted")
                .to_string();
            let label = dev
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mut mountpoints: Vec<String> = Vec::new();
            if let Some(mp) = dev.get("mountpoint").and_then(|v| v.as_str()) {
                if !mp.is_empty() {
                    mountpoints.push(mp.to_string());
                }
            }
            if let Some(mps) = dev.get("mountpoints").and_then(|v| v.as_array()) {
                for m in mps {
                    if let Some(s) = m.as_str() {
                        if !s.is_empty() && !mountpoints.iter().any(|x| x == s) {
                            mountpoints.push(s.to_string());
                        }
                    }
                }
            }
            let mountpoint = mountpoints.join(", ");
            let parttype = dev
                .get("parttypename")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let part_guid = dev
                .get("parttype")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let fs_low = fstype.to_ascii_lowercase();
            let pt_low = parttype.to_ascii_lowercase();

            let is_efi = part_guid == "c12a7328-f81f-11d2-ba4b-00a0c93ec93b"
                || pt_low.contains("efi")
                || (fs_low == "vfat" && size_gb < 1.5 && mountpoint.contains("/boot/efi"));
            // Protect Windows NTFS, BitLocker Device Encryption, ReFS, MSR & WinRE recovery!
            let is_windows = matches!(fs_low.as_str(), "ntfs" | "ntfs3" | "bitlocker" | "refs")
                || pt_low.contains("microsoft reserved")
                || pt_low.contains("recovery")
                || pt_low.contains("ldm")
                || part_guid == "e3c9e316-0b5c-4db8-817d-f92df00215ae"
                || part_guid == "de94bba4-06d1-4d40-a16a-bfd50179d6ac";
            let is_live_medium = mountpoints.iter().any(|m| {
                m == "/"
                    || m == "/home"
                    || m == "/boot"
                    || m == "/boot/efi"
                    || m == "[SWAP]"
                    || m.contains("/run/live/medium")
                    || m.contains("/lib/live/mount/medium")
                    || m.contains("/cdrom")
            });

            let is_protected_fs = matches!(
                fs_low.as_str(),
                "crypto_luks" | "lvm2_member" | "linux_raid_member" | "zfs_member" | "swap" | "vfat"
                    | "exfat" | "iso9660" | "apfs" | "hfsplus"
            );
            let is_removable = dev
                .get("rm")
                .map(|v| v.as_bool().unwrap_or(false) || v.as_str() == Some("1") || v.as_u64() == Some(1))
                .unwrap_or(false);

            if !path.is_empty() && size_gb >= 0.08 {
                out.push(PartEntry {
                    path,
                    size_gb,
                    fstype,
                    label,
                    mountpoint,
                    is_efi,
                    is_windows,
                    is_live_medium,
                    is_removable,
                    is_protected_fs,
                });
            }
        }
        if let Some(children) = dev.get("children").and_then(|v| v.as_array()) {
            for c in children {
                walk(c, out);
            }
        }
    }

    for d in devices {
        walk(d, &mut results);
    }
    Ok(Scan { has_bitlocker: devices.iter().any(has_bitlocker), parts: results })
}

fn is_valid_unix_user(u: &str) -> bool {
    if u.is_empty() || u.len() > 32 || u == "root" {
        return false;
    }
    let mut chars = u.chars();
    let Some(first) = chars.next() else { return false };
    (first.is_ascii_lowercase() || first == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn is_valid_hostname(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 63
        && !h.starts_with('-')
        && !h.ends_with('-')
        && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

impl InstallerApp {
    fn new() -> (Self, Task<Message>) {
        let is_live_boot = Path::new("/run/live/medium").exists();
        let is_uefi = Path::new("/sys/firmware/efi").exists();
        let app = Self {
            step: Step::Welcome,
            is_live_boot,
            is_uefi,
            installing: false,
            partitions: Vec::new(),
            selected_root: String::new(),
            selected_efi: String::new(),
            username: String::new(),
            password: String::new(),
            password_again: String::new(),
            erase_confirm: String::new(),
            hostname: "vetraos".into(),
            fs_type: "btrfs".into(),
            timezone: "Africa/Cairo".into(),
            language: 0,
            layouts: vec!["us".into(), "ara".into()],
            zones: Vec::new(),
            known_layouts: Vec::new(),
            zone_search: String::new(),
            layout_search: String::new(),
            autologin: false,
            show_password: false,
            has_bitlocker: false,
            recovery_key_ready: false,
            status: "Looking at the disks...".into(),
        };
        (
            app,
            Task::batch([
                spawn_bg(
                    || Message::LoadedDisks(scan_partitions()),
                    Message::LoadedDisks(Err("the search stopped by itself".into())),
                ),
                spawn_bg(
                    || Message::LoadedRegions(vibe_core::prefs::time_zones(), vibe_core::prefs::known_layouts()),
                    Message::LoadedRegions(Vec::new(), Vec::new()),
                ),
            ]),
        )
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::LoadedDisks(res) => match res {
                Ok(Scan { parts, has_bitlocker }) => {
                    self.has_bitlocker = has_bitlocker;
                    // Revalidate existing selections so deleted/renumbered partitions are never kept!
                    if !parts.iter().any(|p| p.path == self.selected_efi && p.is_efi) {
                        self.selected_efi.clear();
                    }
                    if !parts.iter().any(|p| p.path == self.selected_root && p.can_be_root()) {
                        self.selected_root.clear();
                        self.erase_confirm.clear();
                    }
                    if self.is_uefi && self.selected_efi.is_empty() {
                        if let Some(efi) = parts
                            .iter()
                            .find(|p| p.is_efi && !p.is_removable)
                            .or_else(|| parts.iter().find(|p| p.is_efi))
                        {
                            self.selected_efi = efi.path.clone();
                        }
                    }
                    if self.selected_root.is_empty() {
                        // Suggest a partition only when it is empty and the only such one.
                        // Anything with data on it has to be chosen by the person.
                        let mut free = parts
                            .iter()
                            .filter(|p| p.can_be_root() && p.is_empty() && !p.is_removable);
                        if let (Some(only), None) = (free.next(), free.next()) {
                            self.selected_root = only.path.clone();
                        }
                    }
                    self.status.clear();
                    self.partitions = parts;
                }
                Err(e) => self.status = format!("The disks could not be read: {e}"),
            },
            Message::RefreshDisks => {
                self.status = "Looking at the disks...".into();
                return spawn_bg(
                    || Message::LoadedDisks(scan_partitions()),
                    Message::LoadedDisks(Err("the search stopped by itself".into())),
                );
            }
            Message::GoStep(s) => self.step = s,
            Message::SelectRoot(p) => {
                if !self.partitions.iter().any(|e| e.path == p && e.can_be_root()) {
                    self.status = format!("{p} cannot be used for VetraOS.");
                    return Task::none();
                }
                self.erase_confirm.clear();
                self.selected_root = p.clone();
                self.status.clear();
            }
            Message::SelectEfi(p) => {
                self.selected_efi = p.clone();
                self.status.clear();
            }
            Message::OpenGParted => {
                if let Ok(mut child) = Command::new("/usr/local/bin/vetra-gparted").spawn() {
                    thread::spawn(move || { let _ = child.wait(); });
                    self.status = "In GParted, create a partition of about 40 GB. Then press Look again.".into();
                } else {
                    self.status = "GParted did not start.".into();
                }
            }
            Message::AutoPrepDisk => {
                if let Ok(mut child) = Command::new("alacritty")
                    .args(["-e", "/usr/local/bin/vetra-prep-disk", "38"])
                    .spawn()
                {
                    thread::spawn(move || { let _ = child.wait(); });
                    self.status = "Follow the steps in the window that opened. Then press Look again.".into();
                } else {
                    self.status = "The window for this did not open.".into();
                }
            }
            Message::UsernameChanged(v) => self.username = v,
            Message::PasswordChanged(v) => self.password = v,
            Message::PasswordAgainChanged(v) => self.password_again = v,
            Message::EraseConfirmChanged(v) => self.erase_confirm = v,
            Message::HostnameChanged(v) => self.hostname = v,
            Message::SetFsType(v) => self.fs_type = v,
            Message::SetTimezone(v) => {
                self.timezone = v;
                self.zone_search.clear();
            }
            Message::LoadedRegions(zones, layouts) => {
                self.zones = zones;
                self.known_layouts = layouts;
            }
            Message::SetLanguage(i) => {
                let (_, _, layouts, zone) = LANGUAGES[i];
                self.language = i;
                self.layouts = layouts.split(',').map(String::from).collect();
                self.timezone = zone.into();
            }
            Message::ZoneSearch(v) => self.zone_search = v,
            Message::LayoutSearch(v) => self.layout_search = v,
            Message::ToggleLayout(code) => {
                if let Some(i) = self.layouts.iter().position(|l| *l == code) {
                    // One layout has to stay, or nobody could type
                    if self.layouts.len() > 1 {
                        self.layouts.remove(i);
                        put_latin_first(&mut self.layouts);
                    }
                } else if self.layouts.len() < 4 {
                    self.layouts.push(code);
                    self.layout_search.clear();
                } else {
                    self.status = "Four keyboard layouts at most. Remove one first.".into();
                }
            }
            Message::ToggleAutologin => self.autologin = !self.autologin,
            Message::ToggleShowPassword => self.show_password = !self.show_password,
            Message::ToggleRecoveryKey => self.recovery_key_ready = !self.recovery_key_ready,
            Message::InstallFinished(res) => {
                self.installing = false;
                self.status = match res {
                    Ok(_) => "VetraOS is installed. Restart the computer and choose it in the startup menu.".into(),
                    Err(e) => format!("The installation did not finish: {e}"),
                };
            }
            Message::LaunchInstall => {
                if self.installing {
                    return Task::none();
                }
                if self.selected_root.is_empty() || (self.is_uefi && self.selected_efi.is_empty()) {
                    self.status = if self.is_uefi {
                        "Choose the place for VetraOS and for the startup menu first.".into()
                    } else {
                        "Choose the place for VetraOS first.".into()
                    };
                    return Task::none();
                }
                let user = self.username.trim().to_lowercase();
                if !is_valid_unix_user(&user) {
                    self.status = "The user name can have only small letters, digits, - and _.".into();
                    return Task::none();
                }
                let host = self.hostname.trim().to_string();
                if !is_valid_hostname(&host) {
                    self.status = "The name of the computer can have only letters, digits and -.".into();
                    return Task::none();
                }
                if self.password.is_empty() || self.password.contains('\n') || self.password.contains('\0') {
                    self.status = "Enter a password.".into();
                    return Task::none();
                }
                if self.password != self.password_again {
                    self.status = "The two passwords are not the same.".into();
                    return Task::none();
                }
                if self.erase_confirm.trim() != short_dev(&self.selected_root) {
                    self.status = format!("Type {} to confirm that it may be erased.", short_dev(&self.selected_root));
                    return Task::none();
                }
                if self.has_bitlocker && !self.recovery_key_ready {
                    self.status = "Say that you have the recovery key of Windows.".into();
                    return Task::none();
                }
                if self.fs_type != "btrfs" && self.fs_type != "ext4" {
                    self.status = "Choose a file system.".into();
                    return Task::none();
                }
                // Write password to a private 0600 temp file so it NEVER appears in /proc/cmdline or shell quotes!
                let pw_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
                let pw_file = format!("{pw_dir}/vetra-install-pw-{}.tmp", std::process::id());
                let _ = std::fs::remove_file(&pw_file);
                #[cfg(unix)]
                {
                    use std::io::Write;
                    use std::os::unix::fs::OpenOptionsExt;
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .mode(0o600)
                        .open(&pw_file)
                    {
                        if f.write_all(self.password.as_bytes()).is_err() {
                            self.status = "The password could not be handed over. Try again.".into();
                            return Task::none();
                        }
                    } else {
                        self.status = "The password could not be handed over. Try again.".into();
                        return Task::none();
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = std::fs::write(&pw_file, &self.password);
                }

                self.installing = true;
                self.status = "Installing. You can follow it in the window that opened. Do not turn the computer off.".into();
                let root = self.selected_root.clone();
                let efi = if self.is_uefi { self.selected_efi.clone() } else { String::new() };
                let fs_type = self.fs_type.clone();
                let tz = self.timezone.clone();
                let lang = LANGUAGES[self.language].0;
                let keyboard = self.layouts.join(",");
                let autologin = if self.autologin { "yes" } else { "no" };
                let key_ready = if self.recovery_key_ready { "--recovery-key-ready" } else { "" };

                return spawn_bg(
                    move || {
                        let script = r#"
trap 'rm -f "$7"' EXIT
sudo /usr/local/bin/koda-installer --auto --root "$1" ${2:+--efi "$2"} --user "$3" --password-file "$7" \
  --hostname "$4" --fs "$5" --tz "$6" --lang "$8" --keyboard "$9" --autologin "${10}" ${11:+"${11}"}
ec=$?
echo ""
read -r -p "Press Enter to close..."
exit "$ec"
"#;
                        let st = Command::new("alacritty")
                            .args([
                                "-e",
                                "bash",
                                "-c",
                                script,
                                "--",
                                &root,
                                &efi,
                                &user,
                                &host,
                                &fs_type,
                                &tz,
                                &pw_file,
                                lang,
                                &keyboard,
                                autologin,
                                key_ready,
                            ])
                            .status();
                        let _ = std::fs::remove_file(&pw_file);
                        match st {
                            Ok(s) if s.success() => Message::InstallFinished(Ok(())),
                            Ok(s) => Message::InstallFinished(Err(format!(
                                "it stopped with code {:?}. The other window says why.",
                                s.code()
                            ))),
                            Err(e) => Message::InstallFinished(Err(format!("its window did not open: {e}"))),
                        }
                    },
                    Message::InstallFinished(Err("it stopped by itself".into())),
                );
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_vetraos_is_not_free_space() {
        let part = |fstype: &str, label: &str| PartEntry {
            path: "/dev/vda3".into(),
            fstype: fstype.into(),
            label: label.into(),
            size_gb: 40.0,
            ..PartEntry::default()
        };
        assert!(part("unformatted", "").is_empty());
        let ours = part("btrfs", "VetraOS");
        assert!(!ours.is_empty() && ours.is_vetraos() && ours.can_be_root());
        assert!(ours.erase_warning().contains("ALL FILES"), "{}", ours.erase_warning());
        assert!(part("ext4", "data").erase_warning().starts_with("EVERYTHING on /dev/vda3"));
    }
}
