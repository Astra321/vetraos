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

/// Queries live PipeWire volume, brightness, Wi-Fi (--rescan no), battery, power profile,
/// Night Light, DND, Focus Mode, Now Playing media, firewall, and container status.
pub fn read_system_controls() -> SystemControlsState {
    let mut state = SystemControlsState::default();

    // Volume via wpctl
    if let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout);
        state.muted = s.contains("MUTED");
        if let Some(num) = s.split_whitespace().nth(1).and_then(|v| v.parse::<f32>().ok()) {
            state.volume_percent = (num * 100.0).round().clamp(0.0, 150.0) as u8;
        }
    }

    // Brightness via vetra-brightness (ASUS TUF A15 amdgpu_bl* aware)
    if let Ok(out) = Command::new("/usr/local/bin/vetra-brightness")
        .arg("get")
        .output()
    {
        if let Ok(v) = String::from_utf8_lossy(&out.stdout).trim().parse::<u8>() {
            state.brightness_percent = v.clamp(5, 100);
        }
    } else if let Ok(out) = Command::new("brightnessctl").args(["-c", "backlight", "-m"]).output() {
        let s = String::from_utf8_lossy(&out.stdout);
        if let Some(pct) = s.split(',').nth(3) {
            if let Ok(v) = pct.trim_end_matches('%').parse::<u8>() {
                state.brightness_percent = v;
            }
        }
    }

    // Cached Wi-Fi list (<15ms, never blocks!)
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
        for line in s.lines().take(10) {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 3 && !parts[1].is_empty() {
                let active = parts[0] == "yes";
                if active {
                    state.active_wifi = Some(parts[1].to_string());
                }
                let security = parts.get(3).copied().unwrap_or("").to_string();
                state.networks.push(WifiNetwork {
                    ssid: parts[1].to_string(),
                    signal: format!("{}%", parts[2]),
                    security,
                    active,
                });
            }
        }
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

    // Night Light (wlsunset)
    state.night_light = Command::new("pgrep")
        .args(["-x", "wlsunset"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    // Do Not Disturb (makoctl)
    if let Ok(out) = Command::new("makoctl").arg("mode").output() {
        state.dnd = String::from_utf8_lossy(&out.stdout).contains("dnd");
    }

    // Focus Mode timer
    state.focus_remaining = read_focus_remaining();

    // Now Playing media (playerctl)
    state.now_playing = read_now_playing();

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
    let _ = Command::new("playerctl")
        .arg(action)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn set_power_profile(profile: &str) {
    let _ = Command::new("powerprofilesctl")
        .args(["set", profile])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn toggle_night_light() {
    let running = Command::new("pgrep")
        .args(["-x", "wlsunset"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if running {
        let _ = Command::new("pkill").args(["-x", "wlsunset"]).status();
    } else {
        let _ = Command::new("wlsunset")
            .args(["-T", "4200", "-t", "4000"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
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
    let _ = Command::new("/usr/local/bin/koda-focus")
        .arg("toggle")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn rescan_wifi() {
    let _ = Command::new("nmcli")
        .args(["dev", "wifi", "rescan"])
        .status();
}

pub fn set_volume(percent: u8) {
    let val = format!("{}%", percent.min(150));
    let _ = Command::new("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &val])
        .status();
}

pub fn set_brightness(percent: u8) {
    let val = percent.clamp(5, 100).to_string();
    let _ = Command::new("/usr/local/bin/vetra-brightness")
        .args(["set", &val])
        .status();
}

pub fn adjust_volume(delta_percent: i8) {
    let arg = if delta_percent >= 0 {
        format!("{}%+", delta_percent)
    } else {
        format!("{}%-", delta_percent.unsigned_abs())
    };
    let _ = Command::new("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &arg])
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
    let _ = Command::new("/usr/local/bin/vetra-brightness")
        .args([dir, &step])
        .status();
}

pub fn has_saved_wifi_profile(ssid: &str) -> bool {
    let Ok(out) = Command::new("nmcli")
        .args(["-t", "-f", "NAME", "connection", "show"])
        .output()
    else {
        return false;
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    txt.lines().any(|line| line.trim() == ssid)
}

pub fn connect_wifi(ssid: &str) -> Result<(), String> {
    connect_wifi_with_password(ssid, None)
}

pub fn connect_wifi_with_password(ssid: &str, password: Option<&str>) -> Result<(), String> {
    // 1. If no new password was provided and a saved NetworkManager profile exists, bring it up immediately
    let has_new_pw = password.map(|p| !p.is_empty()).unwrap_or(false);
    if !has_new_pw && has_saved_wifi_profile(ssid) {
        let up = Command::new("nmcli")
            .args(["connection", "up", ssid])
            .output()
            .map_err(|e| e.to_string())?;
        if up.status.success() {
            let _ = Command::new("nmcli")
                .args([
                    "connection",
                    "modify",
                    ssid,
                    "connection.autoconnect",
                    "yes",
                    "connection.autoconnect-priority",
                    "10",
                ])
                .status();
            return Ok(());
        }
    }

    // 2. Fresh connection (or updated password): remove stale profile if password changed so nmcli saves cleanly
    if has_new_pw && has_saved_wifi_profile(ssid) {
        let _ = Command::new("nmcli")
            .args(["connection", "delete", ssid])
            .status();
    }

    let mut cmd = Command::new("nmcli");
    cmd.args(["dev", "wifi", "connect", ssid]);
    if let Some(pw) = password {
        if !pw.is_empty() {
            cmd.args(["password", pw]);
        }
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        // 3. Persist system-wide (psk-flags=0, autoconnect=yes, all users) so Wi-Fi auto-connects on every boot!
        let mut mod_args = vec![
            "connection",
            "modify",
            ssid,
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
        let _ = Command::new("nmcli").args(&mod_args).status();
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("Password required or failed for {ssid}")
        } else {
            err
        })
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
            .args(["--max-depth", "4", "--max-results", "6", query])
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

fn decode_http_body(raw: &str) -> Option<String> {
    let (headers, body) = raw.split_once("\r\n\r\n")?;
    let is_chunked = headers
        .lines()
        .any(|l| l.to_ascii_lowercase().contains("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    if !is_chunked {
        return Some(body.to_string());
    }
    let mut out = String::new();
    let mut rest = body;
    while !rest.is_empty() {
        let Some((size_line, after_size)) = rest.split_once("\r\n") else {
            break;
        };
        let hex_str = size_line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(hex_str, 16) else {
            break;
        };
        if chunk_len == 0 {
            break;
        }
        if after_size.len() < chunk_len {
            out.push_str(after_size);
            break;
        }
        out.push_str(&after_size[..chunk_len]);
        rest = after_size[chunk_len..].strip_prefix("\r\n").unwrap_or(&after_size[chunk_len..]);
    }
    if out.is_empty() {
        Some(body.to_string())
    } else {
        Some(out)
    }
}

fn ollama_http_get_json(path: &str) -> Option<serde_json::Value> {
    let addr: SocketAddr = "127.0.0.1:11434".parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(600)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = String::new();
    let _ = stream.read_to_string(&mut buf);
    let body = decode_http_body(&buf)?;
    let start = body.find('{')?;
    let end = body.rfind('}')?;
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
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    if let Some(decoded) = decode_http_body(&resp) {
        if let (Some(start), Some(end)) = (decoded.find('{'), decoded.rfind('}')) {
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
    format!("Ollama ({model}) did not return a response (timed out or model crashed — run 'vetra-ollama-chat' for live logs).")
}
