mod theme;

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, text_input, Space,
};
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::{
    window, Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use theme::{
    badge_chip_style, bento_card_style, danger_close_style, ghost_pill_style, glass_input_style,
    pill_button_style, primary_cta_style, sidebar_row_style, slim_scroll_style, ACCENT_AMBER,
    ACCENT_EMERALD, ACCENT_SKY, ACCENT_VIOLET, BG_CANVAS, BG_SIDEBAR, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use vibe_core::clipboard::copy_to_clipboard;
use vibe_core::fileops::{self, Conflict, Drive, Job, TrashItem};

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vetra-files");
    let start_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        // Absolute paths only, so no file name can be read as an option by another program
        .and_then(|p| fs::canonicalize(p).ok())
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
    .subscription(VetraFiles::subscription)
    .window(settings)
    .run_with(move || VetraFiles::new(start_dir))
}

#[derive(Debug, Clone)]
struct FileRow {
    name: String,
    path: PathBuf,
    is_dir: bool,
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
    KeyPressed(Key, Modifiers),
    ModifiersChanged(Modifiers),
    DeleteReleased,
    SelectAll,
    PutOnClipboard(bool),
    Paste,
    PasteFound(Vec<PathBuf>, bool, PathBuf, Vec<String>),
    ResolvePaste(Conflict),
    CancelPaste,
    CancelJob,
    /// Shown in the status line, after an answer that has overwritten it
    Note(String),
    JobTick,
    TransferDone(bool, Result<usize, String>),
    StartRename,
    RenameChanged(String),
    CommitRename,
    CancelRename,
    // Trash
    ShowTrash,
    TrashLoaded(Vec<TrashItem>),
    RestoreItem(TrashItem),
    Restored(Result<PathBuf, String>),
    AskEmptyTrash,
    EmptyTrash,
    TrashEmptied(Result<usize, String>),
    // Drives
    DrivesLoaded(Vec<Drive>),
    OpenDrive(Drive),
    DriveOpened(Result<PathBuf, String>),
    EjectDrive(Drive),
    DriveEjected(String, Result<(), String>),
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
    ConfirmPermanentDelete,
    // Answers from background work
    Loaded(u64, Nav, PathBuf, Result<Vec<FileRow>, String>, bool),
    PreviewReady(PathBuf, String),
    TrashDone(Vec<PathBuf>, Result<(), String>),
    PermanentDeleteDone(Result<(), String>),
}

/// How a folder came to be opened, which decides what happens to the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nav {
    Enter,
    Back,
    Reload,
}

struct VetraFiles {
    cwd: PathBuf,
    history: Vec<PathBuf>,
    entries: Vec<FileRow>,
    /// In the order they were chosen; the last one is shown in the inspector
    selected: Vec<PathBuf>,
    /// Where a Shift selection starts
    anchor: Option<PathBuf>,
    modifiers: Modifiers,
    delete_held: bool,
    /// Used when the desktop clipboard is not available
    clipboard: Option<(Vec<PathBuf>, bool)>,
    /// A paste that waits for an answer: files, cut, folder, names that exist there
    pending_paste: Option<(Vec<PathBuf>, bool, PathBuf, Vec<String>)>,
    job: Option<Job>,
    renaming: Option<(PathBuf, String)>,
    /// The Trash is shown instead of a folder
    trash: Option<Vec<TrashItem>>,
    confirm_empty: bool,
    drives: Vec<Drive>,
    has_yazi: bool,
    confirm_delete: Option<Vec<PathBuf>>,
    /// Set after the Trash refused items: the only way to a permanent delete
    confirm_permanent: Option<Vec<PathBuf>>,
    deleting: bool,
    last_click: Option<(PathBuf, Instant)>,
    load_seq: u64,
    has_windows_c: bool,
    preview_text: String,
    show_hidden: bool,
    search: String,
    creating_folder: bool,
    new_folder_name: String,
    status: String,
}

/// Slow drives (network, USB, a sleeping Windows disk) must not freeze the window.
fn spawn_bg<F>(f: F) -> Task<Message>
where
    F: FnOnce() -> Message + Send + 'static,
{
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(f());
            });
            rx.await.ok()
        },
        |opt| opt,
    )
    .then(|opt| opt.map_or_else(Task::none, Task::done))
}

fn load_drives() -> Task<Message> {
    spawn_bg(|| Message::DrivesLoaded(fileops::list_drives()))
}

