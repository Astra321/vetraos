mod theme;

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, text_input, Space,
};
use iced::{window, Alignment, Background, Element, Length, Task, Theme};
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use std::thread;
use theme::{
    badge_chip_style, bento_card_style, glass_input_style, pill_button_style,
    segmented_tray_style, sidebar_row_style, slim_scroll_style, ACCENT_AMBER,
    ACCENT_EMERALD, ACCENT_SKY, BG_CANVAS, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vetra-install-gui");
    let settings = window::Settings {
        size: iced::Size::new(900.0, 610.0),
        min_size: Some(iced::Size::new(780.0, 520.0)),
        position: window::Position::Centered,
        decorations: true,
        resizable: true,
        ..window::Settings::default()
    };

    iced::application(
        "VetraOS Setup · Dual-Boot Installer",
        InstallerApp::update,
        InstallerApp::view,
    )
    .theme(|_| Theme::Dark)
    .window(settings)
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
    parttype: String,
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
        .map_err(|e| format!("Failed running lsblk: {e}"))?;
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
                    parttype,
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
            status: "Scanning storage partitions...".into(),
        };
        (
            app,
            Task::batch([
                spawn_bg(
                    || Message::LoadedDisks(scan_partitions()),
                    Message::LoadedDisks(Err("Disk scan crashed unexpectedly.".into())),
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
                    self.status = format!(
                        "Detected {} partition(s) ({})",
                        parts.len(),
                        if self.is_uefi { "UEFI" } else { "Legacy BIOS" }
                    );
                    self.partitions = parts;
                }
                Err(e) => self.status = format!("Disk scan error: {e}"),
            },
            Message::RefreshDisks => {
                self.status = "Rescanning disks...".into();
                return spawn_bg(
                    || Message::LoadedDisks(scan_partitions()),
                    Message::LoadedDisks(Err("Disk scan crashed.".into())),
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
                self.status = format!("Target root: {p}");
            }
            Message::SelectEfi(p) => {
                self.selected_efi = p.clone();
                self.status = format!("UEFI ESP: {p}");
            }
            Message::OpenGParted => {
                if let Ok(mut child) = Command::new("/usr/local/bin/vetra-gparted").spawn() {
                    thread::spawn(move || { let _ = child.wait(); });
                    self.status = "Opened GParted — create a 38+ GB btrfs partition, then click Refresh.".into();
                } else {
                    self.status = "Could not launch GParted.".into();
                }
            }
            Message::AutoPrepDisk => {
                if let Ok(mut child) = Command::new("alacritty")
                    .args(["-e", "/usr/local/bin/vetra-prep-disk", "38"])
                    .spawn()
                {
                    thread::spawn(move || { let _ = child.wait(); });
                    self.status = "Launched Safe 1-Click 38 GB NVMe Partition Prep — click Refresh when done!".into();
                } else {
                    self.status = "Could not launch Alacritty for disk prep.".into();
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
                    Ok(_) => "Installer finished — review terminal output and reboot when ready!".into(),
                    Err(e) => format!("Installer error: {e}"),
                };
            }
            Message::LaunchInstall => {
                if self.installing {
                    return Task::none();
                }
                if self.selected_root.is_empty() || (self.is_uefi && self.selected_efi.is_empty()) {
                    self.status = if self.is_uefi {
                        "Select both a target root partition and UEFI EFI partition first.".into()
                    } else {
                        "Select a target root partition first.".into()
                    };
                    return Task::none();
                }
                let user = self.username.trim().to_lowercase();
                if !is_valid_unix_user(&user) {
                    self.status = "Username must be lowercase letters/digits/_/- (not 'root').".into();
                    return Task::none();
                }
                let host = self.hostname.trim().to_string();
                if !is_valid_hostname(&host) {
                    self.status = "Hostname must contain only letters, digits, and hyphens.".into();
                    return Task::none();
                }
                if self.password.is_empty() || self.password.contains('\n') || self.password.contains('\0') {
                    self.status = "Enter a valid non-empty password without line breaks.".into();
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
                    self.status = "Confirm that you have the BitLocker recovery key.".into();
                    return Task::none();
                }
                if self.fs_type != "btrfs" && self.fs_type != "ext4" {
                    self.status = "Invalid filesystem type.".into();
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
                            self.status = "Failed writing secure temporary credential file.".into();
                            return Task::none();
                        }
                    } else {
                        self.status = "Failed creating secure temporary credential file.".into();
                        return Task::none();
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = std::fs::write(&pw_file, &self.password);
                }

                self.installing = true;
                self.status = "Installer terminal launched — follow live installation progress!".into();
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
                                "Exited with code {:?}",
                                s.code()
                            ))),
                            Err(e) => Message::InstallFinished(Err(format!("Failed launching Alacritty: {e}"))),
                        }
                    },
                    Message::InstallFinished(Err("Installer background thread crashed.".into())),
                );
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let nav_item = |label: &'static str, s: Step| {
            let active = self.step == s;
            button(text(label).size(12))
                .width(Length::Fill)
                .padding([9, 12])
                .style(move |t, st| sidebar_row_style(t, st, active))
                .on_press(Message::GoStep(s))
        };

        let sidebar = container(
            column![
                text(format!("VetraOS {}", vibe_core::OS_VERSION)).size(16).color(TEXT_PRIMARY),
                text("Setup for UEFI and BIOS").size(10).color(TEXT_MUTED),
                Space::with_height(Length::Fixed(10.0)),
                nav_item("1. Welcome", Step::Welcome),
                nav_item("2. Language & Region", Step::Region),
                nav_item("3. Disk & Partition", Step::Disk),
                nav_item("4. Account & System", Step::Account),
                nav_item("5. Install Dual-Boot", Step::Confirm),
                Space::with_height(Length::Fill),
                container(
                    column![
                        text(if self.is_live_boot {
                            "Mode: Live Boot"
                        } else {
                            "Mode: Installed NVMe"
                        })
                        .size(10)
                        .color(if self.is_live_boot {
                            ACCENT_AMBER
                        } else {
                            ACCENT_EMERALD
                        }),
                        text("Windows 11 Safe Guard: ON")
                            .size(9)
                            .color(ACCENT_EMERALD),
                    ]
                    .spacing(3),
                )
                .width(Length::Fill)
                .padding(9)
                .style(bento_card_style),
            ]
            .spacing(6),
        )
        .width(Length::Fixed(215.0))
        .height(Length::Fill)
        .padding(14)
        .style(segmented_tray_style);

        let body: Element<'_, Message> = match self.step {
            Step::Welcome => self.view_welcome(),
            Step::Region => self.view_region(),
            Step::Disk => self.view_disk(),
            Step::Account => self.view_account(),
            Step::Confirm => self.view_confirm(),
        };

        container(row![sidebar, body].spacing(16))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(16)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_CANVAS)),
                ..Default::default()
            })
            .into()
    }

    fn view_welcome(&self) -> Element<'_, Message> {
        column![
            text("Install VetraOS on This Computer")
                .size(20)
                .color(TEXT_PRIMARY),
            text("A permanent installation next to Windows 11, with a menu at startup to choose between them.")
                .size(12)
                .color(TEXT_SECONDARY),
            container(
                column![
                    text("What the Installation Gives You").size(13).color(ACCENT_SKY),
                    text("• Permanent storage — Ollama models, AI Studio chats, apps, Wi-Fi & files survive every reboot.").size(11).color(TEXT_SECONDARY),
                    text("• A startup menu (GRUB) to pick VetraOS or Windows 11.").size(11).color(TEXT_SECONDARY),
                    text("• Btrfs with compression, and a snapshot of the clean installation.").size(11).color(TEXT_SECONDARY),
                    text("• Faster startup than the live system.").size(11).color(TEXT_SECONDARY),
                    text("• Windows partitions and \\EFI\\Microsoft\\ are never written to.").size(11).color(ACCENT_EMERALD),
                ]
                .spacing(7),
            )
            .width(Length::Fill)
            .padding(14)
            .style(bento_card_style),
            Space::with_height(Length::Fill),
            row![
                text(&self.status).size(11).color(TEXT_MUTED),
                horizontal_space(),
                button(text("Next: Language ->").size(12))
                    .padding([9, 18])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::GoStep(Step::Region)),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_region(&self) -> Element<'_, Message> {
        let choice = |label: String, active: bool, msg: Message| {
            button(text(label).size(11))
                .padding([6, 11])
                .style(move |t, s| pill_button_style(t, s, active))
                .on_press(msg)
        };
        let matches = |wanted: &str, name: &str| {
            let wanted = wanted.trim().to_lowercase().replace(' ', "_");
            !wanted.is_empty() && name.to_lowercase().replace(' ', "_").contains(&wanted)
        };
        let languages = LANGUAGES.iter().enumerate().fold(row![].spacing(6), |r, (i, l)| {
            r.push(choice(l.1.into(), i == self.language, Message::SetLanguage(i)))
        });

        let name_of = |code: &str| {
            self.known_layouts.iter().find(|(c, _)| c == code).map_or(code.to_string(), |(_, n)| n.clone())
        };
        let mut chosen = row![].spacing(6);
        for code in &self.layouts {
            let label = if self.layouts.len() > 1 { format!("{}  (remove)", name_of(code)) } else { name_of(code) };
            chosen = chosen.push(choice(label, true, Message::ToggleLayout(code.clone())));
        }
        let mut layout_hits = row![].spacing(6);
        for (code, name) in self
            .known_layouts
            .iter()
            .filter(|(c, n)| !self.layouts.contains(c) && (matches(&self.layout_search, n) || *c == self.layout_search))
            .take(6)
        {
            layout_hits = layout_hits.push(choice(name.clone(), false, Message::ToggleLayout(code.clone())));
        }
        let mut zone_hits = row![].spacing(6);
        for z in self.zones.iter().filter(|z| matches(&self.zone_search, z)).take(6) {
            zone_hits = zone_hits.push(choice(z.clone(), *z == self.timezone, Message::SetTimezone(z.clone())));
        }
        let search = |hint: &'static str, value: &str, msg: fn(String) -> Message| {
            text_input(hint, value).on_input(msg).style(glass_input_style).padding([8, 10]).size(12)
        };

        column![
            text("Language & Region").size(18).color(TEXT_PRIMARY),
            text("Dates, numbers and many programs follow the language. The VetraOS desktop itself is in English for now.")
                .size(11)
                .color(TEXT_SECONDARY),
            scrollable(
                column![
                    container(column![text("Language").size(12).color(ACCENT_SKY), languages.wrap()].spacing(8))
                        .width(Length::Fill)
                        .padding(14)
                        .style(bento_card_style),
                    container(
                        column![
                            text("Keyboard").size(12).color(ACCENT_SKY),
                            chosen.wrap(),
                            search("Add a layout, for example French", &self.layout_search, Message::LayoutSearch),
                            layout_hits.wrap(),
                            text("Alt+Shift switches between them. The first one is used for the password at sign-in.")
                                .size(11)
                                .color(TEXT_MUTED),
                        ]
                        .spacing(8),
                    )
                    .width(Length::Fill)
                    .padding(14)
                    .style(bento_card_style),
                    container(
                        column![
                            text(format!("Time zone: {}", self.timezone)).size(12).color(ACCENT_SKY),
                            search("Search for a city, for example Riyadh", &self.zone_search, Message::ZoneSearch),
                            zone_hits.wrap(),
                        ]
                        .spacing(8),
                    )
                    .width(Length::Fill)
                    .padding(14)
                    .style(bento_card_style),
                ]
                .spacing(10),
            )
            .style(slim_scroll_style)
            .height(Length::Fill),
            row![
                button(text("<- Back").size(11))
                    .padding([8, 14])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::GoStep(Step::Welcome)),
                horizontal_space(),
                button(text("Choose Partition ->").size(12))
                    .padding([9, 18])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::GoStep(Step::Disk)),
            ],
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_disk(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(6);
        for p in &self.partitions {
            let is_sel_root = p.path == self.selected_root;
            let is_sel_efi = p.path == self.selected_efi;

            let tag_text = if p.is_windows {
                "PROTECTED WINDOWS"
            } else if p.is_efi {
                "UEFI EFI"
            } else if p.is_live_medium {
                "LIVE MEDIUM (IN USE)"
            } else if p.is_protected_fs {
                "PROTECTED DATA"
            } else if p.size_gb < MIN_ROOT_GB {
                "TOO SMALL"
            } else if p.is_empty() {
                "READY FOR VETRAOS"
            } else if p.is_vetraos() {
                "INSTALLED VETRAOS · ITS FILES WOULD BE ERASED"
            } else {
                "HAS DATA · WOULD BE ERASED"
            };
            let tag_col = if p.is_efi {
                ACCENT_SKY
            } else if p.size_gb < MIN_ROOT_GB && !p.is_windows && !p.is_live_medium {
                TEXT_MUTED
            } else if p.can_be_root() && p.is_empty() {
                ACCENT_EMERALD
            } else {
                ACCENT_AMBER
            };

            let mut right_btns = row![].spacing(6);
            if p.is_efi {
                right_btns = right_btns.push(
                    button(text(if is_sel_efi { "EFI Selected" } else { "Use as EFI" }).size(10))
                        .padding([5, 10])
                        .style(move |t, s| pill_button_style(t, s, is_sel_efi))
                        .on_press(Message::SelectEfi(p.path.clone())),
                );
            } else if p.can_be_root() {
                right_btns = right_btns.push(
                    button(
                        text(if is_sel_root {
                            "Target Selected"
                        } else {
                            "Install Here"
                        })
                        .size(10),
                    )
                    .padding([5, 10])
                    .style(move |t, s| pill_button_style(t, s, is_sel_root))
                    .on_press(Message::SelectRoot(p.path.clone())),
                );
            }

            list = list.push(
                container(
                    row![
                        column![
                            row![
                                text(&p.path).size(12).color(TEXT_PRIMARY),
                                text(format!("{:.1} GB", p.size_gb))
                                    .size(11)
                                    .color(ACCENT_SKY),
                                text(tag_text).size(9).color(tag_col),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                            text(format!(
                                "{}FS: {} · Label: {} · {}",
                                if p.is_removable { "Removable drive · " } else { "" },
                                p.fstype,
                                if p.label.is_empty() { "-" } else { &p.label },
                                p.parttype
                            ))
                            .size(10)
                            .color(TEXT_MUTED),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        right_btns,
                    ]
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([9, 12])
                .style(bento_card_style),
            );
        }

        column![
            row![
                column![
                    text("Select Target NVMe Partition").size(18).color(TEXT_PRIMARY),
                    text("Need to shrink C: or create a 40 GB partition? Click Open GParted, then Refresh Disks.")
                        .size(11)
                        .color(TEXT_SECONDARY),
                ]
                .spacing(2),
                horizontal_space(),
                button(text("Auto-Shrink C: (+38 GB)").size(11))
                    .padding([6, 11])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::AutoPrepDisk),
                button(text("Open GParted").size(11))
                    .padding([6, 11])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::OpenGParted),
                button(text("Refresh").size(11))
                    .padding([6, 11])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::RefreshDisks),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            scrollable(list)
                .style(slim_scroll_style)
                .height(Length::Fill),
            row![
                text(format!(
                    "Root: {}   ·   EFI: {}",
                    if self.selected_root.is_empty() {
                        "(none)"
                    } else {
                        &self.selected_root
                    },
                    if self.selected_efi.is_empty() {
                        "(none)"
                    } else {
                        &self.selected_efi
                    }
                ))
                .size(11)
                .color(ACCENT_SKY),
                horizontal_space(),
                button(text("Next: Account ->").size(12))
                    .padding([9, 18])
                    .style(|t, s| pill_button_style(t, s, !self.selected_root.is_empty()))
                    .on_press(Message::GoStep(Step::Account)),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_account(&self) -> Element<'_, Message> {
        let is_btrfs = self.fs_type == "btrfs";
        column![
            text("Account & System Settings").size(18).color(TEXT_PRIMARY),
            container(
                column![
                    text("Username (lowercase, no spaces)").size(11).color(TEXT_SECONDARY),
                    text_input("for example sara", &self.username)
                        .on_input(Message::UsernameChanged)
                        .style(glass_input_style)
                        .padding([8, 10])
                        .size(12),
                    text("Login & Lock Screen Password").size(11).color(TEXT_SECONDARY),
                    text_input("password", &self.password)
                        .on_input(Message::PasswordChanged)
                        .secure(!self.show_password)
                        .style(glass_input_style)
                        .padding([8, 10])
                        .size(12),
                    text_input("password again", &self.password_again)
                        .on_input(Message::PasswordAgainChanged)
                        .secure(!self.show_password)
                        .style(glass_input_style)
                        .padding([8, 10])
                        .size(12),
                    row![
                        button(text(if self.show_password { "Hide password" } else { "Show password" }).size(11))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::ToggleShowPassword),
                        text(if self.layouts[0] == "us" {
                            ""
                        } else {
                            "This window still types with the English (US) keyboard. Look at the password before you go on."
                        })
                        .size(11)
                        .color(ACCENT_AMBER),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text("Computer Hostname").size(11).color(TEXT_SECONDARY),
                    text_input("vetraos", &self.hostname)
                        .on_input(Message::HostnameChanged)
                        .style(glass_input_style)
                        .padding([8, 10])
                        .size(12),
                ]
                .spacing(7),
            )
            .width(Length::Fill)
            .padding(14)
            .style(bento_card_style),
            container(
                column![
                    text("Filesystem & Sign-in").size(12).color(ACCENT_SKY),
                    row![
                        button(text("Btrfs + zstd (Recommended · Snapshots)").size(11))
                            .padding([7, 12])
                            .style(move |t, s| pill_button_style(t, s, is_btrfs))
                            .on_press(Message::SetFsType("btrfs".into())),
                        button(text("ext4 (Classic)").size(11))
                            .padding([7, 12])
                            .style(move |t, s| pill_button_style(t, s, !is_btrfs))
                            .on_press(Message::SetFsType("ext4".into())),
                    ]
                    .spacing(8),
                    button(text(if self.autologin {
                        "Sign in automatically: ON"
                    } else {
                        "Sign in automatically: OFF"
                    }).size(11))
                    .padding([7, 12])
                    .style(move |t, s| pill_button_style(t, s, self.autologin))
                    .on_press(Message::ToggleAutologin),
                    text(if self.autologin {
                        "Anyone who starts this computer reaches your files without a password."
                    } else {
                        "The computer asks for your username and password when it starts."
                    })
                    .size(11)
                    .color(if self.autologin { ACCENT_AMBER } else { TEXT_MUTED }),
                ]
                .spacing(9),
            )
            .width(Length::Fill)
            .padding(14)
            .style(bento_card_style),
            Space::with_height(Length::Fill),
            row![
                button(text("<- Back").size(11))
                    .padding([8, 14])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::GoStep(Step::Disk)),
                horizontal_space(),
                button(text("Review & Install ->").size(12))
                    .padding([9, 18])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::GoStep(Step::Confirm)),
            ],
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_confirm(&self) -> Element<'_, Message> {
        let ready = !self.installing
            && !self.selected_root.is_empty()
            && (!self.is_uefi || !self.selected_efi.is_empty())
            && is_valid_unix_user(&self.username.trim().to_lowercase())
            && is_valid_hostname(self.hostname.trim())
            && !self.password.is_empty()
            && self.password == self.password_again
            && self.erase_confirm.trim() == short_dev(&self.selected_root)
            && (!self.has_bitlocker || self.recovery_key_ready);
        let missing = if self.selected_root.is_empty() {
            "Choose a partition in step 3 first."
        } else if !is_valid_unix_user(&self.username.trim().to_lowercase()) {
            "Choose a username in step 4 first."
        } else if self.password.is_empty() || self.password != self.password_again {
            "Enter the same password twice in step 4."
        } else if !is_valid_hostname(self.hostname.trim()) {
            "Choose a computer name in step 4."
        } else if self.has_bitlocker && !self.recovery_key_ready {
            "Confirm above that you have the BitLocker recovery key."
        } else {
            ""
        };
        let target = self.partitions.iter().find(|p| p.path == self.selected_root);
        let erase_line = target.map(PartEntry::erase_warning).unwrap_or_default();
        let boot_line = if self.is_uefi {
            format!(
                "UEFI EFI Partition (files are added, never formatted):  {}",
                if self.selected_efi.is_empty() { "NOT SELECTED" } else { &self.selected_efi }
            )
        } else {
            "Boot Mode:  Legacy BIOS (MBR) GRUB2 — no UEFI ESP required".into()
        };
        let recovery: Element<'_, Message> = if self.has_bitlocker {
            let ready = self.recovery_key_ready;
            container(
                column![
                    text("Have your recovery key ready").size(13).color(ACCENT_AMBER),
                    text("A drive on this computer is encrypted with BitLocker. After the installation Windows may ask for its recovery key. You find it at account.microsoft.com/devices/recoverykey")
                        .size(11)
                        .color(TEXT_SECONDARY),
                    button(text(if ready { "Confirmed: I have the recovery key" } else { "I have the recovery key" }).size(11))
                        .padding([7, 12])
                        .style(move |t, s| pill_button_style(t, s, ready))
                        .on_press(Message::ToggleRecoveryKey),
                ]
                .spacing(7),
            )
            .width(Length::Fill)
            .padding(14)
            .style(bento_card_style)
            .into()
        } else {
            Space::with_height(Length::Shrink).into()
        };
        let region_line = format!(
            "Language:  {}  ·  Keyboard: {}  ·  Automatic sign-in: {}",
            LANGUAGES[self.language].1,
            self.layouts.join(", "),
            if self.autologin { "on" } else { "off" }
        );
        column![
            text("Ready to Install VetraOS to Disk").size(18).color(TEXT_PRIMARY),
            scrollable(column![
            recovery,
            container(
                column![
                    text(format!("Target Root Partition (will be formatted {}):  {}", self.fs_type, if self.selected_root.is_empty() { "NOT SELECTED" } else { &self.selected_root })).size(12).color(ACCENT_AMBER),
                    text(boot_line).size(12).color(ACCENT_SKY),
                    text(format!("Account:  {}@{}  (Timezone: {})", self.username, self.hostname, self.timezone)).size(12).color(TEXT_PRIMARY),
                    text(region_line).size(12).color(TEXT_PRIMARY),
                    text("Dual-Boot Menu:  GRUB2 -> [1] VetraOS (Persistent Disk)  |  [2] Windows 11").size(12).color(ACCENT_EMERALD),
                    text("Windows 11 NTFS/BitLocker C: and \\EFI\\Microsoft\\ will NOT be touched.").size(11).color(TEXT_SECONDARY),
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .padding(16)
            .style(bento_card_style),
            container(
                column![
                    text(erase_line).size(12).color(ACCENT_AMBER),
                    text(format!("Type {} to confirm:", short_dev(&self.selected_root))).size(11).color(TEXT_SECONDARY),
                    text_input(short_dev(&self.selected_root), &self.erase_confirm)
                        .on_input(Message::EraseConfirmChanged)
                        .style(glass_input_style)
                        .padding([8, 10])
                        .size(12),
                    text(missing).size(11).color(ACCENT_AMBER),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(14)
            .style(bento_card_style),
            container(text(&self.status).size(11).color(ACCENT_SKY))
                .padding([7, 12])
                .style(badge_chip_style),
            ].spacing(12))
            .style(slim_scroll_style)
            .height(Length::Fill),
            row![
                button(text("<- Back").size(11))
                    .padding([8, 14])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::GoStep(Step::Account)),
                horizontal_space(),
                button(text(if self.installing { "Installing..." } else { "Install VetraOS to Disk Now" }).size(13))
                    .padding([11, 22])
                    .style(move |t, s| pill_button_style(t, s, ready))
                    .on_press_maybe(ready.then_some(Message::LaunchInstall)),
            ],
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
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
