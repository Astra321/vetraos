mod theme;

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, text_input, Space,
};
use iced::{window, Alignment, Background, Border, Color, Element, Length, Task, Theme};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use theme::{
    badge_chip_style, bento_card_style, danger_close_style, ghost_pill_style, glass_input_style,
    pill_button_style, primary_cta_style, sidebar_row_style, slim_scroll_style, ACCENT_AMBER,
    ACCENT_EMERALD, ACCENT_SKY, ACCENT_VIOLET, BG_CANVAS, BG_SIDEBAR, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use vibe_core::clipboard::copy_to_clipboard;

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vetra-files");
    let start_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe")));

    let settings = window::Settings {
        size: iced::Size::new(1120.0, 690.0),
        min_size: Some(iced::Size::new(820.0, 500.0)),
        position: window::Position::Centered,
        decorations: true,
        resizable: true,
        ..window::Settings::default()
    };

    iced::application(
        "Vetra Files · Native Rust Explorer",
        VetraFiles::update,
        VetraFiles::view,
    )
    .theme(|_| Theme::Dark)
    .window(settings)
    .run_with(move || VetraFiles::new(start_dir))
}

#[derive(Debug, Clone)]
struct FileRow {
    name: String,
    path: PathBuf,
    is_dir: bool,
    is_symlink: bool,
    size_bytes: u64,
    ext: String,
}

#[derive(Debug, Clone)]
enum Message {
    Navigate(PathBuf),
    GoBack,
    GoUp,
    Refresh,
    ToggleHidden,
    SearchChanged(String),
    SelectEntry(PathBuf),
    OpenPath(PathBuf),
    OpenInEditor(&'static str, PathBuf),
    OpenTerminalHere,
    OpenYaziHere,
    CopyPath(PathBuf),
    ToggleNewFolder,
    NewFolderNameChanged(String),
    CreateNewFolder,
    RequestDelete,
    CancelDelete,
    ConfirmDelete,
}

struct VetraFiles {
    cwd: PathBuf,
    history: Vec<PathBuf>,
    entries: Vec<FileRow>,
    selected: Option<FileRow>,
    confirm_delete: Option<PathBuf>,
    preview_text: String,
    show_hidden: bool,
    search: String,
    creating_folder: bool,
    new_folder_name: String,
    status: String,
}

fn spawn_reaped(mut cmd: Command) -> Result<(), String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn read_dir_entries(dir: &Path, show_hidden: bool) -> Result<Vec<FileRow>, String> {
    let mut rows = Vec::new();
    let rd = fs::read_dir(dir).map_err(|e| e.to_string())?;
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let sym_meta = entry.metadata().ok();
        let is_symlink = sym_meta
            .as_ref()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        // Follow symlinks via fs::metadata so ~/Windows-C and ~/C-Drive open as directories!
        let meta = fs::metadata(&path).ok().or(sym_meta);
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size_bytes = if is_dir {
            0
        } else {
            meta.as_ref().map(|m| m.len()).unwrap_or(0)
        };
        let ext = if is_dir {
            String::new()
        } else {
            path.extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
        };
        rows.push(FileRow {
            name,
            path,
            is_dir,
            is_symlink,
            size_bytes,
            ext,
        });
    }
    rows.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    Ok(rows)
}

fn format_bytes(b: u64) -> String {
    if b < 1024 {
        format!("{b} B")
    } else if b < 1024 * 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else if b < 1024 * 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", b as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn badge_for_entry(row: &FileRow) -> (&'static str, Color) {
    if row.is_dir {
        return ("DIR", ACCENT_SKY);
    }
    match row.ext.as_str() {
        "rs" => ("RS", ACCENT_AMBER),
        "ts" | "tsx" | "js" | "jsx" => ("TS", ACCENT_SKY),
        "py" => ("PY", ACCENT_EMERALD),
        "md" | "txt" => ("MD", ACCENT_VIOLET),
        "json" | "toml" | "yaml" | "yml" | "xml" => ("CFG", TEXT_SECONDARY),
        "sh" | "bash" => ("SH", ACCENT_EMERALD),
        "exe" | "msi" => ("EXE", ACCENT_AMBER),
        "png" | "jpg" | "jpeg" | "webp" | "svg" => ("IMG", ACCENT_VIOLET),
        "zip" | "tar" | "gz" | "zst" | "7z" | "iso" => ("ARC", ACCENT_AMBER),
        _ => ("FILE", TEXT_MUTED),
    }
}

