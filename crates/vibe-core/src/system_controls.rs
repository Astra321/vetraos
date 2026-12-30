use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: String,
    pub security: String,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct BatteryInfo {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

#[derive(Debug, Clone)]
pub struct DisplayOutput {
    pub name: String,
    pub current_mode: String,
    pub scale: String,
    pub modes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SystemControlsState {
    pub volume_percent: u8,
    pub muted: bool,
    pub brightness_percent: u8,
    pub active_wifi: Option<String>,
    pub networks: Vec<WifiNetwork>,
    pub battery: Option<BatteryInfo>,
    pub power_profile: String,
    pub night_light: bool,
    pub dnd: bool,
    pub focus_remaining: Option<String>,
    pub now_playing: Option<NowPlaying>,
    pub firewall_active: bool,
    pub podman_ready: bool,
    pub tailscale_ready: bool,
}

impl Default for SystemControlsState {
    fn default() -> Self {
        Self {
            volume_percent: 75,
            muted: false,
            brightness_percent: 80,
            active_wifi: None,
            networks: Vec::new(),
            battery: None,
            power_profile: "balanced".into(),
            night_light: false,
            dnd: false,
            focus_remaining: None,
            now_playing: None,
            firewall_active: true,
            podman_ready: false,
            tailscale_ready: false,
        }
    }
}

/// Zero-overhead pure-Rust battery reader from `/sys/class/power_supply/BAT*`.
pub fn read_battery_status() -> Option<BatteryInfo> {
    let ps_dir = Path::new("/sys/class/power_supply");
    let entries = fs::read_dir(ps_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("BAT") {
            let cap_path = entry.path().join("capacity");
            let status_path = entry.path().join("status");
            if let Ok(cap_s) = fs::read_to_string(cap_path) {
                if let Ok(pct) = cap_s.trim().parse::<u8>() {
                    let status = fs::read_to_string(status_path).unwrap_or_default();
                    let charging = status.trim().eq_ignore_ascii_case("Charging")
                        || status.trim().eq_ignore_ascii_case("Full");
                    return Some(BatteryInfo {
                        percent: pct.min(100),
                        charging,
                    });
                }
            }
        }
    }
    None
}

/// Reads active Koda Focus Mode countdown (`MM:SS`) without spawning a subprocess.
pub fn read_focus_remaining() -> Option<String> {
    let raw = fs::read_to_string("/tmp/koda-focus.end").ok()?;
    let end_ts: u64 = raw.trim().parse().ok()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    if end_ts <= now {
        return None;
    }
    let rem = end_ts - now;
    Some(format!("{:02}:{:02}", rem / 60, rem % 60))
}

fn split_nmcli_escaped(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                cur.push(next);
            } else {
                cur.push('\\');
            }
        } else if c == ':' {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

fn is_live_process(exact_name: &str) -> bool {
    let Ok(out) = Command::new("pgrep").args(["-x", exact_name]).output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    for pid in String::from_utf8_lossy(&out.stdout).lines() {
        let p = pid.trim();
        if p.is_empty() {
            continue;
        }
        if let Ok(stat) = fs::read_to_string(format!("/proc/{p}/stat")) {
            if let Some(after_comm) = stat.rsplit_once(')').map(|x| x.1.trim_start()) {
                if !after_comm.starts_with('Z') {
                    return true;
                }
            }
        } else {
            return true;
        }
    }
    false
}

fn spawn_reaped(mut cmd: Command) {
    if let Ok(mut child) = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Queries live PipeWire volume, brightness, Wi-Fi (--rescan no), battery, power profile,
/// Night Light, DND, Focus Mode, Now Playing media, firewall, and container status.
pub fn read_system_controls() -> SystemControlsState {
    let mut state = SystemControlsState::default();

    // Volume via wpctl (with pactl fallback)
    if let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            state.muted = s.contains("MUTED");
            if let Some(num) = s.split_whitespace().nth(1).and_then(|v| v.parse::<f32>().ok()) {
                state.volume_percent = (num * 100.0).round().clamp(0.0, 150.0) as u8;
            }
        }
    }

    // Brightness via vetra-brightness (checking exit status before skipping brightnessctl fallback)
    let mut got_bright = false;
    if let Ok(out) = Command::new("/usr/local/bin/vetra-brightness")
        .arg("get")
        .output()
    {
        if out.status.success() {
            if let Ok(v) = String::from_utf8_lossy(&out.stdout).trim().parse::<u8>() {
                state.brightness_percent = v.clamp(5, 100);
                got_bright = true;
            }
        }
    }
    if !got_bright {
        if let Ok(out) = Command::new("brightnessctl").args(["-c", "backlight", "-m"]).output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                if let Some(pct) = s.split(',').nth(3) {
                    if let Ok(v) = pct.trim_end_matches('%').parse::<u8>() {
                        state.brightness_percent = v.clamp(5, 100);
                    }
                }
            }
        }
    }

    // Cached Wi-Fi list (<15ms, escape-aware, deduplicated by SSID keeping strongest/active!)
    if let Ok(out) = Command::new("nmcli")
        .args([
            "-t",
            "-f",
            "ACTIVE,SSID,SIGNAL,SECURITY",
            "dev",
            "wifi",
            "list",
            "--rescan",
            "no",
        ])
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout);
        let mut dedup: Vec<(u8, WifiNetwork)> = Vec::new();
        for line in s.lines() {
            let parts = split_nmcli_escaped(line);
            if parts.len() >= 3 && !parts[1].trim().is_empty() {
                let active = parts[0] == "yes";
                let ssid = parts[1].clone();
                let sig_num: u8 = parts[2].trim().parse().unwrap_or(0);
                let security = parts.get(3).cloned().unwrap_or_default();
                if active {
                    state.active_wifi = Some(ssid.clone());
                }
                if let Some(existing) = dedup.iter_mut().find(|(_, n)| n.ssid == ssid) {
                    if active || sig_num > existing.0 {
                        existing.0 = existing.0.max(sig_num);
                        existing.1.active = existing.1.active || active;
                        existing.1.signal = format!("{}%", existing.0);
                        if !security.is_empty() {
                            existing.1.security = security;
                        }
                    }
                } else {
                    dedup.push((
                        sig_num,
                        WifiNetwork {
                            ssid,
                            signal: format!("{sig_num}%"),
                            security,
                            active,
                        },
                    ));
                }
            }
        }
        dedup.sort_by(|a, b| b.1.active.cmp(&a.1.active).then_with(|| b.0.cmp(&a.0)));
        state.networks = dedup.into_iter().take(12).map(|(_, n)| n).collect();
    }

    // Battery
    state.battery = read_battery_status();

    // Power profile via powerprofilesctl
    if let Ok(out) = Command::new("powerprofilesctl").arg("get").output() {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            state.power_profile = p;
        }
    }

    // Night Light (wlsunset) — excludes zombie processes!
    state.night_light = is_live_process("wlsunset");

    // Do Not Disturb (makoctl)
    if let Ok(out) = Command::new("makoctl").arg("mode").output() {
        state.dnd = String::from_utf8_lossy(&out.stdout).contains("dnd");
    }

    // Focus Mode timer
    state.focus_remaining = read_focus_remaining();

    // Now Playing media (playerctl)
    state.now_playing = read_now_playing();

    // Real UFW firewall status
    state.firewall_active = fs::read_to_string("/etc/ufw/ufw.conf")
        .map(|c| c.lines().any(|l| l.trim() == "ENABLED=yes"))
        .unwrap_or(false)
        && Command::new("systemctl")
            .args(["is-active", "--quiet", "ufw"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

    // Containers & Tailscale availability
    state.podman_ready = Path::new("/usr/bin/podman").exists();
    state.tailscale_ready = Path::new("/usr/bin/tailscale").exists();

    state
}

pub fn read_now_playing() -> Option<NowPlaying> {
    let status_out = Command::new("playerctl").arg("status").output().ok()?;
    let status_s = String::from_utf8_lossy(&status_out.stdout).trim().to_string();
    if status_s != "Playing" && status_s != "Paused" {
        return None;
    }
    let meta = Command::new("playerctl")
        .args(["metadata", "--format", "{{title}}|||{{artist}}"])
        .output()
        .ok()?;
    let raw = String::from_utf8_lossy(&meta.stdout).trim().to_string();
    let (title, artist) = raw.split_once("|||").unwrap_or((raw.as_str(), ""));
    if title.trim().is_empty() {
        return None;
    }
    Some(NowPlaying {
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        playing: status_s == "Playing",
    })
}

pub fn media_action(action: &str) {
    let mut cmd = Command::new("playerctl");
    cmd.arg(action);
    spawn_reaped(cmd);
}

pub fn set_power_profile(profile: &str) {
    let _ = Command::new("powerprofilesctl")
        .args(["set", profile])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn toggle_night_light() {
    if is_live_process("wlsunset") {
        let _ = Command::new("pkill").args(["-x", "wlsunset"]).status();
    } else {
        let mut cmd = Command::new("wlsunset");
        cmd.args(["-T", "4200", "-t", "4000"]);
        spawn_reaped(cmd);
    }
}

pub fn toggle_dnd() {
    let _ = Command::new("makoctl")
        .args(["mode", "-t", "dnd"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn toggle_focus_mode() {
    let mut cmd = Command::new("/usr/local/bin/koda-focus");
    cmd.arg("toggle");
    spawn_reaped(cmd);
}

pub fn rescan_wifi() {
    let _ = Command::new("nmcli")
        .args(["dev", "wifi", "rescan"])
        .status();
}

pub fn set_volume(percent: u8) {
    let clamped = percent.min(150);
    if clamped > 0 {
        let _ = Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
            .status();
    }
    let val = format!("{clamped}%");
    let ok = Command::new("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &val])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = Command::new("pactl")
            .args(["set-sink-volume", "@DEFAULT_SINK@", &val])
            .status();
    }
}

pub fn set_brightness(percent: u8) {
    let val = percent.clamp(5, 100).to_string();
    let ok = Command::new("/usr/local/bin/vetra-brightness")
        .args(["set", &val])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = Command::new("brightnessctl")
            .args(["-c", "backlight", "set", &format!("{val}%")])
            .status();
    }
}

pub fn adjust_volume(delta_percent: i8) {
    if delta_percent > 0 {
        let _ = Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
            .status();
    }
    let arg = if delta_percent >= 0 {
        format!("{}%+", delta_percent)
    } else {
        format!("{}%-", delta_percent.unsigned_abs())
    };
    let _ = Command::new("wpctl")
        .args(["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", &arg])
        .status();
}

pub fn toggle_mute() {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .status();
}

pub fn adjust_brightness(delta_percent: i8) {
    let (dir, step) = if delta_percent >= 0 {
        ("up", delta_percent.to_string())
    } else {
        ("down", delta_percent.unsigned_abs().to_string())
    };
    let ok = Command::new("/usr/local/bin/vetra-brightness")
        .args([dir, &step])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let bc_arg = if delta_percent >= 0 {
            format!("{step}%+")
        } else {
            format!("{step}%-")
        };
        let _ = Command::new("brightnessctl")
            .args(["-c", "backlight", "set", &bc_arg])
            .status();
    }
}

fn find_saved_wifi_uuid(ssid: &str) -> Option<String> {
    let out = Command::new("nmcli")
        .args(["-t", "-f", "UUID,TYPE,NAME", "connection", "show"])
        .output()
        .ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut name_fallback: Option<String> = None;
    for line in txt.lines() {
        let parts = split_nmcli_escaped(line);
        if parts.len() >= 3 && parts[1].contains("wireless") {
            let uuid = &parts[0];
            let name = &parts[2];
            if let Ok(so) = Command::new("nmcli")
                .args(["-g", "802-11-wireless.ssid", "connection", "show", "uuid", uuid])
                .output()
            {
                if String::from_utf8_lossy(&so.stdout).trim() == ssid {
                    return Some(uuid.clone());
                }
            }
            if name == ssid {
                name_fallback = Some(uuid.clone());
            }
        }
    }
    name_fallback
}

pub fn has_saved_wifi_profile(ssid: &str) -> bool {
    find_saved_wifi_uuid(ssid).is_some()
}

pub fn connect_wifi(ssid: &str) -> Result<(), String> {
    connect_wifi_with_password(ssid, None)
}

pub fn connect_wifi_with_password(ssid: &str, password: Option<&str>) -> Result<(), String> {
    let has_new_pw = password.map(|p| !p.is_empty()).unwrap_or(false);
    let existing_uuid = find_saved_wifi_uuid(ssid);

    // 1. Saved profile with no new password -> bring it up by UUID immediately
    if !has_new_pw {
        if let Some(ref uuid) = existing_uuid {
            let up = Command::new("nmcli")
                .args(["connection", "up", "uuid", uuid])
                .output()
                .map_err(|e| e.to_string())?;
            if up.status.success() {
                let _ = Command::new("nmcli")
                    .args([
                        "connection",
                        "modify",
                        "uuid",
                        uuid,
                        "connection.autoconnect",
                        "yes",
                        "connection.autoconnect-priority",
                        "10",
                    ])
                    .status();
                return Ok(());
            }
            let err = String::from_utf8_lossy(&up.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("Saved profile for {ssid} failed — enter password to reconnect.")
            } else {
                err
            });
        }
    }

    // 2. If updating password on an existing profile, update in-place WITHOUT deleting working profile first!
    if has_new_pw {
        if let (Some(ref uuid), Some(pw)) = (&existing_uuid, password) {
            let mod_ok = Command::new("nmcli")
                .args([
                    "connection",
                    "modify",
                    "uuid",
                    uuid,
                    "wifi-sec.key-mgmt",
                    "wpa-psk",
                    "wifi-sec.psk-flags",
                    "0",
                    "wifi-sec.psk",
                    pw,
                    "connection.autoconnect",
                    "yes",
                    "connection.autoconnect-priority",
                    "10",
                    "connection.permissions",
                    "",
                ])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if mod_ok {
                let up = Command::new("nmcli")
                    .args(["connection", "up", "uuid", uuid])
                    .output()
                    .map_err(|e| e.to_string())?;
                if up.status.success() {
                    return Ok(());
                }
            }
        }
    }

    // 3. Fresh connection via nmcli dev wifi connect
    let mut cmd = Command::new("nmcli");
    cmd.args(["dev", "wifi", "connect", ssid, "name", ssid]);
    if let Some(pw) = password {
        if !pw.is_empty() {
            cmd.args(["password", pw]);
        }
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        // Persist system-wide (psk-flags=0, autoconnect=yes, all users) on the resolved UUID
        if let Some(uuid) = find_saved_wifi_uuid(ssid) {
            let mut mod_args = vec![
                "connection",
                "modify",
                "uuid",
                &uuid,
                "connection.autoconnect",
                "yes",
                "connection.autoconnect-priority",
                "10",
                "connection.permissions",
                "",
            ];
            if let Some(pw) = password {
                if !pw.is_empty() {
                    mod_args.extend_from_slice(&["wifi-sec.psk-flags", "0", "wifi-sec.psk", pw]);
                }
            }
            if let Ok(st) = Command::new("nmcli").args(&mod_args).status() {
                if !st.success() {
                    crate::diagnostics::log_error("wifi", "NMCLI_PERSIST_FAIL", "Failed persisting Wi-Fi autoconnect", ssid);
                }
            }
        }
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if err.is_empty() {
            format!("Password required or failed for {ssid}")
        } else {
            err
        };
        crate::diagnostics::log_error("wifi", "WIFI_CONNECT_FAIL", &msg, ssid);
        Err(msg)
    }
}

/// Lists connected Wayland displays via `wlr-randr` (e.g. eDP-1 144Hz + HDMI-A-1).
pub fn list_displays() -> Vec<DisplayOutput> {
    let Ok(out) = Command::new("wlr-randr").output() else {
        return Vec::new();
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut displays: Vec<DisplayOutput> = Vec::new();
    let mut current: Option<DisplayOutput> = None;

    for line in txt.lines() {
        if !line.starts_with(' ') && !line.trim().is_empty() {
            if let Some(d) = current.take() {
                displays.push(d);
            }
            let name = line.split_whitespace().next().unwrap_or("").to_string();
            current = Some(DisplayOutput {
                name,
                current_mode: "Auto".into(),
                scale: "1.0".into(),
                modes: Vec::new(),
            });
        } else if let Some(d) = current.as_mut() {
            let trimmed = line.trim();
            if trimmed.starts_with("Scale:") {
                d.scale = trimmed.trim_start_matches("Scale:").trim().to_string();
            } else if trimmed.contains("px,") && trimmed.contains("Hz") {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 3 {
                    let mode_str = format!("{}@{}", parts[0], parts[2].trim_end_matches(','));
                    if trimmed.contains("(current)") {
                        d.current_mode = mode_str.clone();
                    }
                    if !d.modes.contains(&mode_str) && d.modes.len() < 8 {
                        d.modes.push(mode_str);
                    }
                }
            }
        }
    }
    if let Some(d) = current {
        displays.push(d);
    }
    displays
}

pub fn set_display_mode(output: &str, mode: &str) {
    let _ = Command::new("wlr-randr")
        .args(["--output", output, "--mode", mode])
        .status();
}

pub fn set_display_scale(output: &str, scale: &str) {
    let _ = Command::new("wlr-randr")
        .args(["--output", output, "--scale", scale])
        .status();
}

/// Instant project/file search via `fd` (or `fdfind`) for Spotlight 2.0 (`/ <query>`).
pub fn search_user_files(query: &str) -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/vibe"));
    let bin = if Path::new("/usr/bin/fdfind").exists() {
        "fdfind"
    } else {
        "fd"
    };
    let mut results = Vec::new();
    for sub in ["Projects", "Documents", "Downloads", "Desktop"] {
        let dir = home.join(sub);
        if !dir.exists() {
            continue;
        }
        if let Ok(out) = Command::new(bin)
            .args(["--max-depth", "4", "--max-results", "6", "--", query])
            .arg(&dir)
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if !line.trim().is_empty() {
                    results.push(PathBuf::from(line.trim()));
                }
            }
        }
    }
    results.truncate(12);
    results
}

