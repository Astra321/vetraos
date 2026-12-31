//! Small control files that belong to the running session, never in the shared `/tmp`.

use std::path::PathBuf;

/// The private folder of this session (`/run/user/<uid>`), or one inside `~/.vibeos` without it.
pub fn runtime_dir() -> PathBuf {
    #[cfg(not(test))]
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        if dir.is_absolute() && dir.is_dir() {
            return dir;
        }
    }
    let dir = crate::vibe_home().join("run");
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    dir
}

pub fn runtime_path(name: &str) -> PathBuf {
    runtime_dir().join(name)
}
