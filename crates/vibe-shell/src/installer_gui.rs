mod theme;

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, text_input, Space,
};
use iced::{window, Alignment, Background, Border, Color, Element, Length, Task, Theme};
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use std::thread;
use theme::{
    badge_chip_style, bento_card_style, glass_input_style, pill_button_style,
    segmented_item_style, segmented_tray_style, sidebar_row_style, slim_scroll_style, ACCENT_AMBER,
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
        "VetraOS 2.0 Setup · Dual-Boot NVMe Installer",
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
    Disk,
    Account,
    Confirm,
}

#[derive(Debug, Clone)]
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
}

#[derive(Debug, Clone)]
enum Message {
    LoadedDisks(Result<Vec<PartEntry>, String>),
    RefreshDisks,
    GoStep(Step),
    SelectRoot(String),
    SelectEfi(String),
    OpenGParted,
    AutoPrepDisk,
    UsernameChanged(String),
    PasswordChanged(String),
    HostnameChanged(String),
    SetFsType(String),
    SetTimezone(String),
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
    hostname: String,
    fs_type: String,
    timezone: String,
    status: String,
}

fn scan_partitions() -> Result<Vec<PartEntry>, String> {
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
        return Ok(results);
    };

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

            let is_efi = part_guid == "c12a7328-f81f-11d2-ba4b-00a0c93bc93b"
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
    Ok(results)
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
            username: "vibe".into(),
            password: "vibe".into(),
            hostname: "vetraos".into(),
            fs_type: "btrfs".into(),
            timezone: "Africa/Cairo".into(),
            status: "Scanning storage partitions...".into(),
        };
        (
            app,
            spawn_bg(
                || Message::LoadedDisks(scan_partitions()),
                Message::LoadedDisks(Err("Disk scan crashed unexpectedly.".into())),
            ),
        )
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::LoadedDisks(res) => match res {
                Ok(parts) => {
                    // Revalidate existing selections so deleted/renumbered partitions are never kept!
                    if !parts.iter().any(|p| p.path == self.selected_efi && p.is_efi) {
                        self.selected_efi.clear();
                    }
                    if !parts.iter().any(|p| {
                        p.path == self.selected_root
                            && !p.is_windows
                            && !p.is_efi
                            && !p.is_live_medium
                            && p.size_gb >= 18.0
                    }) {
                        self.selected_root.clear();
                    }
                    if self.is_uefi && self.selected_efi.is_empty() {
                        if let Some(efi) = parts.iter().find(|p| p.is_efi) {
                            self.selected_efi = efi.path.clone();
                        }
                    }
                    if self.selected_root.is_empty() {
                        if let Some(cand) = parts.iter().find(|p| {
                            !p.is_windows && !p.is_efi && !p.is_live_medium && p.size_gb >= 18.0
                        }) {
                            self.selected_root = cand.path.clone();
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
            Message::HostnameChanged(v) => self.hostname = v,
            Message::SetFsType(v) => self.fs_type = v,
            Message::SetTimezone(v) => self.timezone = v,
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
                if self.fs_type != "btrfs" && self.fs_type != "ext4" {
                    self.status = "Invalid filesystem type.".into();
                    return Task::none();
                }
                // Write password to a private 0600 temp file so it NEVER appears in /proc/cmdline or shell quotes!
                let pw_file = format!("/tmp/vetra-install-pw-{}.tmp", std::process::id());
                #[cfg(unix)]
                {
                    use std::io::Write;
                    use std::os::unix::fs::OpenOptionsExt;
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(true)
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

                return spawn_bg(
                    move || {
                        let script = r#"
trap 'rm -f "$7"' EXIT
if [ -n "$2" ]; then
  sudo /usr/local/bin/koda-installer --auto --root "$1" --efi "$2" --user "$3" --password-file "$7" --hostname "$4" --fs "$5" --tz "$6"
else
  sudo /usr/local/bin/koda-installer --auto --root "$1" --user "$3" --password-file "$7" --hostname "$4" --fs "$5" --tz "$6"
fi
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
                text("VetraOS 2.3").size(16).color(TEXT_PRIMARY),
                text("Universal NVMe & BIOS Setup").size(10).color(TEXT_MUTED),
                Space::with_height(Length::Fixed(10.0)),
                nav_item("1. Welcome", Step::Welcome),
                nav_item("2. Disk & Partition", Step::Disk),
                nav_item("3. Account & System", Step::Account),
                nav_item("4. Install Dual-Boot", Step::Confirm),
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
            text("Install VetraOS 2.0 Permanently on NVMe")
                .size(20)
                .color(TEXT_PRIMARY),
            text("Real persistent OS installation alongside Windows 11 with a UEFI GRUB Dual-Boot menu.")
                .size(12)
                .color(TEXT_SECONDARY),
            container(
                column![
                    text("What This Real Installation Gives You").size(13).color(ACCENT_SKY),
                    text("• 100% persistent storage — Ollama Qwen models, AI Studio chats, apps, Wi-Fi & files survive every reboot.").size(11).color(TEXT_SECONDARY),
                    text("• Real UEFI GRUB Dual-Boot menu at startup: pick VetraOS 2.0 or Windows 11 cleanly (no bcdedit needed!).").size(11).color(TEXT_SECONDARY),
                    text("• Btrfs zstd compression + @snapshots Time-Machine clean-install checkpoint.").size(11).color(TEXT_SECONDARY),
                    text("• Removes live-boot overhead for fast ~4 second native NVMe boots.").size(11).color(TEXT_SECONDARY),
                    text("• Windows 11 Safety Lock: NTFS partitions and \\EFI\\Microsoft\\ are strictly protected.").size(11).color(ACCENT_EMERALD),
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
                button(text("Choose Partition ->").size(12))
                    .padding([9, 18])
                    .style(|t, s| pill_button_style(t, s, true))
                    .on_press(Message::GoStep(Step::Disk)),
            ]
            .align_y(Alignment::Center),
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
            } else if p.size_gb >= 18.0 {
                "READY FOR VETRAOS"
            } else {
                "TOO SMALL"
            };
            let tag_col = if p.is_windows || p.is_live_medium {
                ACCENT_AMBER
            } else if p.is_efi {
                ACCENT_SKY
            } else if p.size_gb >= 18.0 {
                ACCENT_EMERALD
            } else {
                TEXT_MUTED
            };

            let mut right_btns = row![].spacing(6);
            if p.is_efi {
                right_btns = right_btns.push(
                    button(text(if is_sel_efi { "EFI Selected" } else { "Use as EFI" }).size(10))
                        .padding([5, 10])
                        .style(move |t, s| pill_button_style(t, s, is_sel_efi))
                        .on_press(Message::SelectEfi(p.path.clone())),
                );
            } else if !p.is_windows && !p.is_live_medium && p.size_gb >= 18.0 {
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
                                "FS: {} · Label: {} · {}",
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
                    text_input("vibe", &self.username)
                        .on_input(Message::UsernameChanged)
                        .style(glass_input_style)
                        .padding([8, 10])
                        .size(12),
                    text("Login & Lock Screen Password").size(11).color(TEXT_SECONDARY),
                    text_input("password", &self.password)
                        .on_input(Message::PasswordChanged)
                        .secure(true)
                        .style(glass_input_style)
                        .padding([8, 10])
                        .size(12),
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
                    text("Filesystem & Timezone").size(12).color(ACCENT_SKY),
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
                    row![
                        text("Timezone:").size(11).color(TEXT_SECONDARY),
                        button(text("Africa/Cairo").size(10))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, self.timezone == "Africa/Cairo"))
                            .on_press(Message::SetTimezone("Africa/Cairo".into())),
                        button(text("UTC").size(10))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, self.timezone == "UTC"))
                            .on_press(Message::SetTimezone("UTC".into())),
                        button(text("Europe/London").size(10))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, self.timezone == "Europe/London"))
                            .on_press(Message::SetTimezone("Europe/London".into())),
                        button(text("America/New_York").size(10))
                            .padding([5, 10])
                            .style(|t, s| pill_button_style(t, s, self.timezone == "America/New_York"))
                            .on_press(Message::SetTimezone("America/New_York".into())),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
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
            && (!self.is_uefi || !self.selected_efi.is_empty());
        let boot_line = if self.is_uefi {
            format!(
                "UEFI EFI Partition (mounted read/write, NEVER formatted):  {}",
                if self.selected_efi.is_empty() { "NOT SELECTED" } else { &self.selected_efi }
            )
        } else {
            "Boot Mode:  Legacy BIOS (MBR) GRUB2 — no UEFI ESP required".into()
        };
        column![
            text("Ready to Install VetraOS to Disk").size(18).color(TEXT_PRIMARY),
            container(
                column![
                    text(format!("Target Root Partition (will be formatted {}):  {}", self.fs_type, if self.selected_root.is_empty() { "NOT SELECTED" } else { &self.selected_root })).size(12).color(ACCENT_AMBER),
                    text(boot_line).size(12).color(ACCENT_SKY),
                    text(format!("Account:  {}@{}  (Timezone: {})", self.username, self.hostname, self.timezone)).size(12).color(TEXT_PRIMARY),
                    text("Dual-Boot Menu:  GRUB2 -> [1] VetraOS (Persistent Disk)  |  [2] Windows 11").size(12).color(ACCENT_EMERALD),
                    text("Windows 11 NTFS/BitLocker C: and \\EFI\\Microsoft\\ will NOT be touched.").size(11).color(TEXT_SECONDARY),
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .padding(16)
            .style(bento_card_style),
            container(text(&self.status).size(11).color(ACCENT_SKY))
                .padding([7, 12])
                .style(badge_chip_style),
            Space::with_height(Length::Fill),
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
