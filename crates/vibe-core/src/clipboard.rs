use serde::{Deserialize, Serialize};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::runtime::runtime_path;
use crate::vibe_home;

const MAX_ENTRIES: usize = 25;
const MAX_IMAGE_BYTES: u64 = 50_000_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipEntry {
    pub text: String,
    pub preview: String,
    pub looks_like_error: bool,
    /// Pinned entries survive "Clear History" and are never pushed out by new ones.
    #[serde(default)]
    pub pinned: bool,
    /// File name inside the picture folder; empty for text.
    #[serde(default)]
    pub image: String,
}

impl ClipEntry {
    pub fn image_path(&self) -> Option<PathBuf> {
        // Only a plain name: the entry must never lead out of our own folder
        (!self.image.is_empty() && !self.image.contains(['/', '\\'])).then(|| image_dir().join(&self.image))
    }

    fn is_same(&self, other: &ClipEntry) -> bool {
        self.image == other.image && self.text == other.text
    }
}

fn history_path() -> PathBuf {
    vibe_home().join("clipboard.json")
}

fn image_dir() -> PathBuf {
    vibe_home().join("clipboard-images")
}

/// New pictures, written by `vetra-clip-watch`.
fn incoming_dir() -> PathBuf {
    runtime_path("vetra-clip")
}

/// Fingerprint of what was on the clipboard when it was deleted from the history. The dock and the
/// panel are two programs, so this is a file.
fn forgotten_path() -> PathBuf {
    vibe_home().join("clipboard-forgotten")
}