fn ollama_http_get_json(path: &str) -> Option<serde_json::Value> {
    let addr: SocketAddr = "127.0.0.1:11434".parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(600)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let body = crate::ai_monitor::decode_http_bytes(&buf)?;
    let start = body.find('{')?;
    let end = body.rfind('}')?;
    if start > end {
        return None;
    }
    serde_json::from_str(&body[start..=end]).ok()
}

fn ensure_ollama_online() -> bool {
    let addr: SocketAddr = "127.0.0.1:11434".parse().unwrap();
    if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
        return true;
    }
    // Try waking up the Ollama service or spawning a user instance
    let _ = Command::new("systemctl").args(["start", "ollama"]).status();
    if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
        return true;
    }
    let _ = Command::new("ollama")
        .arg("serve")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(300));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok() {
            return true;
        }
    }
    false
}

fn pick_best_ollama_model() -> Option<String> {
    // 1. Prefer whatever model is already hot in VRAM (/api/ps)
    if let Some(ps) = ollama_http_get_json("/api/ps") {
        if let Some(name) = ps
            .get("models")
            .and_then(|m| m.as_array())
            .and_then(|arr| arr.first())
            .and_then(|item| item.get("name"))
            .and_then(|n| n.as_str())
        {
            return Some(name.to_string());
        }
    }
    // 2. Otherwise inspect installed models (/api/tags), preferring qwen / coder
    let tags = ollama_http_get_json("/api/tags")?;
    let models: Vec<String> = tags
        .get("models")
        .and_then(|m| m.as_array())?
        .iter()
        .filter_map(|item| item.get("name").and_then(|n| n.as_str()).map(String::from))
        .collect();
    if models.is_empty() {
        return None;
    }
    models
        .iter()
        .find(|m| m.to_ascii_lowercase().contains("qwen"))
        .or_else(|| models.iter().find(|m| m.to_ascii_lowercase().contains("coder")))
        .or_else(|| models.first())
        .cloned()
}

