//! What the file manager does with files: copy, move, rename, trash and removable drives.
//!
//! Nothing here replaces a file unless the caller says so, and an unfinished copy never stays
//! behind under the final name.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub struct Job {
    cancelled: Arc<AtomicBool>,
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
}

impl Job {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// `(bytes done, bytes in all)`
    pub fn progress(&self) -> (u64, u64) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }

    fn check(&self) -> io::Result<()> {
        if self.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// Stop with an error
    Refuse,
    KeepBoth,
    Replace,
    Skip,
}

fn exists(p: &Path) -> bool {
    // A broken link exists too
    fs::symlink_metadata(p).is_ok()
}

fn is_real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

/// Names in `dest` that `sources` would collide with. Copying next to the original is no
/// collision: the copy gets a new name.
pub fn conflicts(sources: &[PathBuf], dest: &Path) -> Vec<String> {
    sources
        .iter()
        .filter(|s| !same_folder(s, dest))
        .filter_map(|s| s.file_name())
        .filter(|n| exists(&dest.join(n)))
        .map(|n| n.to_string_lossy().to_string())
        .collect()
}

fn same_folder(source: &Path, dest: &Path) -> bool {
    match (source.parent().map(fs::canonicalize), fs::canonicalize(dest)) {
        (Some(Ok(a)), Ok(b)) => a == b,
        _ => false,
    }
}

/// `photo.jpg` becomes `photo (2).jpg`.
fn free_name(dest: &Path, name: &str, is_dir: bool) -> PathBuf {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => {
            let i = name[..i].strip_suffix(".tar").map_or(i, str::len);
            name.split_at(i)
        }
        _ => (name, ""),
    };
    (2u32..)
        .map(|n| dest.join(format!("{stem} ({n}){ext}")))
        .find(|p| !exists(p))
        .expect("there is always a free number")
}

fn tree_size(p: &Path, job: &Job) -> io::Result<u64> {
    job.check()?;
    let meta = fs::symlink_metadata(p)?;
    if !meta.is_dir() {
        return Ok(if meta.is_file() { meta.len() } else { 0 });
    }
    let mut sum = 0;
    for entry in fs::read_dir(p)? {
        sum += tree_size(&entry?.path(), job)?;
    }
    Ok(sum)
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

#[cfg(not(unix))]
fn copy_link(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "links are not supported here"))
}

fn copy_tree(from: &Path, to: &Path, job: &Job) -> io::Result<()> {
    job.check()?;
    let meta = fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        return copy_link(from, to);
    }
    if meta.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()), job)?;
        }
        // Last, since a folder may be read-only. Drives without Linux rights refuse this.
        let _ = fs::set_permissions(to, meta.permissions());
        return Ok(());
    }
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("{} is a device, pipe or socket and cannot be copied", from.display()),
        ));
    }
    let mut input = fs::File::open(from)?;
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        job.check()?;
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        output.write_all(&buf[..n])?;
        job.done.fetch_add(n as u64, Ordering::Relaxed);
    }
    if let Ok(modified) = meta.modified() {
        let _ = output.set_modified(modified);
    }
    drop(output);
    let _ = fs::set_permissions(to, meta.permissions());
    Ok(())
}

