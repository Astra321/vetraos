//! The bubblewrap sandbox shared by `vibe-box` and the AI agent's commands: the project is
//! writable, the rest of the home folder is hidden and `sudo` does not work.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The way to the person's desktop, where a command could type and read along.
const DESKTOP_ENV: &[&str] = &[
    "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "SSH_AUTH_SOCK",
    "LABWC_PID",
];

/// Names of variables that hold keys and passwords. A command an AI writes has no use for them.
fn is_secret_name(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASS", "CREDENTIAL", "DATABASE_URL", "REDIS_URL", "MONGO", "DSN", "COOKIE"]
        .iter()
        .any(|w| name.contains(w))
}

/// Every secret in the environment, and everything in `own`, the person's `~/.vibeos/env`.
fn secret_env(own: &str) -> Vec<String> {
    let mut names: Vec<String> = own
        .lines()
        .filter_map(|l| l.trim().trim_start_matches("export ").split_once('='))
        .map(|(name, _)| name.trim().to_string())
        .filter(|n| !n.is_empty() && !n.starts_with('#') && n != "PATH")
        .chain(std::env::vars_os().map(|(n, _)| n.to_string_lossy().into_owned()).filter(|n| is_secret_name(n)))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The Git folders in `project`, those of projects inside it and of submodules as well.
fn git_folders(project: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut walk = walkdir::WalkDir::new(project).max_depth(6).into_iter();
    while let Some(entry) = walk.next() {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_dir() {
            continue;
        }
        let name = entry.file_name();
        if name == "node_modules" || name == "target" {
            walk.skip_current_dir();
        } else if name == ".git" {
            found.push(entry.path().to_path_buf());
            walk.skip_current_dir();
            found.extend(
                walkdir::WalkDir::new(entry.path().join("modules"))
                    .into_iter()
                    .flatten()
                    .filter(|e| e.file_name() == "HEAD" && e.path().with_file_name("config").is_file())
                    .filter_map(|e| e.path().parent().map(Path::to_path_buf)),
            );
        }
    }
    found
}

/// Why `folder` may not be opened to the AI, if it may not. Links are followed first.
fn refuse_extra(folder: &Path, home: &Path) -> Option<&'static str> {
    if !folder.is_absolute() {
        return Some("is not a whole path");
    }
    let check = |folder: &Path, home: &Path| {
        if home.starts_with(folder) {
            return Some("contains your whole home folder");
        }
        let first = folder.strip_prefix(home).ok()?.components().next()?;
        first
            .as_os_str()
            .to_string_lossy()
            .starts_with('.')
            .then_some("is a hidden folder, where programs keep logins and settings")
    };
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    // As it is written too: what does not exist yet cannot be followed
    check(folder, home).or_else(|| check(&real(folder), &real(home)))
}

fn from_home(entry: &str, home: &Path) -> PathBuf {
    entry.strip_prefix("~/").map_or_else(|| PathBuf::from(entry), |rest| home.join(rest))
}