fn load_trash() -> Task<Message> {
    spawn_bg(|| Message::TrashLoaded(fileops::list_trash()))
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
            "Windows Executable ({})\n\nClick Open to start it with Wine.",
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
        let mut app = Self {
            cwd: start_dir.clone(),
            history: Vec::new(),
            entries: Vec::new(),
            selected: Vec::new(),
            anchor: None,
            modifiers: Modifiers::default(),
            delete_held: false,
            clipboard: None,
            pending_paste: None,
            job: None,
            renaming: None,
            trash: None,
            confirm_empty: false,
            drives: Vec::new(),
            has_yazi: std::env::var_os("PATH")
                .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("yazi").is_file())),
            confirm_delete: None,
            confirm_permanent: None,
            deleting: false,
            last_click: None,
            load_seq: 0,
            has_windows_c: false,
            preview_text: "Select a file or folder to inspect, preview code, or launch directly.".into(),
            show_hidden: false,
            search: String::new(),
            creating_folder: false,
            new_folder_name: String::new(),
            status: "Loading...".into(),
        };
        let task = app.load(start_dir, Nav::Reload);
        (app, Task::batch([task, load_drives()]))
    }

    fn subscription(&self) -> Subscription<Message> {
        // Keys that a text field has used are not for the file list
        let keys = iced::event::listen_with(|event, status, _| match event {
            iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::ModifiersChanged(m)),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if status == iced::event::Status::Ignored || key == Key::Named(Named::Escape) =>
            {
                Some(Message::KeyPressed(key, modifiers))
            }
            iced::Event::Keyboard(keyboard::Event::KeyReleased { key: Key::Named(Named::Delete), .. }) => {
                Some(Message::DeleteReleased)
            }
            _ => None,
        });
        let mut all = vec![keys, iced::time::every(Duration::from_secs(5)).map(|_| Message::JobTick)];
        if self.job.is_some() {
            all.push(iced::time::every(Duration::from_millis(200)).map(|_| Message::JobTick));
        }
        Subscription::batch(all)
    }

    /// The entries as shown, with the filter applied.
    fn visible(&self) -> impl Iterator<Item = &FileRow> {
        let q = self.search.trim().to_lowercase();
        self.entries.iter().filter(move |e| q.is_empty() || e.name.to_lowercase().contains(&q))
    }

    /// The entry shown in the inspector: the one chosen last, if it is the only one.
    fn single(&self) -> Option<&FileRow> {
        match self.selected.as_slice() {
            [one] => self.entries.iter().find(|e| e.path == *one),
            _ => None,
        }
    }

    fn select(&mut self, path: &Path) {
        if self.modifiers.shift() {
            let order: Vec<PathBuf> = self.visible().map(|e| e.path.clone()).collect();
            let at = |p: &Path| order.iter().position(|o| o == p);
            let from = self.anchor.as_deref().and_then(at);
            if let (Some(a), Some(b)) = (from, at(path)) {
                self.selected = order[a.min(b)..=a.max(b)].to_vec();
                return;
            }
        }
        self.anchor = Some(path.to_path_buf());
        if self.modifiers.command() {
            match self.selected.iter().position(|p| p == path) {
                Some(i) => {
                    self.selected.remove(i);
                }
                None => self.selected.push(path.to_path_buf()),
            }
        } else {
            self.selected = vec![path.to_path_buf()];
        }
    }

    fn describe_selection(&mut self) {
        let chosen: Vec<&FileRow> = self.entries.iter().filter(|e| self.selected.contains(&e.path)).collect();
        let folders = chosen.iter().filter(|e| e.is_dir).count();
        let bytes: u64 = chosen.iter().map(|e| e.size_bytes).sum();
        self.preview_text = match chosen.len() {
            0 => "Select a file to preview or open.".into(),
            n => format!("{n} items selected\n{folders} folder(s), {} file(s) with {}", n - folders, format_bytes(bytes)),
        };
    }

    fn start_transfer(&mut self, paths: Vec<PathBuf>, cut: bool, dest: PathBuf, conflict: Conflict) -> Task<Message> {
        let job = Job::default();
        self.job = Some(job.clone());
        self.status = if cut { "Moving..." } else { "Copying..." }.into();
        spawn_bg(move || Message::TransferDone(cut, fileops::transfer(&paths, &dest, cut, conflict, &job)))
    }

    fn load(&mut self, dir: PathBuf, nav: Nav) -> Task<Message> {
        self.load_seq += 1;
        let seq = self.load_seq;
        let show_hidden = self.show_hidden;
        spawn_bg(move || {
            let has_windows_c = dirs::home_dir().is_some_and(|h| h.join("Windows-C").exists());
            let rows = read_dir_entries(&dir, show_hidden);
            Message::Loaded(seq, nav, dir, rows, has_windows_c)
        })
    }

    fn reload(&mut self) -> Task<Message> {
        self.load(self.cwd.clone(), Nav::Reload)
    }

    fn reload_with_note(&mut self, note: String) -> Task<Message> {
        self.reload().chain(Task::done(Message::Note(note)))
    }

    fn clear_confirmations(&mut self) {
        self.confirm_delete = None;
        self.confirm_permanent = None;
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Navigate(dir) => return self.load(dir, Nav::Enter),
            Message::GoBack => {
                if let Some(prev) = self.history.pop() {
                    return self.load(prev, Nav::Back);
                }
            }
            Message::GoUp => {
                if let Some(parent) = self.cwd.parent().map(PathBuf::from) {
                    return self.load(parent, Nav::Enter);
                }
            }
            Message::Refresh if self.trash.is_some() => return load_trash(),
            Message::Refresh => return Task::batch([self.reload(), load_drives()]),
            Message::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                return self.reload();
            }
            Message::Loaded(seq, nav, dir, res, has_windows_c) => {
                // Only the newest request counts; a slow drive may answer late
                if seq != self.load_seq {
                    return Task::none();
                }
                self.has_windows_c = has_windows_c;
                match res {
                    Ok(rows) => {
                        if nav == Nav::Enter && self.cwd != dir {
                            self.history.push(self.cwd.clone());
                        }
                        if nav != Nav::Reload {
                            self.trash = None;
                            self.selected.clear();
                            self.anchor = None;
                            self.renaming = None;
                            self.search.clear();
                            self.creating_folder = false;
                            self.preview_text = "Select a file to preview or open.".into();
                        }
                        self.clear_confirmations();
                        self.cwd = dir;
                        self.status = format!("{} items · {}", rows.len(), self.cwd.display());
                        self.entries = rows;
                        // What is gone cannot stay selected
                        let entries = &self.entries;
                        self.selected.retain(|p| entries.iter().any(|e| e.path == *p));
                    }
                    Err(e) => {
                        self.status = format!("Cannot open {}: {e}", dir.display());
                        if nav == Nav::Reload {
                            self.entries.clear();
                        } else if nav == Nav::Back {
                            // That folder is gone: try the one before it
                            if let Some(prev) = self.history.pop() {
                                return self.load(prev, Nav::Back);
                            }
                        }
                    }
                }
            }
            Message::PreviewReady(path, txt) => {
                if self.single().map(|s| &s.path) == Some(&path) {
                    self.preview_text = txt;
                }
            }
            Message::SearchChanged(q) => {
                self.search = q;
                // What is not shown any more must not be deleted or moved along
                let shown: Vec<_> = self.visible().map(|e| e.path.clone()).collect();
                self.selected.retain(|p| shown.contains(p));
                self.clear_confirmations();
            }
            Message::SelectEntry(path) => {
                self.clear_confirmations();
                let double = self
                    .last_click
                    .as_ref()
                    .is_some_and(|(p, at)| *p == path && at.elapsed() < Duration::from_millis(500))
                    && !self.modifiers.shift()
                    && !self.modifiers.command();
                self.last_click = Some((path.clone(), Instant::now()));
                let Some(found) = self.entries.iter().find(|e| e.path == path).cloned() else {
                    return Task::none();
                };
                if double {
                    self.last_click = None;
                    return self.update(Message::OpenPath(found.path));
                }
                self.select(&path);
                if self.single().is_none() {
                    self.describe_selection();
                    return Task::none();
                }
                let Some(found) = self.single().cloned() else {
                    return Task::none();
                };
                self.preview_text = "Loading preview...".into();
                return spawn_bg(move || {
                    let txt = load_preview(&found);
                    Message::PreviewReady(found.path, txt)
                });
            }
            Message::ModifiersChanged(m) => self.modifiers = m,
            Message::DeleteReleased => self.delete_held = false,
            Message::KeyPressed(key, mods) => {
                self.modifiers = mods;
                let in_trash = self.trash.is_some();
                match key.as_ref() {
                    Key::Named(Named::Escape) => {
                        if self.pending_paste.take().is_some() {
                            self.status = "Nothing was pasted.".into();
                        } else if self.renaming.take().is_none() && !self.creating_folder {
                            self.selected.clear();
                            self.describe_selection();
                        }
                        self.creating_folder = false;
                        self.confirm_empty = false;
                        self.clear_confirmations();
                    }
                    Key::Named(Named::F5) => return self.update(Message::Refresh),
                    _ if in_trash => {}
                    Key::Named(Named::F2) => return self.update(Message::StartRename),
                    Key::Named(Named::Backspace) => return self.update(Message::GoUp),
                    // A key that is held down repeats, which is no second press
                    Key::Named(Named::Delete) if self.delete_held => {}
                    Key::Named(Named::Delete) => {
                        self.delete_held = true;
                        let confirmed = self.confirm_delete.is_some();
                        return self.update(if confirmed { Message::ConfirmDelete } else { Message::RequestDelete });
                    }
                    Key::Named(Named::Enter) => {
                        if let Some(path) = self.single().map(|s| s.path.clone()) {
                            return self.update(Message::OpenPath(path));
                        }
                    }
                    Key::Character(c) if mods.command() => match c.to_lowercase().as_str() {
                        "a" => return self.update(Message::SelectAll),
                        "c" => return self.update(Message::PutOnClipboard(false)),
                        "x" => return self.update(Message::PutOnClipboard(true)),
                        "v" => return self.update(Message::Paste),
                        _ => {}
                    },
                    _ => {}
                }
            }
            Message::SelectAll => {
                self.selected = self.visible().map(|e| e.path.clone()).collect();
                self.describe_selection();
            }
            Message::PutOnClipboard(cut) => {
                if self.selected.is_empty() {
                    return Task::none();
                }
                let paths = self.selected.clone();
                self.status = format!(
                    "{} item(s) {}. Open a folder and press Ctrl+V.",
                    paths.len(),
                    if cut { "ready to move" } else { "copied" }
                );
                // Only without the desktop clipboard is an own one kept. With both, files that were
                // cut would still be moved after something else had been copied.
                self.clipboard = fileops::put_on_clipboard(&paths, cut).is_err().then_some((paths, cut));
            }
            Message::Paste => {
                if self.job.is_some() || self.trash.is_some() {
                    return Task::none();
                }
                let own = self.clipboard.clone();
                let dest = self.cwd.clone();
                return spawn_bg(move || match fileops::files_on_clipboard().or(own) {
                    Some((paths, cut)) => {
                        let taken = fileops::conflicts(&paths, &dest);
                        Message::PasteFound(paths, cut, dest, taken)
                    }
                    None => Message::PasteFound(Vec::new(), false, dest, Vec::new()),
                });
            }
            Message::PasteFound(paths, cut, dest, taken) => {
                if self.job.is_some() {
                    return Task::none();
                }
                if paths.is_empty() {
                    self.status = "There are no files to paste.".into();
                } else if taken.is_empty() {
                    return self.start_transfer(paths, cut, dest, Conflict::Refuse);
                } else {
                    self.pending_paste = Some((paths, cut, dest, taken));
                }
            }
            Message::ResolvePaste(conflict) => {
                if let Some((paths, cut, dest, _)) = self.pending_paste.take() {
                    return self.start_transfer(paths, cut, dest, conflict);
                }
            }
            Message::CancelPaste => {
                self.pending_paste = None;
                self.status = "Nothing was pasted.".into();
            }
            Message::CancelJob => {
                if let Some(job) = &self.job {
                    job.cancel();
                    self.status = "Stopping...".into();
                }
            }
            Message::JobTick => {
                let Some(job) = &self.job else {
                    return load_drives();
                };
                let (done, total) = job.progress();
                if total > 0 && !job.is_cancelled() {
                    self.status = format!("Copying {} of {}", format_bytes(done), format_bytes(total));
                }
            }
            Message::TransferDone(cut, res) => {
                self.job = None;
                let note = match res {
                    Ok(n) => {
                        if cut {
                            // The files are not at their old place any more
                            self.clipboard = None;
                        }
                        format!("{n} item(s) {}", if cut { "moved" } else { "copied" })
                    }
                    Err(e) => e,
                };
                return self.reload_with_note(note);
            }
            Message::StartRename => {
                if let Some(s) = self.single() {
                    self.renaming = Some((s.path.clone(), s.name.clone()));
                    let focus = text_input::focus("rename");
                    return Task::batch([focus, text_input::select_all("rename")]);
                }
            }
            Message::RenameChanged(v) => {
                if let Some((_, name)) = &mut self.renaming {
                    *name = v;
                }
            }
            Message::CancelRename => self.renaming = None,
            Message::CommitRename => {
                let Some((path, name)) = self.renaming.clone() else {
                    return Task::none();
                };
                match fileops::rename(&path, &name) {
                    Ok(new) => {
                        self.renaming = None;
                        self.selected = vec![new];
                        return self.reload();
                    }
                    Err(e) => self.status = format!("Not renamed: {e}"),
                }
            }
            Message::ShowTrash => {
                self.clear_confirmations();
                self.selected.clear();
                self.status = "Loading the Trash...".into();
                self.trash.get_or_insert_with(Vec::new);
                return load_trash();
            }
            Message::TrashLoaded(items) => {
                if self.trash.is_some() {
                    self.status = format!("{} item(s) in the Trash", items.len());
                    self.trash = Some(items);
                    self.confirm_empty = false;
                }
            }
            Message::RestoreItem(item) => {
                return spawn_bg(move || Message::Restored(fileops::restore(&item)));
            }
            Message::Restored(res) => {
                let failed = res.is_err();
                self.status = match res {
                    Ok(p) => format!("Restored to {}", p.display()),
                    Err(e) => format!("Not restored: {e}"),
                };
                if !failed {
                    let note = self.status.clone();
                    return load_trash().chain(Task::done(Message::Note(note)));
                }
            }
            Message::Note(note) => self.status = note,
            Message::AskEmptyTrash => {
                self.confirm_empty = true;
                self.status = "This deletes everything in the Trash for good.".into();
            }
            Message::EmptyTrash => {
                self.confirm_empty = false;
                let items = self.trash.clone().unwrap_or_default();
                self.status = "Emptying the Trash...".into();
                return spawn_bg(move || Message::TrashEmptied(fileops::empty_trash(&items)));
            }
            Message::TrashEmptied(res) => {
                let note = match res {
                    Ok(n) => format!("{n} item(s) deleted"),
                    Err(e) => format!("Not everything was deleted: {e}"),
                };
                return load_trash().chain(Task::done(Message::Note(note)));
            }
            Message::DrivesLoaded(drives) => self.drives = drives,
            Message::OpenDrive(drive) => {
                if let Some(at) = drive.mountpoint {
                    return self.load(at, Nav::Enter);
                }
                self.status = format!("Opening {}...", drive.name);
                return spawn_bg(move || Message::DriveOpened(fileops::mount(&drive)));
            }
            Message::DriveOpened(res) => match res {
                Ok(at) => return Task::batch([self.load(at, Nav::Enter), load_drives()]),
                Err(e) => self.status = format!("Could not open the drive: {e}"),
            },
            Message::EjectDrive(drive) => {
                self.status = format!("Writing the last data to {}. Do not pull it out yet.", drive.name);
                // An open folder would keep the drive busy for a terminal started here
                let leave = drive.mountpoint.as_ref().is_some_and(|m| self.cwd.starts_with(m));
                let name = drive.name.clone();
                let eject = spawn_bg(move || Message::DriveEjected(name, fileops::eject(&drive)));
                if leave {
                    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
                    return Task::batch([self.load(home, Nav::Enter), eject]);
                }
                return eject;
            }
            Message::DriveEjected(name, res) => {
                let note = match res {
                    Ok(()) => format!("{name} can be pulled out now."),
                    Err(e) => format!("{name} was not ejected: {e}"),
                };
                return load_drives().chain(Task::done(Message::Note(note)));
            }
            Message::OpenPath(path) => {
                let is_dir = self.entries.iter().any(|e| e.path == path && e.is_dir);
                if is_dir {
                    return self.load(path, Nav::Enter);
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
                            return self.reload();
                        }
                        Err(e) => self.status = format!("Create failed: {e}"),
                    }
                }
            }
            Message::RequestDelete => {
                if !self.selected.is_empty() {
                    self.confirm_permanent = None;
                    self.confirm_delete = Some(self.selected.clone());
                    self.status = format!("Press again to move {} item(s) to the Trash", self.selected.len());
                }
            }
            Message::CancelDelete => {
                self.clear_confirmations();
                self.status = "Delete cancelled.".into();
            }
            Message::ConfirmDelete => {
                let Some(paths) = self.confirm_delete.take() else {
                    return Task::none();
                };
                if self.deleting {
                    return Task::none();
                }
                self.deleting = true;
                self.status = "Moving to Trash...".into();
                return spawn_bg(move || {
                    let res = fileops::move_to_trash(&paths);
                    Message::TrashDone(paths, res)
                });
            }
            Message::TrashDone(paths, res) => {
                self.deleting = false;
                match res {
                    Ok(()) => {
                        self.preview_text = "Moved to Trash.".into();
                        return self.reload_with_note(format!("{} item(s) moved to the Trash", paths.len()));
                    }
                    Err(e) => {
                        // Never delete for good on our own: the person only agreed to the Trash
                        self.status = format!("Not deleted: {e}");
                        let left: Vec<PathBuf> =
                            paths.into_iter().filter(|p| fs::symlink_metadata(p).is_ok()).collect();
                        self.confirm_permanent = Some(left).filter(|l| !l.is_empty());
                        self.selected = self.confirm_permanent.clone().unwrap_or_default();
                    }
                }
            }
            Message::ConfirmPermanentDelete => {
                let Some(paths) = self.confirm_permanent.take() else {
                    return Task::none();
                };
                if self.deleting {
                    return Task::none();
                }
                self.deleting = true;
                self.status = "Deleting permanently...".into();
                return spawn_bg(move || {
                    let res = paths
                        .iter()
                        .try_for_each(|p| fileops::remove(p).map_err(|e| format!("{}: {e}", p.display())));
                    Message::PermanentDeleteDone(res)
                });
            }
            Message::PermanentDeleteDone(res) => {
                self.deleting = false;
                let note = match res {
                    Ok(()) => {
                        self.preview_text = "Deleted permanently.".into();
                        "Deleted permanently".into()
                    }
                    Err(e) => format!("Delete failed: {e}"),
                };
                return self.reload_with_note(note);
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"));
        let mut places: Vec<(&str, PathBuf)> = vec![
            ("Home", home.clone()),
            ("Projects", home.join("Projects")),
            ("VetraMemory", home.join("VetraMemory")),
            ("Downloads", home.join("Downloads")),
            ("Desktop", home.join("Desktop")),
        ];
        if self.has_windows_c {
            places.push(("Windows C:", home.join("Windows-C")));
        }
        places.push(("Root /", PathBuf::from("/")));

        let mut nav = column![
            text("Vetra Files").size(15).color(TEXT_PRIMARY),
            text("Native Rust Explorer").size(10).color(TEXT_MUTED),
            Space::with_height(10),
            text("PLACES").size(9).color(TEXT_MUTED),
        ]
        .spacing(3);

        for (label, path) in places {
            let active = self.trash.is_none() && self.cwd == path;
            nav = nav.push(
                button(text(label).size(12))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(move |t, s| sidebar_row_style(t, s, active))
                    .on_press(Message::Navigate(path)),
            );
        }

        let in_trash = self.trash.is_some();
        nav = nav.push(
            button(text("Trash").size(12))
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |t, s| sidebar_row_style(t, s, in_trash))
                .on_press(Message::ShowTrash),
        );
        if !self.drives.is_empty() {
            nav = nav.push(Space::with_height(8)).push(text("DRIVES").size(9).color(TEXT_MUTED));
        }
        for d in &self.drives {
            let active = !in_trash && d.mountpoint.as_ref().is_some_and(|m| self.cwd.starts_with(m));
            let mut line = row![button(
                column![
                    text(&d.name).size(12),
                    text(format_bytes(d.size)).size(9).color(TEXT_MUTED),
                ]
            )
            .width(Length::Fill)
            .padding([5, 10])
            .style(move |t, s| sidebar_row_style(t, s, active))
            .on_press(Message::OpenDrive(d.clone()))]
            .spacing(3)
            .align_y(Alignment::Center);
            if d.mountpoint.is_some() {
                line = line.push(
                    button(text("Eject").size(10))
                        .padding([5, 7])
                        .style(|t, s| ghost_pill_style(t, s, false))
                        .on_press(Message::EjectDrive(d.clone())),
                );
            }
            nav = nav.push(line);
        }

        nav = nav.push(Space::with_height(Length::Fill));
        nav = nav.push(
            column![
                button(text("Open Terminal Here").size(11))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::OpenTerminalHere),
            ]
            .spacing(5)
            .push_maybe(self.has_yazi.then(|| {
                button(text("Open in Yazi (Rust TUI)").size(11))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(|t, s| pill_button_style(t, s, false))
                    .on_press(Message::OpenYaziHere)
            })),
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
        // A deep folder shows its last parts only: the row must not push the buttons out
        let hidden_parts = self.cwd.components().count().saturating_sub(5);
        for (idx, comp) in self.cwd.components().enumerate() {
            accum.push(comp.as_os_str());
            if idx < hidden_parts {
                continue;
            }
            let target = accum.clone();
            let lbl = comp.as_os_str().to_string_lossy().to_string();
            let show = if lbl == "/" { "root".to_string() } else { lbl };
            if idx > 0 {
                let sep = if idx == hidden_parts { "… ›" } else { "›" };
                crumbs = crumbs.push(text(sep).size(11).color(TEXT_MUTED));
            }
            crumbs = crumbs.push(
                button(text(show).size(11))
                    .padding([4, 7])
                    .style(|t, s| ghost_pill_style(t, s, false))
                    .on_press(Message::Navigate(target)),
            );
        }

        let place = row![
            button(text("←").size(12))
                .padding([6, 9])
                .style(|t, s| ghost_pill_style(t, s, false))
                .on_press(Message::GoBack),
            button(text("↑").size(12))
                .padding([6, 9])
                .style(|t, s| ghost_pill_style(t, s, false))
                .on_press(Message::GoUp),
            container(crumbs).width(Length::Fill).clip(true),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        let actions = row![
            text_input("Filter files...", &self.search)
                .on_input(Message::SearchChanged)
                .style(glass_input_style)
                .padding([6, 10])
                .size(11)
                .width(Length::Fill),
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
        let toolbar = column![place, actions].spacing(6);

        let mut list_col = column![].spacing(2);
        let mut shown = 0usize;
        for item in self.visible() {
            shown += 1;
            let (badge, bcol) = badge_for_entry(item);
            let is_sel = self.selected.contains(&item.path);
            let size_str = if item.is_dir {
                "Folder".to_string()
            } else {
                format_bytes(item.size_bytes)
            };
            if let Some((_, name)) = self.renaming.as_ref().filter(|(p, _)| *p == item.path) {
                list_col = list_col.push(
                    row![
                        text_input("New name", name)
                            .id("rename")
                            .on_input(Message::RenameChanged)
                            .on_submit(Message::CommitRename)
                            .style(glass_input_style)
                            .padding([6, 10])
                            .size(12),
                        button(text("Rename").size(11))
                            .padding([6, 12])
                            .style(primary_cta_style)
                            .on_press(Message::CommitRename),
                        button(text("Cancel").size(11))
                            .padding([6, 10])
                            .style(|t, s| ghost_pill_style(t, s, false))
                            .on_press(Message::CancelRename),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
                continue;
            }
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

        if let Some((_, _, dest, taken)) = &self.pending_paste {
            center_col = center_col.push(view_conflict(dest, taken));
        }
        if let Some(items) = &self.trash {
            center_col = column![view_trash_bar(items.len(), self.confirm_empty)].spacing(10);
            list_col = view_trash(items);
        }

        let mut status = row![text(&self.status).size(10).color(TEXT_MUTED).width(Length::Fill)]
            .spacing(8)
            .align_y(Alignment::Center);
        if self.job.is_some() {
            status = status.push(
                button(text("Cancel").size(10))
                    .padding([4, 10])
                    .style(danger_close_style)
                    .on_press(Message::CancelJob),
            );
        }

        let files_pane = center_col
            .push(
                scrollable(list_col)
                    .style(slim_scroll_style)
                    .height(Length::Fill),
            )
            .push(status)
            .width(Length::Fill)
            .height(Length::Fill);

        // Right-side Quick-Look Inspector Pane
        let mut insp = column![text("INSPECTOR").size(9).color(TEXT_MUTED)].spacing(8);
        if let Some(sel) = self.single() {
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
                        button(text("Rename").size(10))
                            .padding([5, 9])
                            .style(|t, s| ghost_pill_style(t, s, false))
                            .on_press(Message::StartRename),
                    ]
                    .spacing(4),
                );
        }
        if self.trash.is_none() {
            insp = insp.push(self.view_actions());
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

    /// Copy, cut, paste and trash for everything that is selected.
    fn view_actions(&self) -> Element<'_, Message> {
        let small = |label: &'static str, msg: Message| {
            button(text(label).size(10)).padding([5, 9]).style(|t, s| ghost_pill_style(t, s, false)).on_press(msg)
        };
        let danger = |label: &'static str, msg: Message| {
            button(text(label).size(10)).padding([5, 9]).style(danger_close_style).on_press(msg)
        };
        let mut line = row![].spacing(4).align_y(Alignment::Center);
        if self.confirm_permanent.is_some() {
            return line
                .push(small("Keep", Message::CancelDelete))
                .push(danger("Delete permanently", Message::ConfirmPermanentDelete))
                .into();
        }
        if self.confirm_delete.is_some() {
            return line
                .push(small("Cancel", Message::CancelDelete))
                .push(danger("Confirm Trash", Message::ConfirmDelete))
                .into();
        }
        if !self.selected.is_empty() {
            line = line
                .push(small("Copy", Message::PutOnClipboard(false)))
                .push(small("Cut", Message::PutOnClipboard(true)));
        }
        line = line.push(small("Paste", Message::Paste));
        if !self.selected.is_empty() {
            line = line.push(horizontal_space()).push(danger("Trash", Message::RequestDelete));
        }
        line.into()
    }
}

