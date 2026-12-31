mod glyphs;
mod theme;
mod ui;
#[path = "files_view.rs"]
mod view;

use iced::widget::{scrollable, text_input};
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::{window, Alignment, Color, Element, Length, Padding, Subscription, Task, Theme};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};
use theme::*;
use vibe_core::clipboard::copy_to_clipboard;
use vibe_core::fileops::{self, Conflict, Drive, Job, TrashItem};
use vibe_core::vibe_home;

const LIST_ID: &str = "files";
const START_WIDTH: f32 = 1180.0;

fn main() -> iced::Result {
    vibe_core::diagnostics::install_panic_hook("vetra-files");
    let start_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        // Absolute paths only, so no file name can be read as an option by another program
        .and_then(|p| fs::canonicalize(p).ok())
        .unwrap_or_else(home_folder);

    let settings = window::Settings {
        size: iced::Size::new(START_WIDTH, 720.0),
        min_size: Some(iced::Size::new(760.0, 500.0)),
        position: window::Position::Centered,
        decorations: true,
        resizable: true,
        platform_specific: ui::window_named("vetra-files"),
        ..window::Settings::default()
    };

    iced::application(VetraFiles::title, VetraFiles::update, VetraFiles::view)
    .theme(|_| Theme::Dark)
    .subscription(VetraFiles::subscription)
    .window(settings)
    .font(ICON_FONT)
    .default_font(INTER)
    .run_with(move || VetraFiles::new(start_dir))
}

#[derive(Debug, Clone)]
struct FileRow {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size_bytes: u64,
    modified: Option<SystemTime>,
    ext: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Changed,
    Size,
}

fn home_folder() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"))
}

/// "Scene 2" comes before "Scene 10": numbers count as numbers.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.as_str(), b.as_str());
    loop {
        let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (n, m) = (digits(x), digits(y));
        if n > 0 && m > 0 {
            let (p, q) = (x[..n].trim_start_matches('0'), y[..m].trim_start_matches('0'));
            let order = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
            if order.is_ne() {
                return order;
            }
            (x, y) = (&x[n..], &y[m..]);
            continue;
        }
        let (mut p, mut q) = (x.chars(), y.chars());
        match (p.next(), q.next()) {
            (Some(c), Some(d)) if c == d => (x, y) = (p.as_str(), q.as_str()),
            (c, d) => return c.cmp(&d).then_with(|| a.cmp(&b)),
        }
    }
}

/// Folders stay on top; two equal values are in the order of their names.
fn sort_rows(rows: &mut [FileRow], by: Sort, descending: bool) {
    rows.sort_by(|a, b| {
        let value = match by {
            Sort::Name => natural(&a.name, &b.name),
            Sort::Changed => a.modified.cmp(&b.modified),
            Sort::Size => a.size_bytes.cmp(&b.size_bytes),
        };
        let value = if descending { value.reverse() } else { value };
        b.is_dir.cmp(&a.is_dir).then(value).then_with(|| natural(&a.name, &b.name))
    });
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
    /// Arrow keys: so many columns and lines away
    MoveSelection(i32, i32),
    SortBy(Sort),
    ToggleGrid,
    Scrolled(scrollable::Viewport),
    Resized(f32),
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
    /// The words, and whether they are the contents of the file
    PreviewReady(PathBuf, String, bool),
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
    preview_code: bool,
    show_hidden: bool,
    grid: bool,
    sort: Sort,
    descending: bool,
    width: f32,
    scroll_y: f32,
    scroll_height: f32,
    search: String,
    creating_folder: bool,
    new_folder_name: String,
    status: String,
}

/// Remembers whether the files are shown as a list or as pictures.
fn grid_file() -> PathBuf {
    vibe_home().join("files-view")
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
            modified: meta.as_ref().and_then(|m| m.modified().ok()),
            ext,
        });
    }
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