pub fn load_clipboard_history() -> Vec<ClipEntry> {
    fs::read_to_string(history_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_clipboard_history(entries: &[ClipEntry]) -> Result<(), String> {
    let path = history_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(entries).map_err(|e| e.to_string())?;
    // Copied text is often private: owner-only file, replaced in one step
    crate::harness::write_secret_file(&path, &json)?;
    remove_unused_images(entries);
    Ok(())
}

fn remove_unused_images(entries: &[ClipEntry]) {
    for file in fs::read_dir(image_dir()).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if !entries.iter().any(|e| e.image == name) {
            let _ = fs::remove_file(file.path());
        }
    }
}

fn fingerprint(data: impl Hash) -> String {
    let mut h = DefaultHasher::new();
    data.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn image_size(e: &ClipEntry) -> u64 {
    e.image_path().and_then(|p| fs::metadata(p).ok()).map_or(0, |m| m.len())
}

/// Puts an entry in front and lets the oldest unpinned ones go when there are too many.
fn add_entry(history: &mut Vec<ClipEntry>, mut entry: ClipEntry) {
    if let Some(at) = history.iter().position(|e| e.is_same(&entry)) {
        entry.pinned = history.remove(at).pinned;
    }
    history.insert(0, entry);
    let mut kept = 0;
    history.retain(|e| {
        kept += usize::from(!e.pinned);
        e.pinned || kept <= MAX_ENTRIES
    });
    while history.iter().map(image_size).sum::<u64>() > MAX_IMAGE_BYTES {
        // The newest stays, even alone
        let Some(oldest) = history.iter().skip(1).rposition(|e| !e.pinned && !e.image.is_empty()) else {
            break;
        };
        history.remove(oldest + 1);
    }
}

fn text_entry(text: &str) -> Option<ClipEntry> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 32_000 {
        return None;
    }
    let single_line: String = trimmed.lines().take(2).map(|l| l.trim()).collect::<Vec<_>>().join(" ");
    let preview = if single_line.chars().count() > 86 {
        let cut: String = single_line.chars().take(85).collect();
        format!("{cut}…")
    } else {
        single_line
    };
    let lower = trimmed.to_lowercase();
    let looks_like_error = ["error:", "exception", "traceback", "panicked at", "eaddrinuse", "failed"]
        .iter()
        .any(|w| lower.contains(w));
    Some(ClipEntry { text: trimmed.to_string(), preview, looks_like_error, ..Default::default() })
}

/// Deletes everything that is not pinned.
pub fn clear_clipboard_history() -> Result<(), String> {
    forget(|e| !e.pinned)
}

pub fn delete_clip(entry: &ClipEntry) -> Result<(), String> {
    forget(|e| e.is_same(entry))
}

fn forget(remove: impl Fn(&ClipEntry) -> bool) -> Result<(), String> {
    let (gone, kept): (Vec<_>, Vec<_>) = load_clipboard_history().into_iter().partition(|e| remove(e));
    // Text that is still on the clipboard would come straight back
    if let Some(now) = read_system_clipboard() {
        if gone.iter().any(|e| e.text == now.trim()) {
            crate::harness::write_secret_file(&forgotten_path(), &fingerprint(now.trim()))?;
        }
    }
    save_clipboard_history(&kept)
}

pub fn pin_clip(entry: &ClipEntry, pinned: bool) -> Result<(), String> {
    let mut history = load_clipboard_history();
    let pinned_bytes: u64 = history.iter().filter(|e| e.pinned).map(image_size).sum();
    if pinned && pinned_bytes + image_size(entry) > MAX_IMAGE_BYTES {
        return Err("Pinned pictures may take 50 MB together. Unpin one first.".into());
    }
    let Some(e) = history.iter_mut().find(|e| e.is_same(entry)) else {
        return Err("This entry is no longer in the history.".into());
    };
    e.pinned = pinned;
    save_clipboard_history(&history)
}

/// Watches the clipboard for the dock. The history is read again before each change, because pins and
/// deletions come from the panel, which is another program.
#[derive(Default)]
pub struct ClipRecorder {
    last: String,
}

impl ClipRecorder {
    pub fn poll(&mut self) {
        if let Some(text) = read_system_clipboard() {
            self.record_text(&text);
        }
        record_new_images();
    }

    fn record_text(&mut self, text: &str) {
        let print = fingerprint(text.trim());
        if print == self.last {
            return;
        }
        self.last = print.clone();
        if fs::read_to_string(forgotten_path()).is_ok_and(|f| f == print) {
            return;
        }
        let _ = fs::remove_file(forgotten_path());
        let Some(entry) = text_entry(text) else { return };
        let mut history = load_clipboard_history();
        if history.first().is_some_and(|e| e.is_same(&entry)) {
            return;
        }
        add_entry(&mut history, entry);
        let _ = save_clipboard_history(&history);
    }
}

fn record_new_images() {
    let mut new: Vec<PathBuf> = fs::read_dir(incoming_dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .collect();
    if new.is_empty() {
        return;
    }
    new.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    let mut history = load_clipboard_history();
    for path in new {
        if let Some(entry) = store_image(&path) {
            add_entry(&mut history, entry);
        }
        let _ = fs::remove_file(&path);
    }
    let _ = save_clipboard_history(&history);
}

fn store_image(path: &std::path::Path) -> Option<ClipEntry> {
    let data = fs::read(path).ok()?;
    // Width and height stand at a fixed place at the start of every PNG file
    if data.len() < 24 || !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let number = |at: usize| u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    let name = format!("{}.png", fingerprint(&data));
    let dir = image_dir();
    fs::create_dir_all(&dir).ok()?;
    let target = dir.join(&name);
    if !target.exists() {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        if opts.open(&target).and_then(|mut f| f.write_all(&data)).is_err() {
            let _ = fs::remove_file(&target);
            return None;
        }
    }
    Some(ClipEntry {
        preview: format!("Picture, {} x {}", number(16), number(20)),
        image: name,
        ..Default::default()
    })
}

/// Puts an entry back on the clipboard, text or picture.
pub fn copy_clip(entry: &ClipEntry) -> Result<(), String> {
    let Some(path) = entry.image_path() else {
        return copy_to_clipboard(&entry.text);
    };
    let file = fs::File::open(&path).map_err(|_| "This picture is no longer there.".to_string())?;
    let status = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::from(file))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| "The picture could not be copied.".into())
}

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        let mut child = Command::new("wl-copy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("wl-copy exited with status {status}"))
        }
    }
    #[cfg(windows)]
    {
        let mut child = Command::new("clip")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("clip exited with status {status}"))
        }
    }
}