fn load_preview(entry: &FileRow) -> String {
    if entry.is_dir {
        let count_str = match fs::read_dir(&entry.path) {
            Ok(rd) => {
                let n = rd.take(1001).count();
                if n > 1000 { "1000+".to_string() } else { n.to_string() }
            }
            Err(e) => return format!("Folder unavailable: {e}"),
        };
        return format!("Folder · {count_str} item(s)\n\nDouble-click or press Open to enter.");
    }
    if entry.ext == "exe" || entry.ext == "msi" {
        return format!(
            "Windows Executable ({})\n\nClick Open to launch via Vetra Wine 12 + /dev/ntsync + DXVK.",
            format_bytes(entry.size_bytes)
        );
    }
    // Safety: NEVER open device nodes, sockets, or FIFOs (/dev/zero, /dev/random) on preview!
    let meta = match fs::metadata(&entry.path) {
        Ok(m) => m,
        Err(e) => return format!("Cannot inspect file: {e}"),
    };
    if !meta.file_type().is_file() {
        return "Special system node (device / socket / FIFO) — preview disabled for safety.".into();
    }
    let text_like = matches!(
        entry.ext.as_str(),
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "py"
            | "md"
            | "txt"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "sh"
            | "css"
            | "html"
            | "xml"
            | "conf"
            | "log"
            | "env"
            | "gitignore"
            | ""
    );
    if !text_like || entry.size_bytes > 512 * 1024 {
        return format!(
            "Binary / Media File ({})\nExtension: .{}\n\nClick Open to launch with default app.",
            format_bytes(entry.size_bytes),
            if entry.ext.is_empty() { "bin" } else { &entry.ext }
        );
    }
    use std::io::Read;
    match fs::File::open(&entry.path) {
        Ok(f) => {
            let mut buf = Vec::new();
            if f.take(8192).read_to_end(&mut buf).is_err() {
                return format!("Unreadable file ({})", format_bytes(entry.size_bytes));
            }
            if buf.contains(&0) {
                return format!("Binary file ({})", format_bytes(entry.size_bytes));
            }
            match String::from_utf8(buf) {
                Ok(raw) => {
                    let clip: String = raw.chars().take(2400).collect();
                    if raw.chars().count() > 2400 || entry.size_bytes > 8192 {
                        format!("{clip}\n\n… [preview truncated]")
                    } else {
                        clip
                    }
                }
                Err(_) => format!("Binary file ({})", format_bytes(entry.size_bytes)),
            }
        }
        Err(e) => format!("Cannot read file: {e}"),
    }
}

fn launch_path(path: &Path) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "exe" || ext == "msi" {
        let mut cmd = Command::new("/usr/local/bin/vibe-exe");
        cmd.arg("run").arg(path);
        return spawn_reaped(cmd);
    }
    let mut cmd = Command::new("xdg-open");
    cmd.arg(path);
    spawn_reaped(cmd)
}

impl VetraFiles {
    fn new(start_dir: PathBuf) -> (Self, Task<Message>) {
        let (entries, status) = match read_dir_entries(&start_dir, false) {
            Ok(rows) => {
                let st = format!("{} items", rows.len());
                (rows, st)
            }
            Err(e) => (Vec::new(), format!("Error reading {}: {e}", start_dir.display())),
        };
        (
            Self {
                cwd: start_dir,
                history: Vec::new(),
                entries,
                selected: None,
                confirm_delete: None,
                preview_text: "Select a file or folder to inspect, preview code, or launch directly."
                    .into(),
                show_hidden: false,
                search: String::new(),
                creating_folder: false,
                new_folder_name: String::new(),
                status,
            },
            Task::none(),
        )
    }

    fn reload(&mut self) {
        self.confirm_delete = None;
        match read_dir_entries(&self.cwd, self.show_hidden) {
            Ok(rows) => {
                self.status = format!("{} items · {}", rows.len(), self.cwd.display());
                self.entries = rows;
            }
            Err(e) => {
                self.entries.clear();
                self.status = format!("Cannot open {}: {e}", self.cwd.display());
            }
        }
    }