/// A sentence about each folder in the settings that will not be opened to the AI.
pub fn refused_folders(setting: &str) -> Vec<String> {
    let Some(home) = dirs::home_dir() else { return Vec::new() };
    setting
        .split([',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| refuse_extra(&from_home(s, &home), &home).map(|why| format!("{s} {why}")))
        .collect()
}

pub struct Sandbox {
    pub home: PathBuf,
    pub project: PathBuf,
    /// Folders inside the home folder that may be read: `(path below home, may be changed)`
    pub home_paths: Vec<(&'static str, bool)>,
    /// Other folders the person allowed for this
    pub extra: Vec<PathBuf>,
    /// End everything when the program that started it ends. Servers have to outlive it.
    pub die_with_parent: bool,
    /// Variables the command does not get
    pub hidden_env: Vec<String>,
    /// Git folders in the project
    pub git: Vec<PathBuf>,
}

/// Tools and download caches that `npm install`, `cargo build` and `pip install` need. Files
/// with logins, such as `~/.cargo/credentials.toml` and `~/.npmrc`, are not among them.
pub const BUILD_TOOL_PATHS: &[(&str, bool)] = &[
    (".local/bin", false),
    (".gitconfig", false),
    (".rustup", false),
    (".cargo/bin", false),
    (".cargo/registry", true),
    (".cargo/git", true),
    (".nvm", false),
    (".npm", true),
    (".cache/pip", true),
    (".cache/uv", true),
    (".local/share/pnpm", true),
    (".bun", false),
    ("go/pkg", true),
];

impl Sandbox {
    /// For a command that the AI agent runs in `project`.
    pub fn for_agent(project: &Path, extra: &[String]) -> Result<Self, String> {
        let home = dirs::home_dir().ok_or("The home folder is unknown.")?;
        let project = std::fs::canonicalize(project).map_err(|e| format!("{}: {e}", project.display()))?;
        let home_real = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
        if home_real.starts_with(&project) {
            return Err(format!(
                "The workspace {} contains your whole home folder. Choose a project folder instead.",
                project.display()
            ));
        }
        Ok(Self {
            extra: extra
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| from_home(s, &home))
                .filter(|p| refuse_extra(p, &home).is_none())
                .collect(),
            hidden_env: secret_env(&std::fs::read_to_string(crate::vibe_home().join("env")).unwrap_or_default()),
            git: Self::protect_git(&project),
            home,
            project,
            home_paths: BUILD_TOOL_PATHS.to_vec(),
            die_with_parent: true,
        })
    }

    /// Finds the Git folders and makes sure that there is something to protect in them: what is
    /// missing could be created by the command.
    pub fn protect_git(project: &Path) -> Vec<PathBuf> {
        let found = git_folders(project);
        for git in &found {
            let _ = std::fs::create_dir(git.join("hooks"));
        }
        found
    }

    /// Arguments for `bwrap`, without the command. `exists` is passed in so that tests can run
    /// anywhere.
    pub fn args(&self, exists: impl Fn(&Path) -> bool) -> Vec<String> {
        let mut a: Vec<String> = Vec::new();
        let mut add = |parts: &[&str]| a.extend(parts.iter().map(|s| s.to_string()));
        if self.die_with_parent {
            add(&["--die-with-parent", "--new-session"]);
        }
        add(&["--unshare-pid", "--unshare-ipc"]);
        for dir in ["/usr", "/bin", "/lib", "/etc"] {
            add(&["--ro-bind", dir, dir]);
        }
        add(&["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"]);
        let home = self.home.to_string_lossy();
        add(&["--tmpfs", &home]);
        for dir in ["/lib64", "/sbin", "/run/systemd/resolve", "/run/NetworkManager/resolv.conf"] {
            if exists(Path::new(dir)) {
                add(&["--ro-bind", dir, dir]);
            }
        }
        for (rel, writable) in &self.home_paths {
            let p = self.home.join(rel);
            if exists(&p) {
                let s = p.to_string_lossy();
                add(&[if *writable { "--bind" } else { "--ro-bind" }, &s, &s]);
            }
        }
        for p in self.extra.iter().chain([&self.project]) {
            if exists(p) {
                let s = p.to_string_lossy();
                add(&["--bind", &s, &s]);
            }
        }
        // Git runs programs named in these files later, outside the sandbox. The folder itself is
        // mounted too: that way it cannot be renamed and replaced by another one.
        for git in &self.git {
            let s = git.to_string_lossy();
            add(&["--bind", &s, &s]);
            for name in ["hooks", "config", "config.worktree"] {
                let p = git.join(name);
                if exists(&p) {
                    let s = p.to_string_lossy();
                    add(&["--ro-bind", &s, &s]);
                }
            }
        }
        for name in DESKTOP_ENV.iter().copied().chain(self.hidden_env.iter().map(String::as_str)) {
            add(&["--unsetenv", name]);
        }
        add(&["--chdir", &self.project.to_string_lossy(), "--"]);
        a
    }

    pub fn wrap(&self, command: &[&str]) -> Vec<String> {
        let mut out = vec!["bwrap".to_string()];
        out.extend(self.args(|p| p.exists()));
        out.extend(command.iter().map(|s| s.to_string()));
        out
    }
}

/// Adds `argv` to `cmd`. In the sandbox, the command also loses the way to sockets that have a name
/// but no file: the X server of the desktop listens on one, and hiding `/tmp` does not hide that.
/// Linux can do this since 6.12 (Landlock); on an older one the rest of the sandbox still holds.
pub fn add_to<'a>(cmd: &'a mut Command, argv: &[String]) -> &'a mut Command {
    #[cfg(target_os = "linux")]
    if argv.first().is_some_and(|a| a == "bwrap") {
        use std::os::unix::process::CommandExt;
        // SAFETY: between fork and exec only system calls are made, nothing is allocated
        unsafe {
            cmd.pre_exec(leave_abstract_sockets);
        }
    }
    cmd.args(argv)
}