fn view_conflict<'a>(dest: &Path, taken: &[String]) -> Element<'a, Message> {
    let mut names = taken.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if taken.len() > 3 {
        names.push_str(&format!(" and {} more", taken.len() - 3));
    }
    let choice = |label: &'static str, msg: Message| {
        button(text(label).size(11)).padding([6, 12]).style(|t, s| pill_button_style(t, s, false)).on_press(msg)
    };
    container(
        column![
            text(format!("Already in {}: {names}", dest.display())).size(12).color(ACCENT_AMBER),
            text("Replace deletes the files that are there now.").size(10).color(TEXT_SECONDARY),
            row![
                choice("Keep both", Message::ResolvePaste(Conflict::KeepBoth)),
                choice("Skip these", Message::ResolvePaste(Conflict::Skip)),
                button(text("Replace").size(11))
                    .padding([6, 12])
                    .style(danger_close_style)
                    .on_press(Message::ResolvePaste(Conflict::Replace)),
                horizontal_space(),
                choice("Cancel", Message::CancelPaste),
            ]
            .spacing(6),
        ]
        .spacing(7),
    )
    .width(Length::Fill)
    .padding(12)
    .style(bento_card_style)
    .into()
}

fn view_trash_bar<'a>(count: usize, confirm: bool) -> Element<'a, Message> {
    let mut bar = row![text("Trash").size(14).color(TEXT_PRIMARY), horizontal_space()]
        .spacing(6)
        .align_y(Alignment::Center);
    if count > 0 && confirm {
        bar = bar
            .push(
                button(text("Keep").size(11))
                    .padding([6, 12])
                    .style(|t, s| ghost_pill_style(t, s, false))
                    .on_press(Message::ShowTrash),
            )
            .push(
                button(text(format!("Delete {count} item(s) for good")).size(11))
                    .padding([6, 12])
                    .style(danger_close_style)
                    .on_press(Message::EmptyTrash),
            );
    } else if count > 0 {
        bar = bar.push(
            button(text("Empty Trash").size(11))
                .padding([6, 12])
                .style(danger_close_style)
                .on_press(Message::AskEmptyTrash),
        );
    }
    bar.into()
}

fn view_trash(items: &[TrashItem]) -> iced::widget::Column<'_, Message> {
    let mut list = column![].spacing(2);
    if items.is_empty() {
        return list.push(container(text("The Trash is empty.").size(12).color(TEXT_MUTED)).padding(24));
    }
    for item in items {
        list = list.push(
            container(
                row![
                    column![
                        text(&item.name).size(12).color(TEXT_PRIMARY),
                        text(format!(
                            "{} · {}",
                            item.original.parent().unwrap_or(Path::new("/")).display(),
                            item.deleted.replace('T', " ")
                        ))
                        .size(10)
                        .color(TEXT_MUTED),
                    ]
                    .width(Length::Fill),
                    button(text("Restore").size(10))
                        .padding([5, 10])
                        .style(|t, s| pill_button_style(t, s, false))
                        .on_press(Message::RestoreItem(item.clone())),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([6, 11]),
        );
    }
    list
}