/// Waits until everything in `p` is on the drive and not only in memory.
#[cfg(unix)]
fn sync_tree(p: &Path) -> io::Result<()> {
    let kind = fs::symlink_metadata(p)?.file_type();
    if kind.is_dir() {
        for entry in fs::read_dir(p)? {
            sync_tree(&entry?.path())?;
        }
        // Some drives cannot do this for folders
        let _ = fs::File::open(p).and_then(|d| d.sync_all());
    } else if kind.is_file() {
        fs::File::open(p)?.sync_all()?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn sync_tree(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Moves to another drive. The original is removed only when the copy is safely there: a drive
/// pulled out too early must not cost the files.
fn move_by_copy(source: &Path, target: &Path, replace: bool, job: &Job) -> io::Result<()> {
    let part = side_name(target, "part");
    let _ = remove(&part);
    copy_tree(source, &part, job)
        .and_then(|()| sync_tree(&part))
        .and_then(|()| put_in_place(&part, target, replace))
        .inspect_err(|_| {
            let _ = remove(&part);
        })?;
    if let Some(parent) = target.parent() {
        #[cfg(unix)]
        let _ = fs::File::open(parent).and_then(|d| d.sync_all());
        #[cfg(not(unix))]
        let _ = parent;
    }
    remove(source).map_err(|e| io::Error::new(e.kind(), format!("copied, but the original could not be removed: {e}")))
}

/// Removes a file, link or folder. A link is removed itself, never what it points to.
pub fn remove(p: &Path) -> io::Result<()> {
    if is_real_dir(p) {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    }
}

/// A hidden name next to `target`, on the same drive, so that the last step is one rename.
fn side_name(target: &Path, what: &str) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let short: String = name.chars().take(60).collect();
    target.with_file_name(format!(".{short}.{what}-{}", std::process::id()))
}

/// Puts `ready` in the place of `target`. If that fails, what was there comes back.
fn put_in_place(ready: &Path, target: &Path, replace: bool) -> io::Result<()> {
    if !exists(target) {
        return fs::rename(ready, target);
    }
    if !replace {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "the name is already taken"));
    }
    let old = side_name(target, "old");
    fs::rename(target, &old)?;
    if let Err(e) = fs::rename(ready, target) {
        let _ = fs::rename(&old, target);
        return Err(e);
    }
    remove(&old)
}

const EXDEV: i32 = 18;

fn transfer_one(
    source: &Path,
    dest: &Path,
    moving: bool,
    conflict: Conflict,
    job: &Job,
) -> Result<bool, String> {
    let say = |e: io::Error| match e.kind() {
        io::ErrorKind::Interrupted if job.is_cancelled() => "Cancelled.".to_string(),
        _ if e.raw_os_error() == Some(28) => "There is not enough space.".to_string(),
        _ => format!("{}: {e}", source.display()),
    };
    let name = source.file_name().ok_or_else(|| format!("{} cannot be used", source.display()))?;
    let is_dir = fs::symlink_metadata(source).map_err(say)?.is_dir();
    let dest_real = fs::canonicalize(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let parent = source.parent().ok_or("The whole disk cannot be used.")?;
    let source_real = fs::canonicalize(parent).map_err(say)?.join(name);
    if is_dir && dest_real.starts_with(&source_real) {
        return Err(format!("{} cannot be put into itself.", name.to_string_lossy()));
    }

    let mut target = dest_real.join(name);
    let mut conflict = conflict;
    if target == source_real {
        if moving {
            return Ok(false);
        }
        conflict = Conflict::KeepBoth;
    }
    if exists(&target) {
        match conflict {
            Conflict::Refuse => return Err(format!("{} already exists there.", name.to_string_lossy())),
            Conflict::Skip => return Ok(false),
            Conflict::KeepBoth => target = free_name(&dest_real, &name.to_string_lossy(), is_dir),
            // Replacing the folder that holds the source would delete the source
            Conflict::Replace if source_real.starts_with(&target) => {
                return Err(format!("{} is inside the folder it would replace.", source.display()));
            }
            Conflict::Replace => {}
        }
    }
    let replace = conflict == Conflict::Replace;

    if moving {
        match put_in_place(source, &target, replace) {
            Ok(()) => return Ok(true),
            Err(e) if e.raw_os_error() == Some(EXDEV) => {
                return move_by_copy(source, &target, replace, job).map(|()| true).map_err(say);
            }
            Err(e) => return Err(say(e)),
        }
    }
    let part = side_name(&target, "part");
    let _ = remove(&part);
    if let Err(e) = copy_tree(source, &part, job).and_then(|()| put_in_place(&part, &target, replace)) {
        let _ = remove(&part);
        return Err(say(e));
    }
    Ok(true)
}

/// Copies or moves `sources` into the folder `dest`. Returns how many were done. Stops at the
/// first problem; what was finished before stays.
pub fn transfer(
    sources: &[PathBuf],
    dest: &Path,
    moving: bool,
    conflict: Conflict,
    job: &Job,
) -> Result<usize, String> {
    if !moving {
        let total = sources.iter().map(|s| tree_size(s, job).unwrap_or(0)).sum();
        job.total.store(total, Ordering::Relaxed);
    }
    let mut n = 0;
    for source in sources {
        if job.is_cancelled() {
            return Err(format!("Cancelled after {n} of {} item(s).", sources.len()));
        }
        n += transfer_one(source, dest, moving, conflict, job)
            .map_err(|e| if n > 0 { format!("{e} {n} item(s) were done before.") } else { e })?
            as usize;
    }
    Ok(n)
}

pub fn check_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return Err("This name cannot be used.".into());
    }
    if name.len() > 255 {
        return Err("This name is too long.".into());
    }
    Ok(name)
}