#[cfg(target_os = "linux")]
fn leave_abstract_sockets() -> std::io::Result<()> {
    #[repr(C)]
    struct Rules {
        files: u64,
        network: u64,
        scoped: u64,
    }
    const ABSTRACT_UNIX_SOCKET: u64 = 1;
    let rules = Rules { files: 0, network: 0, scoped: ABSTRACT_UNIX_SOCKET };
    // SAFETY: `rules` lives through the call and its size is passed along
    unsafe {
        let fd = libc::syscall(libc::SYS_landlock_create_ruleset, &rules, std::mem::size_of::<Rules>(), 0u32);
        if fd < 0 {
            return Ok(());
        }
        let done = libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::syscall(libc::SYS_landlock_restrict_self, fd, 0u32) == 0;
        let result = if done { Ok(()) } else { Err(std::io::Error::last_os_error()) };
        libc::close(fd as libc::c_int);
        result
    }
}

/// Whether this Linux can do what `leave_abstract_sockets` asks for (Landlock version 6).
#[cfg(all(test, target_os = "linux"))]
pub fn can_leave_abstract_sockets() -> bool {
    const ASK_FOR_VERSION: u32 = 1;
    // SAFETY: with this flag the call only returns a number
    unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, std::ptr::null::<u8>(), 0usize, ASK_FOR_VERSION) >= 6 }
}