/// What to say about an entry, and whether that is its contents.
fn load_preview(entry: &FileRow) -> (String, bool) {
    let say = |words: String| (words, false);
    if entry.is_dir {
        return say(match fs::read_dir(&entry.path) {
            Ok(rd) => match rd.take(1001).count() {
                0 => "The folder is empty.".into(),
                1 => "1 item in this folder.".into(),
                n if n > 1000 => "More than 1000 items in this folder.".into(),
                n => format!("{n} items in this folder."),
            },
            Err(e) => format!("The folder cannot be read: {e}"),
        });
    }
    if entry.ext == "exe" || entry.ext == "msi" {
        return say("A Windows program. Open starts it with Wine.".into());
    }
    // Never open devices, sockets or pipes (/dev/zero, /dev/random): reading them may never end
    let meta = match fs::metadata(&entry.path) {
        Ok(m) => m,
        Err(e) => return say(format!("The file cannot be read: {e}")),
    };
    if !meta.file_type().is_file() {
        return say("A special file of the system. It has no contents to show.".into());
    }
    let text_like = matches!(
        entry.ext.as_str(),
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "md" | "txt" | "json" | "toml" | "yaml" | "yml" | "sh" | "css"
            | "html" | "xml" | "conf" | "log" | "env" | "gitignore" | "csv" | "sql" | ""
    );
    let none = || say("There is no preview for this kind of file. Open shows it in its program.".into());
    if !text_like || entry.size_bytes > 512 * 1024 {
        return none();
    }
    use std::io::Read;
    let mut buf = Vec::new();
    if let Err(e) = fs::File::open(&entry.path).and_then(|f| f.take(8192).read_to_end(&mut buf)) {
        return say(format!("The file cannot be read: {e}"));
    }
    if buf.is_empty() {
        return say("The file is empty.".into());
    }
    if buf.contains(&0) {
        return none();
    }
    // The last character may be cut in two by the limit
    let whole = match std::str::from_utf8(&buf) {
        Ok(s) => s,
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&buf[..e.valid_up_to()]).unwrap_or_default(),
        Err(_) => return none(),
    };
    let mut words: String = whole.chars().take(2400).collect();
    if words.len() < whole.len() || entry.size_bytes > 8192 {
        words.push_str("\n\n… more in the file");
    }
    (words, true)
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
            preview_text: String::new(),
            preview_code: false,
            show_hidden: false,
            grid: fs::read_to_string(grid_file()).is_ok_and(|s| s.trim() == "grid"),
            sort: Sort::Name,
            descending: false,
            width: START_WIDTH,
            scroll_y: 0.0,
            scroll_height: 900.0,
            search: String::new(),
            creating_folder: false,
            new_folder_name: String::new(),
            status: "Loading...".into(),
        };
        let task = app.load(start_dir, Nav::Reload);
        (app, Task::batch([task, load_drives()]))
    }

    fn title(&self) -> String {
        if self.trash.is_some() {
            return "Trash".into();
        }
        self.cwd.file_name().map_or("Files".into(), |n| format!("{} · Files", n.to_string_lossy()))
    }

    fn subscription(&self) -> Subscription<Message> {
        // Keys that a text field has used are not for the file list
        let keys = iced::event::listen_with(|event, status, _| match event {
            iced::Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size.width)),
            iced::Event::Window(window::Event::Opened { size, .. }) => Some(Message::Resized(size.width)),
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
        self.preview_code = false;
        self.preview_text = match chosen.len() {
            0 => String::new(),
            n => format!(
                "Folders: {folders}. Files: {}, together {}.",
                n - folders,
                format_bytes(bytes)
            ),
        };
    }

    /// Selects an entry and reads its preview.
    fn choose(&mut self, path: &Path) -> Task<Message> {
        self.select(path);
        let Some(found) = self.single().cloned() else {
            self.describe_selection();
            return Task::none();
        };
        self.preview_text = "Reading...".into();
        self.preview_code = false;
        spawn_bg(move || {
            let (words, code) = load_preview(&found);
            Message::PreviewReady(found.path, words, code)
        })
    }

    /// Scrolls only when the line is not in sight.
    fn show_line(&self, index: usize) -> Task<Message> {
        let (line, at) = if self.grid { (view::TILE, index / self.grid_columns()) } else { (view::ROW, index) };
        let top = at as f32 * line;
        let y = if top < self.scroll_y {
            top
        } else if top + line > self.scroll_y + self.scroll_height {
            top + line - self.scroll_height
        } else {
            return Task::none();
        };
        scrollable::scroll_to(scrollable::Id::new(LIST_ID), scrollable::AbsoluteOffset { x: 0.0, y })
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
                    Ok(mut rows) => {
                        sort_rows(&mut rows, self.sort, self.descending);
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
                            self.scroll_y = 0.0;
                        }
                        self.clear_confirmations();
                        self.cwd = dir;
                        self.status = match rows.len() {
                            1 => "1 item".into(),
                            n => format!("{n} items"),
                        };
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
            Message::PreviewReady(path, txt, code) => {
                if self.single().map(|s| &s.path) == Some(&path) {
                    self.preview_code = code;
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
                if !self.entries.iter().any(|e| e.path == path) {
                    return Task::none();
                }
                if double {
                    self.last_click = None;
                    return self.update(Message::OpenPath(path));
                }
                return self.choose(&path);
            }
            Message::MoveSelection(across, down) => {
                let shown: Vec<PathBuf> = self.visible().map(|e| e.path.clone()).collect();
                if shown.is_empty() {
                    return Task::none();
                }
                let by = across + down * if self.grid { self.grid_columns() as i32 } else { 1 };
                let now = self.selected.last().and_then(|l| shown.iter().position(|p| p == l));
                let next = now.map_or(0, |i| (i as i32 + by).clamp(0, shown.len() as i32 - 1) as usize);
                self.clear_confirmations();
                return Task::batch([self.choose(&shown[next]), self.show_line(next)]);
            }
            Message::SortBy(by) => {
                // The newest and the biggest first is what one looks for
                self.descending = if self.sort == by { !self.descending } else { by != Sort::Name };
                self.sort = by;
                sort_rows(&mut self.entries, self.sort, self.descending);
            }
            Message::ToggleGrid => {
                self.grid = !self.grid;
                self.scroll_y = 0.0;
                let _ = fs::write(grid_file(), if self.grid { "grid" } else { "list" });
            }
            Message::Scrolled(v) => {
                self.scroll_y = v.absolute_offset().y;
                self.scroll_height = v.bounds().height;
            }
            Message::Resized(width) => self.width = width,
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
                    Key::Named(Named::ArrowDown) => return self.update(Message::MoveSelection(0, 1)),
                    Key::Named(Named::ArrowUp) => return self.update(Message::MoveSelection(0, -1)),
                    Key::Named(Named::ArrowRight) if self.grid => return self.update(Message::MoveSelection(1, 0)),
                    Key::Named(Named::ArrowLeft) if self.grid => return self.update(Message::MoveSelection(-1, 0)),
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
                    "{} {}. Open a folder and press Ctrl+V.",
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
                        format!("{}: {n}", if cut { "Moved" } else { "Copied" })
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
                    self.status = format!("In the Trash: {}", items.len());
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
                    Ok(n) => format!("Deleted: {n}"),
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
                        Ok(_) => self.status = format!("Opened {}", path.file_name().unwrap_or_default().to_string_lossy()),
                        Err(e) => self.status = format!("Not opened: {e}"),
                    }
                }
            }
            Message::OpenInEditor(bin, path) => {
                let mut cmd = Command::new(bin);
                cmd.arg(&path);
                match spawn_reaped(cmd) {
                    Ok(_) => self.status = format!("Opened in the editor."),
                    Err(e) => self.status = format!("The editor did not start: {e}"),
                }
            }
            Message::OpenTerminalHere => {
                let mut cmd = Command::new("alacritty");
                cmd.args(["--working-directory", &self.cwd.to_string_lossy()]);
                if let Err(e) = spawn_reaped(cmd) {
                    self.status = format!("The terminal did not start: {e}");
                }
            }
            Message::OpenYaziHere => {
                let cmd_str = format!(
                    "cd '{}' && (yazi || bash)",
                    self.cwd.to_string_lossy().replace('\'', "'\\''")
                );
                let mut cmd = Command::new("alacritty");
                cmd.args(["--title", "Yazi", "-e", "bash", "-c", &cmd_str]);
                if let Err(e) = spawn_reaped(cmd) {
                    self.status = format!("Yazi did not start: {e}");
                }
            }
            Message::CopyPath(p) => match copy_to_clipboard(&p.to_string_lossy()) {
                Ok(_) => self.status = format!("Copied: {}", p.display()),
                Err(e) => self.status = format!("Not copied: {e}"),
            },
            Message::ToggleNewFolder => {
                self.creating_folder = !self.creating_folder;
                self.new_folder_name.clear();
                if self.creating_folder {
                    return text_input::focus("new-folder");
                }
            }
            Message::NewFolderNameChanged(v) => self.new_folder_name = v,
            Message::CreateNewFolder => {
                let name = self.new_folder_name.trim().to_string();
                if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
                    self.status = "A folder cannot have this name.".into();
                } else {
                    let target = self.cwd.join(&name);
                    match fs::create_dir(&target) {
                        Ok(_) => {
                            self.creating_folder = false;
                            self.new_folder_name.clear();
                            return self.reload();
                        }
                        Err(e) => self.status = format!("The folder was not created: {e}"),
                    }
                }
            }
            Message::RequestDelete => {
                if !self.selected.is_empty() {
                    self.confirm_permanent = None;
                    self.confirm_delete = Some(self.selected.clone());
                    self.status = String::new();
                }
            }
            Message::CancelDelete => {
                self.clear_confirmations();
                self.status = "Nothing was deleted.".into();
            }
            Message::ConfirmDelete => {
                let Some(paths) = self.confirm_delete.take() else {
                    return Task::none();
                };
                if self.deleting {
                    return Task::none();
                }
                self.deleting = true;
                self.status = "Moving to the Trash...".into();
                return spawn_bg(move || {
                    let res = fileops::move_to_trash(&paths);
                    Message::TrashDone(paths, res)
                });
            }
            Message::TrashDone(paths, res) => {
                self.deleting = false;
                match res {
                    Ok(()) => {
                        self.preview_text.clear();
                        return self.reload_with_note(format!("Moved to the Trash: {}", paths.len()));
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
                self.status = "Deleting...".into();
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
                        self.preview_text.clear();
                        "Deleted permanently".into()
                    }
                    Err(e) => format!("Not deleted: {e}"),
                };
                return self.reload_with_note(note);
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, is_dir: bool, size: u64, changed: u64) -> FileRow {
        FileRow {
            name: name.into(),
            path: PathBuf::from(name),
            is_dir,
            size_bytes: size,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(changed)),
            ext: String::new(),
        }
    }

    fn order(by: Sort, descending: bool) -> Vec<String> {
        let mut rows = vec![
            row("Scene 10", false, 5, 30),
            row("scene 2", false, 9, 10),
            row("Zoo", true, 0, 1),
            row("scene 02b", false, 9, 20),
        ];
        sort_rows(&mut rows, by, descending);
        rows.into_iter().map(|r| r.name).collect()
    }

    #[test]
    fn folders_come_first_and_numbers_count_as_numbers() {
        assert_eq!(order(Sort::Name, false), ["Zoo", "scene 2", "scene 02b", "Scene 10"]);
        assert_eq!(order(Sort::Name, true), ["Zoo", "Scene 10", "scene 02b", "scene 2"]);
    }

    #[test]
    fn newest_and_biggest_can_come_first() {
        assert_eq!(order(Sort::Changed, true), ["Zoo", "Scene 10", "scene 02b", "scene 2"]);
        assert_eq!(order(Sort::Size, true), ["Zoo", "scene 2", "scene 02b", "Scene 10"]);
    }

    #[test]
    fn names_that_look_alike_still_have_one_order() {
        assert!(natural("a1", "a01").is_ne());
        assert!(natural("a", "a").is_eq());
        assert!(natural("a", "ab").is_lt());
        assert!(natural("é2", "é10").is_lt());
        assert!(natural("99999999999999999999999", "100000000000000000000000").is_lt());
    }

    #[test]
    fn a_letter_cut_in_two_does_not_hide_the_preview() {
        let path = std::env::temp_dir().join(format!("vetra-preview-{}.txt", std::process::id()));
        fs::write(&path, format!("x{}", "é".repeat(5000))).unwrap();
        let mut entry = row("a.txt", false, 10_001, 0);
        entry.path = path.clone();
        entry.ext = "txt".into();
        let (words, contents) = load_preview(&entry);
        fs::remove_file(path).unwrap();
        assert!(contents && words.starts_with("xéé") && words.ends_with("more in the file"));
    }

    #[test]
    fn dates_are_as_short_as_they_can_be() {
        use chrono::TimeZone;
        let at = |y, m, d| chrono::Local.with_ymd_and_hms(y, m, d, 9, 5, 0).unwrap();
        let now = at(2026, 12, 31);
        assert_eq!(view::short_date(now.into(), now), "Today, 09:05");
        assert_eq!(view::short_date(at(2026, 3, 4).into(), now), "4 Mar, 09:05");
        assert_eq!(view::short_date(at(2024, 3, 14).into(), now), "14 Mar 2024");
    }
}