fn read_system_clipboard() -> Option<String> {
    #[cfg(unix)]
    {
        // Password managers mark what they copy so that history tools leave it alone
        let types = Command::new("wl-paste").arg("--list-types").stderr(Stdio::null()).output().ok()?;
        if String::from_utf8_lossy(&types.stdout).contains("x-kde-passwordManagerHint") {
            return None;
        }
        // Try UTF-8 MIME type first (used by Chromium, VS Code, Electron, GTK4), then fallback to text/plain
        for mime in ["text/plain;charset=utf-8", "text/plain"] {
            if let Ok(out) = Command::new("wl-paste")
                .args(["--no-newline", "--type", mime])
                .stderr(Stdio::null())
                .output()
            {
                if out.status.success() {
                    if let Ok(txt) = String::from_utf8(out.stdout) {
                        if !txt.is_empty() {
                            return Some(txt);
                        }
                    }
                }
            }
        }
        None
    }
    #[cfg(windows)]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(text: &str) -> ClipEntry {
        text_entry(text).unwrap()
    }

    fn png(fill: u8, size: usize) -> Vec<u8> {
        let mut d = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x07\x80\0\0\x04\x38".to_vec();
        d.resize(size, fill);
        d
    }

    /// One test, because all of it works on the same files.
    #[test]
    fn the_history_keeps_pins_and_pictures() {
        fs::create_dir_all(vibe_home()).unwrap();
        // A file from an earlier version has neither pins nor pictures
        fs::write(history_path(), r#"[{"text":"old","preview":"old","looks_like_error":false}]"#).unwrap();
        assert_eq!(load_clipboard_history()[0].text, "old");

        let mut dock = ClipRecorder::default();
        pin_clip(&clip("old"), true).unwrap();
        for i in 0..30 {
            dock.record_text(&format!("entry {i}"));
        }
        let h = load_clipboard_history();
        assert_eq!(h.len(), MAX_ENTRIES + 1, "25 and the pinned one");
        assert_eq!(h[0].text, "entry 29");
        assert!(h.last().unwrap().pinned);

        // A picture arrives twice and is stored once
        fs::create_dir_all(incoming_dir()).unwrap();
        fs::write(incoming_dir().join("a.png"), png(1, 100)).unwrap();
        fs::write(incoming_dir().join("half.tmp"), png(2, 100)).unwrap();
        fs::write(incoming_dir().join("no.png"), b"not a picture, but long enough").unwrap();
        record_new_images();
        fs::write(incoming_dir().join("b.png"), png(1, 100)).unwrap();
        record_new_images();
        let h = load_clipboard_history();
        assert_eq!(h.iter().filter(|e| !e.image.is_empty()).count(), 1);
        assert_eq!(h[0].preview, "Picture, 1920 x 1080");
        let picture = h[0].image_path().unwrap();
        assert!(picture.exists());

        // Too large together: the older picture goes, a pinned one would stay
        let big = MAX_IMAGE_BYTES as usize - 50;
        fs::write(incoming_dir().join("c.png"), png(3, big)).unwrap();
        record_new_images();
        assert!(!picture.exists());
        let h = load_clipboard_history();
        assert_eq!(h.iter().filter(|e| !e.image.is_empty()).count(), 1);
        pin_clip(&h[0], true).unwrap();

        // Clearing keeps both pins and removes the rest
        clear_clipboard_history().unwrap();
        let h = load_clipboard_history();
        assert_eq!(h.len(), 2, "{:?}", h.iter().map(|e| &e.preview).collect::<Vec<_>>());
        assert!(h.iter().all(|e| e.pinned));
        delete_clip(&h[0]).unwrap();
        assert_eq!(fs::read_dir(image_dir()).unwrap().count(), 0);

        // Deleted while still on the clipboard: it must not come back until something else was copied
        fs::write(forgotten_path(), fingerprint("secret")).unwrap();
        let mut restarted = ClipRecorder::default();
        restarted.record_text("secret");
        assert!(!load_clipboard_history().iter().any(|e| e.text == "secret"));
        restarted.record_text("other");
        restarted.record_text("secret");
        assert_eq!(load_clipboard_history()[0].text, "secret");
    }

    #[test]
    fn an_entry_cannot_point_outside_the_picture_folder() {
        let e = ClipEntry { image: "../../.ssh/id_ed25519".into(), ..Default::default() };
        assert_eq!(e.image_path(), None);
        assert_eq!(clip("x").image_path(), None);
    }
}