/// Bubblewrap is installed and the system lets it work.
pub fn available() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    // Only success is remembered: the person may install it while the window is open
    static OK: AtomicBool = AtomicBool::new(false);
    if !OK.load(Ordering::Relaxed) {
        let works = Command::new("bwrap")
            .args(["--ro-bind", "/", "/", "--unshare-pid", "true"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        OK.store(works, Ordering::Relaxed);
    }
    OK.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Sandbox {
        Sandbox {
            home: "/home/vibe".into(),
            project: "/home/vibe/Projects/app".into(),
            home_paths: BUILD_TOOL_PATHS.to_vec(),
            extra: vec!["/data/assets".into()],
            die_with_parent: true,
            hidden_env: vec!["STRIPE_SECRET".into()],
            git: vec!["/home/vibe/Projects/app/.git".into(), "/home/vibe/Projects/app/sub/.git".into()],
        }
    }

    fn position(args: &[String], wanted: &[&str]) -> usize {
        args.windows(wanted.len())
            .position(|w| w.iter().zip(wanted).all(|(a, b)| a == b))
            .unwrap_or_else(|| panic!("{wanted:?} is missing in {args:?}"))
    }

    #[test]
    fn only_the_project_and_caches_are_reachable() {
        let args = sample().args(|_| true).iter().map(|s| s.replace('\\', "/")).collect::<Vec<_>>();
        let hidden = position(&args, &["--tmpfs", "/home/vibe"]);
        let project = position(&args, &["--bind", "/home/vibe/Projects/app", "/home/vibe/Projects/app"]);
        assert!(hidden < project, "the project has to be put back after the home folder is hidden");
        for git in ["/home/vibe/Projects/app/.git", "/home/vibe/Projects/app/sub/.git"] {
            let fixed = position(&args, &["--bind", git, git]);
            assert!(project < fixed && fixed < position(&args, &["--ro-bind", &format!("{git}/hooks")]));
        }
        position(&args, &["--bind", "/data/assets", "/data/assets"]);
        for name in ["STRIPE_SECRET", "DISPLAY", "WAYLAND_DISPLAY", "SSH_AUTH_SOCK"] {
            position(&args, &["--unsetenv", name]);
        }
        for private in [".ssh", ".gnupg", ".vibeos", "credentials", ".npmrc", ".mozilla", "/run/dbus"] {
            assert!(!args.iter().any(|a| a.contains(private)), "{private} must stay hidden");
        }
        assert_eq!(args.last().unwrap(), "--");
    }

    #[test]
    fn missing_folders_are_left_out() {
        let args = sample().args(|p| p.ends_with("app"));
        assert!(!args.iter().any(|a| a.contains(".rustup") || a.contains("assets")));
    }

    #[test]
    fn the_home_folder_is_never_a_project() {
        let home = dirs::home_dir().unwrap();
        assert!(Sandbox::for_agent(&home, &[]).is_err());
        let dir = std::env::temp_dir();
        let bad = home.to_string_lossy().to_string();
        if let Ok(s) = Sandbox::for_agent(&dir, &[bad, "relative".into(), "~/assets".into()]) {
            assert_eq!(s.extra, [home.join("assets")]);
        }
    }

    #[test]
    fn secrets_are_recognised_by_their_name() {
        for name in ["STRIPE_SECRET_KEY", "NPM_TOKEN", "PGPASSWORD", "DATABASE_URL", "my_api_key", "SENTRY_DSN"] {
            assert!(is_secret_name(name), "{name}");
        }
        for name in ["PATH", "HOME", "LANG", "CARGO_HOME", "NODE_ENV", "TERM"] {
            assert!(!is_secret_name(name), "{name}");
        }
        let names = secret_env("# a note=1\nexport MY_SERVICE='x'\nPATH=/x\n");
        assert!(names.contains(&"MY_SERVICE".to_string()) && !names.contains(&"PATH".to_string()), "{names:?}");
    }

    #[test]
    fn git_folders_of_inner_projects_are_found_and_completed() {
        let dir = std::env::temp_dir().join(format!("vibe-core-tests-git-{}", std::process::id()));
        for d in [".git/hooks", "a/b/.git", "node_modules/x/.git", ".git/modules/lib"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        for f in [".git/modules/lib/HEAD", ".git/modules/lib/config"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        let mut found = Sandbox::protect_git(&dir);
        found.sort();
        assert_eq!(found, [dir.join(".git"), dir.join(".git/modules/lib"), dir.join("a/b/.git")]);
        assert!(dir.join("a/b/.git/hooks").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folders_with_logins_are_never_opened() {
        let home = dirs::home_dir().unwrap();
        for bad in [".ssh", ".vibeos", ".config/gh"] {
            assert!(refuse_extra(&home.join(bad), &home).is_some(), "{bad}");
        }
        assert!(refuse_extra(&home.join("assets"), &home).is_none());
        assert_eq!(refused_folders("~/assets, ~/.ssh,").len(), 1);
        #[cfg(unix)]
        {
            let link = std::env::temp_dir().join(format!("vibe-core-tests-link-{}", std::process::id()));
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&home, &link).unwrap();
            assert!(refuse_extra(&link, &home).is_some(), "a link to the home folder");
            let _ = std::fs::remove_file(&link);
        }
    }

    /// With the real `bwrap`, where there is one
    #[cfg(target_os = "linux")]
    #[test]
    fn a_command_of_the_agent_sees_only_its_project() {
        if !available() {
            assert!(std::env::var_os("VETRA_NEEDS_BWRAP").is_none(), "bubblewrap has to work here");
            eprintln!("skipped: no working bubblewrap here");
            return;
        }
        let project = std::env::temp_dir().join(format!("vibe-core-tests-box-{}", std::process::id()));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("file"), "inside").unwrap();
        let mut sandbox = Sandbox::for_agent(&project, &[]).unwrap();
        // As if it were in the environment of this program, which tests share
        sandbox.hidden_env.extend(secret_env("OPENAI_API_KEY=x"));
        let home = dirs::home_dir().unwrap();
        let script = format!("cat file; ls -A '{}'; echo \"key=$OPENAI_API_KEY\"; echo done > made", home.display());
        let argv = sandbox.wrap(&["bash", "-c", &script]);
        let out = Command::new(&argv[0]).args(&argv[1..]).env("OPENAI_API_KEY", "not-a-real-key").output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(said.starts_with("inside"), "{said} {}", String::from_utf8_lossy(&out.stderr));
        assert!(!said.contains(".bashrc") && !said.contains(".ssh"), "{said}");
        assert!(said.contains("key=\n"), "{said}");
        assert_eq!(std::fs::read_to_string(project.join("made")).unwrap(), "done\n");
        let _ = std::fs::remove_dir_all(&project);
    }
}