pub fn rename(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let target = path.with_file_name(check_name(new_name)?);
    if target == path {
        return Ok(target);
    }
    // On a Windows drive `Photo` and `photo` are one file, and changing the case is allowed
    let same_file = || matches!((fs::canonicalize(path), fs::canonicalize(&target)), (Ok(a), Ok(b)) if a == b)
        && path.file_name().map(|n| n.to_ascii_lowercase()) == target.file_name().map(|n| n.to_ascii_lowercase());
    if exists(&target) && !same_file() {
        return Err(format!("{} already exists.", new_name.trim()));
    }
    fs::rename(path, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

// ---------------------------------------------------------------------------------------------
// Clipboard form that other file managers understand

pub fn percent_encode(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

const CLIP_TYPE: &str = "x-special/gnome-copied-files";

fn clip_text(paths: &[PathBuf], cut: bool) -> String {
    let mut s = String::from(if cut { "cut" } else { "copy" });
    for p in paths {
        s.push_str("\nfile://");
        s.push_str(&percent_encode(&p.to_string_lossy()));
    }
    s
}

fn parse_clip_text(s: &str) -> Option<(Vec<PathBuf>, bool)> {
    let mut lines = s.lines();
    let cut = match lines.next()?.trim() {
        "cut" => true,
        "copy" => false,
        _ => return None,
    };
    let paths: Vec<PathBuf> = lines
        .filter_map(|l| l.trim().strip_prefix("file://"))
        .map(|p| PathBuf::from(percent_decode(p)))
        .filter(|p| p.has_root())
        .collect();
    (!paths.is_empty()).then_some((paths, cut))
}

pub fn put_on_clipboard(paths: &[PathBuf], cut: bool) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .args(["--type", CLIP_TYPE])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("wl-copy: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(clip_text(paths, cut).as_bytes()).map_err(|e| e.to_string())?;
    }
    child.wait().map_err(|e| e.to_string())?;
    Ok(())
}

/// Files copied or cut in this or another file manager: `(paths, cut)`.
pub fn files_on_clipboard() -> Option<(Vec<PathBuf>, bool)> {
    let out = Command::new("timeout")
        .args(["3s", "wl-paste", "--no-newline", "--type", CLIP_TYPE])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse_clip_text(&String::from_utf8_lossy(&out.stdout))
}

// ---------------------------------------------------------------------------------------------
// Trash, as described by the freedesktop.org standard

#[derive(Debug, Clone, PartialEq)]
pub struct TrashItem {
    pub name: String,
    pub original: PathBuf,
    /// `2026-12-30T18:05:00`
    pub deleted: String,
    pub is_dir: bool,
    file: PathBuf,
    info: PathBuf,
}

/// `(trash folder, folder that relative paths start from)`: the one of the home folder and those
/// of the mounted drives.
fn trash_folders(mounts: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| dirs::home_dir().map(|h| h.join(".local/share")));
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut out: Vec<(PathBuf, PathBuf)> = data.map(|d| (d.join("Trash"), PathBuf::from("/"))).into_iter().collect();
    #[cfg(unix)]
    if let Some(uid) = dirs::home_dir().and_then(|h| {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(h).ok().map(|m| m.uid())
    }) {
        for m in mounts {
            out.push((m.join(format!(".Trash-{uid}")), m.clone()));
            out.push((m.join(format!(".Trash/{uid}")), m.clone()));
        }
    }
    let _ = mounts;
    out
}

fn read_trash(folder: &Path, base: &Path) -> Vec<TrashItem> {
    let Ok(rd) = fs::read_dir(folder.join("info")) else { return Vec::new() };
    rd.flatten()
        .filter_map(|e| {
            let info = e.path();
            let stored = info.file_name()?.to_str()?.strip_suffix(".trashinfo")?.to_string();
            let raw = fs::read_to_string(&info).ok()?;
            let field = |key: &str| raw.lines().find_map(|l| l.strip_prefix(key)).map(str::trim);
            let original = base.join(percent_decode(field("Path=")?));
            let file = folder.join("files").join(stored);
            let meta = fs::symlink_metadata(&file).ok()?;
            Some(TrashItem {
                name: original.file_name()?.to_string_lossy().to_string(),
                original,
                deleted: field("DeletionDate=").unwrap_or("").to_string(),
                is_dir: meta.is_dir(),
                file,
                info,
            })
        })
        .collect()
}

pub fn list_trash() -> Vec<TrashItem> {
    let mounts: Vec<PathBuf> = list_drives().into_iter().filter_map(|d| d.mountpoint).collect();
    let mut items: Vec<TrashItem> =
        trash_folders(&mounts).iter().flat_map(|(folder, base)| read_trash(folder, base)).collect();
    items.sort_by(|a, b| b.deleted.cmp(&a.deleted));
    items
}

/// Puts an item back. If its old name is taken by now, it gets a free one. Returns where it is.
pub fn restore(item: &TrashItem) -> Result<PathBuf, String> {
    let parent = item.original.parent().ok_or("The old place is unknown.")?;
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let target = if exists(&item.original) {
        free_name(parent, &item.name, item.is_dir)
    } else {
        item.original.clone()
    };
    match fs::rename(&item.file, &target) {
        Ok(()) => {}
        Err(e) if e.raw_os_error() == Some(EXDEV) => {
            move_by_copy(&item.file, &target, false, &Job::default()).map_err(|e| e.to_string())?;
        }
        Err(e) => return Err(e.to_string()),
    }
    let _ = fs::remove_file(&item.info);
    Ok(target)
}

/// Deletes the given items of the trash for good. Items that arrived later are not touched.
pub fn empty_trash(items: &[TrashItem]) -> Result<usize, String> {
    let mut n = 0;
    for item in items {
        remove(&item.file).map_err(|e| format!("{}: {e}", item.name))?;
        let _ = fs::remove_file(&item.info);
        n += 1;
    }
    Ok(n)
}

pub fn move_to_trash(paths: &[PathBuf]) -> Result<(), String> {
    let out = Command::new("gio")
        .args(["trash", "--"])
        .args(paths)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("the Trash is not available ({e})"))?;
    if out.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if why.is_empty() { "the Trash refused it".into() } else { why })
}