    fn go_to(&mut self, next: PathBuf) {
        if next.is_dir() {
            if self.cwd != next {
                self.history.push(self.cwd.clone());
            }
            self.cwd = next;
            self.selected = None;
            self.confirm_delete = None;
            self.search.clear();
            self.creating_folder = false;
            self.preview_text = "Select a file to preview or open.".into();
            self.reload();
        } else {
            self.status = format!("Folder not found: {}", next.display());
        }
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Navigate(dir) => self.go_to(dir),
            Message::GoBack => {
                while let Some(prev) = self.history.pop() {
                    if prev.is_dir() {
                        self.cwd = prev;
                        self.selected = None;
                        self.confirm_delete = None;
                        self.search.clear();
                        self.creating_folder = false;
                        self.preview_text = "Select a file to preview or open.".into();
                        self.reload();
                        break;
                    }
                }
            }
            Message::GoUp => {
                if let Some(parent) = self.cwd.parent().map(PathBuf::from) {
                    self.go_to(parent);
                }
            }
            Message::Refresh => self.reload(),
            Message::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                self.reload();
            }
            Message::SearchChanged(q) => self.search = q,
            Message::SelectEntry(path) => {
                self.confirm_delete = None;
                if let Some(found) = self.entries.iter().find(|e| e.path == path).cloned() {
                    // Clicking an already-selected folder enters it smoothly
                    if self.selected.as_ref().map(|s| &s.path) == Some(&found.path) {
                        if found.is_dir {
                            self.go_to(found.path);
                            return Task::none();
                        } else {
                            match launch_path(&found.path) {
                                Ok(_) => self.status = format!("Opened {}", found.name),
                                Err(e) => self.status = format!("Open failed: {e}"),
                            }
                            return Task::none();
                        }
                    }
                    self.preview_text = load_preview(&found);
                    self.selected = Some(found);
                }
            }
            Message::OpenPath(path) => {
                if path.is_dir() {
                    self.go_to(path);
                } else {
                    match launch_path(&path) {
                        Ok(_) => self.status = format!("Launched {}", path.display()),
                        Err(e) => self.status = format!("Launch failed: {e}"),
                    }
                }
            }
            Message::OpenInEditor(bin, path) => {
                let mut cmd = Command::new(bin);
                cmd.arg(&path);
                match spawn_reaped(cmd) {
                    Ok(_) => self.status = format!("Opened in {bin}"),
                    Err(e) => self.status = format!("Failed opening {bin}: {e}"),
                }
            }
            Message::OpenTerminalHere => {
                let mut cmd = Command::new("alacritty");
                cmd.args(["--working-directory", &self.cwd.to_string_lossy()]);
                if let Err(e) = spawn_reaped(cmd) {
                    self.status = format!("Terminal launch failed: {e}");
                }
            }
            Message::OpenYaziHere => {
                let cmd_str = format!(
                    "cd '{}' && (yazi || bash)",
                    self.cwd.to_string_lossy().replace('\'', "'\\''")
                );
                let mut cmd = Command::new("alacritty");
                cmd.args(["--title", "Yazi · Rust TUI Explorer", "-e", "bash", "-c", &cmd_str]);
                if let Err(e) = spawn_reaped(cmd) {
                    self.status = format!("Yazi launch failed: {e}");
                }
            }
            Message::CopyPath(p) => match copy_to_clipboard(&p.to_string_lossy()) {
                Ok(_) => self.status = format!("Copied path: {}", p.display()),
                Err(e) => self.status = format!("Clipboard copy failed: {e}"),
            },
            Message::ToggleNewFolder => {
                self.creating_folder = !self.creating_folder;
                self.new_folder_name.clear();
            }
            Message::NewFolderNameChanged(v) => self.new_folder_name = v,
            Message::CreateNewFolder => {
                let name = self.new_folder_name.trim().to_string();
                if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
                    self.status = "Invalid folder name.".into();
                } else {
                    let target = self.cwd.join(&name);
                    match fs::create_dir(&target) {
                        Ok(_) => {
                            self.creating_folder = false;
                            self.new_folder_name.clear();
                            self.reload();
                            self.status = format!("Created folder {name}");
                        }
                        Err(e) => self.status = format!("Create failed: {e}"),
                    }
                }
            }
            Message::RequestDelete => {
                if let Some(sel) = self.selected.as_ref() {
                    self.confirm_delete = Some(sel.path.clone());
                    self.status = format!("Click 'Confirm Trash' to remove '{}'", sel.name);
                }
            }
            Message::CancelDelete => {
                self.confirm_delete = None;
                self.status = "Delete cancelled.".into();
            }
            Message::ConfirmDelete => {
                if let Some(sel) = self.selected.clone() {
                    if self.confirm_delete.as_ref() != Some(&sel.path) {
                        return Task::none();
                    }
                    // Prefer FreeDesktop Trash (`gio trash`) so deletion is recoverable!
                    let trashed = Command::new("gio")
                        .arg("trash")
                        .arg(&sel.path)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    let res = if trashed {
                        Ok(())
                    } else if sel.is_symlink || !sel.is_dir {
                        fs::remove_file(&sel.path)
                    } else {
                        fs::remove_dir_all(&sel.path)
                    };
                    match res {
                        Ok(_) => {
                            self.selected = None;
                            self.confirm_delete = None;
                            self.preview_text = if trashed { "Moved to Trash." } else { "Deleted." }.into();
                            self.reload();
                        }
                        Err(e) => self.status = format!("Delete failed: {e}"),
                    }
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"));
        let places: Vec<(&str, PathBuf)> = vec![
            ("Home", home.clone()),
            ("Projects", home.join("Projects")),
            ("VetraMemory", home.join("VetraMemory")),
            ("Downloads", home.join("Downloads")),
            ("Desktop", home.join("Desktop")),
            ("Windows C:", home.join("Windows-C")),
            ("Root /", PathBuf::from("/")),
        ];

        let mut nav = column![
            text("Vetra Files").size(15).color(TEXT_PRIMARY),
            text("Native Rust Explorer").size(10).color(TEXT_MUTED),
            Space::with_height(10),
            text("PLACES").size(9).color(TEXT_MUTED),
        ]
        .spacing(3);

        for (label, path) in places {
            let active = self.cwd == path;
            nav = nav.push(
                button(text(label).size(12))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(move |t, s| sidebar_row_style(t, s, active))
                    .on_press(Message::Navigate(path)),
            );
        }

        nav = nav.push(Space::with_height(Length::Fill));
        nav = nav.push(
            column![
                button(text("Open Terminal Here").size(11))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::OpenTerminalHere),
                button(text("Open in Yazi (Rust TUI)").size(11))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::OpenYaziHere),
            ]
            .spacing(5),
        );

        let sidebar = container(nav)
            .width(Length::Fixed(210.0))
            .height(Length::Fill)
            .padding([14, 12])
            .style(|_| container::Style {
                background: Some(Background::Color(BG_SIDEBAR)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

        // Top Breadcrumb & Action Bar (Sana / Finder clean layout)
        let mut crumbs = row![].spacing(4).align_y(Alignment::Center);
        let mut accum = PathBuf::new();
        for (idx, comp) in self.cwd.components().enumerate() {
            accum.push(comp.as_os_str());
            let target = accum.clone();
            let lbl = comp.as_os_str().to_string_lossy().to_string();
            let show = if lbl == "/" { "root".to_string() } else { lbl };
            if idx > 0 {
                crumbs = crumbs.push(text("›").size(11).color(TEXT_MUTED));
            }
            crumbs = crumbs.push(
                button(text(show).size(11))
                    .padding([4, 7])
                    .style(|t, s| ghost_pill_style(t, s, false))
                    .on_press(Message::Navigate(target)),
            );
        }

        let toolbar = row![
            button(text("←").size(12))
                .padding([6, 9])
                .style(|t, s| ghost_pill_style(t, s, false))
                .on_press(Message::GoBack),
            button(text("↑").size(12))
                .padding([6, 9])
                .style(|t, s| ghost_pill_style(t, s, false))
                .on_press(Message::GoUp),
            crumbs,
            horizontal_space(),
            text_input("Filter files...", &self.search)
                .on_input(Message::SearchChanged)
                .style(glass_input_style)
                .padding([6, 10])
                .size(11)
                .width(Length::Fixed(185.0)),
            button(text(if self.show_hidden { "Hidden: ON" } else { "Hidden" }).size(10))
                .padding([6, 9])
                .style(|t, s| ghost_pill_style(t, s, self.show_hidden))
                .on_press(Message::ToggleHidden),
            button(text("Refresh").size(10))
                .padding([6, 9])
                .style(|t, s| ghost_pill_style(t, s, false))
                .on_press(Message::Refresh),
            button(text("+ Folder").size(11))
                .padding([6, 12])
                .style(primary_cta_style)
                .on_press(Message::ToggleNewFolder),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        let q = self.search.trim().to_ascii_lowercase();
        let mut list_col = column![].spacing(2);
        let mut shown = 0usize;
        for item in &self.entries {
            if !q.is_empty() && !item.name.to_ascii_lowercase().contains(&q) {
                continue;
            }
            shown += 1;
            let (badge, bcol) = badge_for_entry(item);
            let is_sel = self.selected.as_ref().map(|s| &s.path) == Some(&item.path);
            let size_str = if item.is_dir {
                "Folder".to_string()
            } else {
                format_bytes(item.size_bytes)
            };
            list_col = list_col.push(
                button(
                    row![
                        container(text(badge).size(9).color(bcol))
                            .width(Length::Fixed(36.0))
                            .padding([2, 0])
                            .center_x(Length::Fixed(36.0))
                            .style(badge_chip_style),
                        text(&item.name).size(12).width(Length::Fill),
                        text(size_str).size(10).color(TEXT_MUTED),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 11])
                .style(move |t, s| sidebar_row_style(t, s, is_sel))
                .on_press(Message::SelectEntry(item.path.clone())),
            );
        }
        if shown == 0 {
            list_col = list_col.push(
                container(text("Empty folder or no matching files.").size(12).color(TEXT_MUTED))
                    .padding(24),
            );
        }

        let mut center_col = column![toolbar].spacing(10);
        if self.creating_folder {
            center_col = center_col.push(
                row![
                    text_input("New folder name...", &self.new_folder_name)
                        .on_input(Message::NewFolderNameChanged)
                        .on_submit(Message::CreateNewFolder)
                        .style(glass_input_style)
                        .padding([7, 10])
                        .size(12),
                    button(text("Create").size(11))
                        .padding([7, 14])
                        .style(primary_cta_style)
                        .on_press(Message::CreateNewFolder),
                    button(text("Cancel").size(11))
                        .padding([7, 10])
                        .style(|t, s| ghost_pill_style(t, s, false))
                        .on_press(Message::ToggleNewFolder),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }

        let files_pane = center_col
            .push(
                scrollable(list_col)
                    .style(slim_scroll_style)
                    .height(Length::Fill),
            )
            .push(text(&self.status).size(10).color(TEXT_MUTED))
            .width(Length::Fill)
            .height(Length::Fill);

        // Right-side Quick-Look Inspector Pane
        let mut insp = column![text("INSPECTOR").size(9).color(TEXT_MUTED)].spacing(8);
        if let Some(sel) = &self.selected {
            let (badge, bcol) = badge_for_entry(sel);
            insp = insp
                .push(
                    row![
                        container(text(badge).size(9).color(bcol))
                            .padding([3, 8])
                            .style(badge_chip_style),
                        text(&sel.name).size(13).color(TEXT_PRIMARY).width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .push(
                    row![
                        button(text("Open").size(11))
                            .padding([6, 12])
                            .style(primary_cta_style)
                            .on_press(Message::OpenPath(sel.path.clone())),
                        button(text("Antigravity").size(10))
                            .padding([6, 9])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::OpenInEditor("antigravity-app", sel.path.clone())),
                        button(text("VS Code").size(10))
                            .padding([6, 9])
                            .style(|t, s| pill_button_style(t, s, false))
                            .on_press(Message::OpenInEditor("code", sel.path.clone())),
                    ]
                    .spacing(5),
                )
                .push(
                    row![
                        button(text("Copy Path").size(10))
                            .padding([5, 9])
                            .style(|t, s| ghost_pill_style(t, s, false))
                            .on_press(Message::CopyPath(sel.path.clone())),
                        horizontal_space(),
                        if self.confirm_delete.as_ref() == Some(&sel.path) {
                            row![
                                button(text("Cancel").size(10))
                                    .padding([5, 8])
                                    .style(|t, s| ghost_pill_style(t, s, false))
                                    .on_press(Message::CancelDelete),
                                button(text("Confirm Trash").size(10))
                                    .padding([5, 9])
                                    .style(danger_close_style)
                                    .on_press(Message::ConfirmDelete),
                            ]
                            .spacing(4)
                        } else {
                            row![
                                button(text("Trash").size(10))
                                    .padding([5, 9])
                                    .style(danger_close_style)
                                    .on_press(Message::RequestDelete),
                            ]
                        },
                    ]
                    .align_y(Alignment::Center),
                );
        }
        insp = insp.push(
            container(
                scrollable(text(&self.preview_text).size(11).color(TEXT_SECONDARY))
                    .style(slim_scroll_style)
                    .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(10)
            .style(bento_card_style),
        );

        let inspector = container(insp)
            .width(Length::Fixed(295.0))
            .height(Length::Fill)
            .padding([14, 12])
            .style(|_| container::Style {
                background: Some(Background::Color(BG_SIDEBAR)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

        container(row![sidebar, files_pane, inspector].spacing(12))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(12)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_CANVAS)),
                ..Default::default()
            })
            .into()
    }
}