/// Inline Spotlight 2.0 `? <question>` query against local Ollama (fast, offline, zero-dependency).
pub fn quick_ai_ask(question: &str) -> String {
    quick_ai_ask_with_model(None, question)
}

/// Ask a specific (or auto-detected) local Ollama model cleanly, handling chunked HTTP and cold GPU loads.
pub fn quick_ai_ask_with_model(preferred_model: Option<&str>, question: &str) -> String {
    if !ensure_ollama_online() {
        return "Ollama service is offline — run 'ollama serve' or reboot to start Ollama.".into();
    }

    let model = match preferred_model.filter(|m| !m.trim().is_empty()) {
        Some(m) => m.to_string(),
        None => match pick_best_ollama_model() {
            Some(m) => m,
            None => {
                return "No local Ollama models found — click 'Pull Qwen 1.5B' or 'Pull Qwen 3B' in AI Radar."
                    .into();
            }
        },
    };

    let addr: SocketAddr = "127.0.0.1:11434".parse().unwrap();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
        return "Could not connect to local Ollama on 127.0.0.1:11434.".into();
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(90)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let payload = serde_json::json!({
        "model": model,
        "prompt": question,
        "stream": false,
        "options": {
            "num_ctx": 4096
        }
    });
    let body = payload.to_string();
    let req = format!(
        "POST /api/generate HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return "Failed to send request to local Ollama.".into();
    }
    let mut resp = Vec::new();
    let _ = stream.read_to_end(&mut resp);
    if let Some(decoded) = crate::ai_monitor::decode_http_bytes(&resp) {
        if let (Some(start), Some(end)) = (decoded.find('{'), decoded.rfind('}')) {
            if start <= end {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&decoded[start..=end]) {
                if let Some(ans) = val.get("response").and_then(|v| v.as_str()) {
                    let trimmed = ans.trim();
                    if !trimmed.is_empty() {
                        return trimmed.to_string();
                    }
                }
                if let Some(thinking) = val.get("thinking").and_then(|v| v.as_str()) {
                    let trimmed = thinking.trim();
                    if !trimmed.is_empty() {
                        return trimmed.to_string();
                    }
                }
                if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
                    return format!("Ollama ({model}): {err}");
                }
                }
            }
        }
    }
    format!("Ollama ({model}) did not return a response (timed out or model crashed — run 'vetra-ollama-chat' for live logs).")
}