// ---------------------------------------------------------------------------------------------
// USB drives and memory cards

#[derive(Debug, Clone, PartialEq)]
pub struct Drive {
    pub name: String,
    /// `/dev/sdb1`
    pub device: String,
    /// `/dev/sdb`
    pub disk: String,
    pub size: u64,
    pub mountpoint: Option<PathBuf>,
}

/// Removable drives only. Internal partitions, among them the one of Windows, are left out on
/// purpose: opening them is a decision of its own.
fn parse_drives(json: &str) -> Vec<Drive> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let text = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let yes = |v: &serde_json::Value, k: &str| v[k].as_bool().unwrap_or(false) || v[k].as_str() == Some("1");
    let mut out = Vec::new();
    for disk in v["blockdevices"].as_array().into_iter().flatten() {
        let mounted_at = |v: &serde_json::Value| Some(text(v, "mountpoint")).filter(|m| !m.is_empty());
        let parts: Vec<&serde_json::Value> = match disk["children"].as_array() {
            Some(c) if !c.is_empty() => c.iter().collect(),
            _ => vec![disk], // a stick without a partition table
        };
        // The stick that the live system runs from
        let is_system = parts.iter().filter_map(|p| mounted_at(p)).any(|m| {
            m == "/" || m == "[SWAP]" || m.starts_with("/boot") || m.starts_with("/run/live") || m.starts_with("/usr")
        });
        if text(disk, "type") != "disk" || is_system || !(yes(disk, "hotplug") || yes(disk, "rm")) {
            continue;
        }
        for p in parts {
            let fs = text(p, "fstype");
            if fs.is_empty() || fs == "swap" {
                continue;
            }
            let label = text(p, "label");
            out.push(Drive {
                name: if label.is_empty() { text(p, "name") } else { label },
                device: text(p, "path"),
                disk: text(disk, "path"),
                size: p["size"].as_u64().or_else(|| p["size"].as_str()?.parse().ok()).unwrap_or(0),
                mountpoint: mounted_at(p).map(PathBuf::from),
            });
        }
    }
    out
}

pub fn list_drives() -> Vec<Drive> {
    Command::new("lsblk")
        .args(["-J", "-b", "-o", "NAME,PATH,LABEL,SIZE,FSTYPE,MOUNTPOINT,RM,HOTPLUG,TYPE"])
        .stderr(Stdio::null())
        .output()
        .map(|o| parse_drives(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

fn udisks(args: &[&str]) -> Result<String, String> {
    let out = Command::new("timeout")
        .args(["60s", "udisksctl"])
        .args(args)
        .arg("--no-user-interaction")
        .output()
        .map_err(|e| format!("udisksctl: {e}"))?;
    let shown = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if out.status.success() {
        Ok(shown(&out.stdout))
    } else {
        Err(shown(&out.stderr))
    }
}

/// Opens a drive and returns its folder.
pub fn mount(drive: &Drive) -> Result<PathBuf, String> {
    udisks(&["mount", "-b", &drive.device])?;
    list_drives()
        .into_iter()
        .find(|d| d.device == drive.device)
        .and_then(|d| d.mountpoint)
        .ok_or_else(|| "The drive was opened, but its folder was not found.".into())
}

/// Writes everything to the drive and switches it off. Only then may it be pulled out.
pub fn eject(drive: &Drive) -> Result<(), String> {
    for part in list_drives().iter().filter(|d| d.disk == drive.disk && d.mountpoint.is_some()) {
        udisks(&["unmount", "-b", &part.device]).map_err(|e| {
            if e.contains("busy") {
                format!("{} is still in use. Close the programs that use it, then try again.", part.name)
            } else {
                e
            }
        })?;
    }
    // Card readers cannot be switched off; without open partitions pulling the card is safe
    let _ = udisks(&["power-off", "-b", &drive.disk]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_to_another_drive_copies_first_and_removes_last() {
        let d = Dir::new("drive");
        d.put("album/a/b.txt", "text");
        let source = d.0.join("album");
        let target = d.dest().join("album");
        let stopped = Job::default();
        stopped.cancel();
        assert!(move_by_copy(&source, &target, false, &stopped).is_err());
        assert_eq!(d.read("album/a/b.txt"), "text", "nothing is lost when it is stopped");
        assert_eq!(fs::read_dir(d.dest()).unwrap().count(), 0, "no half copy stays");
        move_by_copy(&source, &target, false, &Job::default()).unwrap();
        assert_eq!(d.read("dest/album/a/b.txt"), "text");
        assert!(!source.exists());
    }

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("vetra-fileops-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(d.join("dest")).unwrap();
            Dir(d)
        }
        fn put(&self, rel: &str, text: &str) -> PathBuf {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            p
        }
        fn read(&self, rel: &str) -> String {
            fs::read_to_string(self.0.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
        }
        fn dest(&self) -> PathBuf {
            self.0.join("dest")
        }
        fn names(&self, rel: &str) -> Vec<String> {
            let mut v: Vec<String> = fs::read_dir(self.0.join(rel))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            v.sort();
            v
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_existing_name_is_never_replaced_silently() {
        let d = Dir::new("conflict");
        let src = [d.put("a.txt", "new")];
        d.put("dest/a.txt", "old");
        let job = Job::default();
        assert_eq!(conflicts(&src, &d.dest()), ["a.txt"]);
        assert!(transfer(&src, &d.dest(), false, Conflict::Refuse, &job).unwrap_err().contains("already exists"));
        assert_eq!(transfer(&src, &d.dest(), false, Conflict::Skip, &job), Ok(0));
        assert_eq!(d.read("dest/a.txt"), "old");
        assert_eq!(transfer(&src, &d.dest(), false, Conflict::KeepBoth, &job), Ok(1));
        assert_eq!((d.read("dest/a.txt"), d.read("dest/a (2).txt")), ("old".into(), "new".into()));
        assert_eq!(transfer(&src, &d.dest(), false, Conflict::Replace, &job), Ok(1));
        assert_eq!(d.read("dest/a.txt"), "new");
        assert_eq!(d.names("dest"), ["a (2).txt", "a.txt"], "no helper files may stay behind");
    }

    #[test]
    fn folders_are_copied_and_moved_whole() {
        let d = Dir::new("tree");
        d.put("proj/src/main.rs", "fn main() {}");
        d.put("proj/README", "hi");
        let src = [d.0.join("proj")];
        let job = Job::default();
        assert_eq!(transfer(&src, &d.dest(), false, Conflict::Refuse, &job), Ok(1));
        assert_eq!(d.read("dest/proj/src/main.rs"), "fn main() {}");
        assert_eq!(job.progress(), (14, 14));
        // Next to the original a copy gets its own name; moving there changes nothing
        assert_eq!(transfer(&src, &d.0, false, Conflict::Refuse, &job), Ok(1));
        assert_eq!(d.read("proj (2)/README"), "hi");
        assert_eq!(transfer(&src, &d.0, true, Conflict::Replace, &job), Ok(0));
        // A replaced folder is replaced, not mixed
        d.put("dest/proj/extra", "x");
        assert_eq!(transfer(&src, &d.dest(), true, Conflict::Replace, &job), Ok(1));
        assert_eq!(d.names("dest/proj"), ["README", "src"]);
        assert!(!src[0].exists());
    }

    #[test]
    fn a_folder_cannot_go_into_itself() {
        let d = Dir::new("self");
        d.put("a/b/c/x", "keep");
        let a = [d.0.join("a")];
        for moving in [false, true] {
            assert!(transfer(&a, &d.0.join("a/b"), moving, Conflict::Replace, &Job::default()).is_err());
        }
        // a/a would replace the folder it lies in
        d.put("a/a/y", "keep");
        assert!(transfer(&[d.0.join("a/a")], &d.0, true, Conflict::Replace, &Job::default()).is_err());
        assert_eq!((d.read("a/b/c/x"), d.read("a/a/y")), ("keep".into(), "keep".into()));
    }

    #[test]
    fn an_unfinished_copy_leaves_nothing_behind() {
        let d = Dir::new("cancel");
        let src = [d.put("big", &"x".repeat(5000))];
        let job = Job::default();
        job.cancel();
        assert!(transfer(&src, &d.dest(), false, Conflict::Refuse, &job).unwrap_err().contains("Cancelled"));
        assert!(d.names("dest").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_fails_half_way_leaves_nothing_behind() {
        let d = Dir::new("half");
        d.put("p/a", "fine");
        let _socket = std::os::unix::net::UnixListener::bind(d.0.join("p/z.sock")).unwrap();
        assert!(transfer(&[d.0.join("p")], &d.dest(), false, Conflict::Refuse, &Job::default()).is_err());
        assert!(d.names("dest").is_empty());
        assert_eq!(d.read("p/a"), "fine");
    }

    #[cfg(unix)]
    #[test]
    fn links_stay_links() {
        let d = Dir::new("links");
        d.put("outside/secret", "s");
        fs::create_dir_all(d.0.join("p")).unwrap();
        std::os::unix::fs::symlink(d.0.join("outside"), d.0.join("p/link")).unwrap();
        std::os::unix::fs::symlink("missing", d.0.join("p/broken")).unwrap();
        transfer(&[d.0.join("p")], &d.dest(), true, Conflict::Refuse, &Job::default()).unwrap();
        assert!(fs::symlink_metadata(d.0.join("dest/p/link")).unwrap().is_symlink());
        assert_eq!(fs::read_link(d.0.join("dest/p/broken")).unwrap(), Path::new("missing"));
        remove(&d.0.join("dest/p/link")).unwrap();
        assert_eq!(d.read("outside/secret"), "s");
    }

    #[test]
    fn names_are_checked_when_renaming() {
        let d = Dir::new("rename");
        let a = d.put("a.txt", "a");
        d.put("b.txt", "b");
        for bad in ["", " ", "..", "x/y", "b.txt"] {
            assert!(rename(&a, bad).is_err(), "{bad:?}");
        }
        let c = rename(&a, " c.txt ").unwrap();
        assert_eq!(c.file_name().unwrap(), "c.txt");
        assert_eq!(d.names("."), ["b.txt", "c.txt", "dest"]);
        assert_eq!(rename(&c, "C.txt").unwrap().file_name().unwrap(), "C.txt");
    }

    #[test]
    fn free_names_keep_the_ending() {
        let d = Dir::new("free");
        d.put("dest/a (2).tar.gz", "");
        let name = |n: &str, dir: bool| free_name(&d.dest(), n, dir).file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name("a.tar.gz", false), "a (3).tar.gz");
        assert_eq!(name("v1.2", true), "v1.2 (2)");
        assert_eq!(name(".bashrc", false), ".bashrc (2)");
    }

    #[test]
    fn the_clipboard_text_survives_special_characters() {
        let paths = vec![PathBuf::from("/home/v/صور/a b%20#.png"), PathBuf::from("/x")];
        let text = clip_text(&paths, true);
        assert!(text.starts_with("cut\nfile:///home/v/%D8"));
        assert_eq!(parse_clip_text(&text), Some((paths, true)));
        assert_eq!(parse_clip_text("just some text"), None);
        assert_eq!(percent_decode("100%"), "100%");
    }

    #[test]
    fn trash_items_go_back_where_they_were() {
        let d = Dir::new("trash");
        let trash = d.0.join("Trash");
        d.put("Trash/files/n.txt", "text");
        d.put("Trash/info/n.txt.trashinfo", "[Trash Info]\nPath=docs/my%20note.txt\nDeletionDate=2026-12-01T10:00:00\n");
        d.put("Trash/info/orphan.trashinfo", "[Trash Info]\nPath=gone\n");
        let items = read_trash(&trash, &d.0);
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].name.as_str(), items[0].deleted.as_str()), ("my note.txt", "2026-12-01T10:00:00"));
        d.put("docs/my note.txt", "newer");
        let back = restore(&items[0]).unwrap();
        assert_eq!(back.file_name().unwrap(), "my note (2).txt");
        assert_eq!((d.read("docs/my note.txt"), d.read("docs/my note (2).txt")), ("newer".into(), "text".into()));
        assert!(read_trash(&trash, &d.0).is_empty());
    }

    #[test]
    fn only_removable_drives_are_listed() {
        let json = r#"{"blockdevices":[
          {"name":"nvme0n1","path":"/dev/nvme0n1","label":null,"size":512,"fstype":null,"mountpoint":null,"rm":false,"hotplug":false,"type":"disk","children":[
            {"name":"nvme0n1p3","path":"/dev/nvme0n1p3","label":"Windows","size":400,"fstype":"ntfs","mountpoint":null,"rm":false,"hotplug":false,"type":"part"}]},
          {"name":"sda","path":"/dev/sda","label":null,"size":64,"fstype":null,"mountpoint":null,"rm":true,"hotplug":true,"type":"disk","children":[
            {"name":"sda1","path":"/dev/sda1","label":"PHOTOS","size":60,"fstype":"exfat","mountpoint":"/media/v/PHOTOS","rm":true,"hotplug":true,"type":"part"},
            {"name":"sda2","path":"/dev/sda2","label":null,"size":4,"fstype":null,"mountpoint":null,"rm":true,"hotplug":true,"type":"part"}]},
          {"name":"sdb","path":"/dev/sdb","label":"LIVE","size":8,"fstype":"iso9660","mountpoint":"/run/live/medium","rm":true,"hotplug":true,"type":"disk"},
          {"name":"loop0","path":"/dev/loop0","label":null,"size":8,"fstype":"squashfs","mountpoint":"/x","rm":true,"hotplug":true,"type":"loop"}]}"#;
        let drives = parse_drives(json);
        assert_eq!(drives.len(), 1);
        assert_eq!((drives[0].name.as_str(), drives[0].disk.as_str()), ("PHOTOS", "/dev/sda"));
        assert!(parse_drives("not json").is_empty());
    }
}
