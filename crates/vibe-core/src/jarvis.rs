use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::diagnostics::log_error;
use crate::vibe_home;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JarvisConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_voice")]
    pub voice: String,
    #[serde(default = "default_rate")]
    pub rate: String,
    #[serde(default = "default_pitch")]
    pub pitch: String,
    #[serde(default = "default_true")]
    pub auto_speak: bool,
    #[serde(default = "default_true")]
    pub chimes: bool,
    #[serde(default = "default_whisper")]
    pub whisper_model: String,
    #[serde(default = "default_wake")]
    pub wake_word: String,
}

fn default_true() -> bool {
    true
}
fn default_voice() -> String {
    "en-GB-RyanNeural".into()
}
fn default_rate() -> String {
    "+6%".into()
}
fn default_pitch() -> String {
    "+0Hz".into()
}
fn default_whisper() -> String {
    "base".into()
}
fn default_wake() -> String {
    "jarvis".into()
}

impl Default for JarvisConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            voice: default_voice(),
            rate: default_rate(),
            pitch: default_pitch(),
            auto_speak: true,
            chimes: true,
            whisper_model: default_whisper(),
            wake_word: default_wake(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MicStatus {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub volume: u32,
    #[serde(default)]
    pub recorder: String,
    #[serde(default)]
    pub detail: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListenResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub duration_ms: u64,
}

pub const VOICE_PRESETS: &[(&str, &str)] = &[
    ("en-GB-RyanNeural", "Jarvis British (Ryan)"),
    ("en-US-AndrewMultilingualNeural", "Natural EN/AR (Andrew)"),
    ("en-US-BrianMultilingualNeural", "Studio Deep (Brian)"),
    ("en-US-AvaMultilingualNeural", "Warm Neural (Ava)"),
    ("ar-EG-ShakirNeural", "Egyptian Arabic (Shakir)"),
    ("ar-EG-SalmaNeural", "Egyptian Arabic (Salma)"),
];

pub fn jarvis_config_path() -> PathBuf {
    let dir = vibe_home();
    let _ = fs::create_dir_all(&dir);
    dir.join("jarvis.json")
}

pub fn load_jarvis_config() -> JarvisConfig {
    fs::read_to_string(jarvis_config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_jarvis_config(cfg: &JarvisConfig) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(jarvis_config_path(), raw).map_err(|e| e.to_string())
}

fn jarvis_bin() -> String {
    if PathBuf::from("/usr/local/bin/vetra-jarvis").exists() {
        return "/usr/local/bin/vetra-jarvis".into();
    }
    let home_cand = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("/home/vibe"))
        .join("Projects/VetraOS/os/mkosi.extra/usr/local/bin/vetra-jarvis");
    if home_cand.exists() {
        return home_cand.to_string_lossy().to_string();
    }
    "vetra-jarvis".into()
}

pub fn check_microphone() -> MicStatus {
    let out = Command::new(jarvis_bin()).arg("--check-mic").output();
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            serde_json::from_str::<MicStatus>(stdout.trim()).unwrap_or_else(|_| MicStatus {
                detail: "Jarvis engine not initialized yet — run setup-jarvis.sh".into(),
                ..Default::default()
            })
        }
        Err(_) => MicStatus {
            detail: "Run setup-jarvis.sh to enable PipeWire Mic + EdgeTTS".into(),
            ..Default::default()
        },
    }
}

pub fn fix_microphone() -> MicStatus {
    let out = Command::new(jarvis_bin()).arg("--fix-mic").output();
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            serde_json::from_str::<MicStatus>(stdout.trim()).unwrap_or_else(|_| MicStatus {
                detail: "Could not adjust PipeWire mic (check wpctl/pactl).".into(),
                ..Default::default()
            })
        }
        Err(e) => MicStatus {
            detail: format!("vetra-jarvis missing ({e}) — run setup-jarvis.sh"),
            ..Default::default()
        },
    }
}

pub fn listen_once() -> ListenResult {
    let out = Command::new(jarvis_bin()).arg("--listen").output();
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let parsed = serde_json::from_str::<ListenResult>(stdout.trim()).unwrap_or_else(|_| ListenResult {
                ok: false,
                text: String::new(),
                error: {
                    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    if err.is_empty() {
                        "Voice capture returned no transcript (run setup-jarvis.sh first).".into()
                    } else {
                        err
                    }
                },
                duration_ms: 0,
            });
            if !parsed.ok && !parsed.error.is_empty() {
                log_error("jarvis-voice", "LISTEN_FAIL", &parsed.error, "");
            }
            parsed
        }
        Err(e) => {
            let msg = format!("vetra-jarvis unavailable ({e}) — run setup-jarvis.sh");
            log_error("jarvis-voice", "JARVIS_BIN_ERR", &msg, "");
            ListenResult {
                ok: false,
                text: String::new(),
                error: msg,
                duration_ms: 0,
            }
        }
    }
}

pub fn speak_async(text: &str, voice: &str, rate: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let _ = Command::new(jarvis_bin())
        .args(["--speak", trimmed, "--voice", voice, "--rate", rate])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn stop_speaking() {
    let _ = Command::new(jarvis_bin())
        .arg("--stop-speech")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JarvisLiveState {
    #[serde(default)]
    pub mode: String, // "idle" | "listening" | "thinking" | "building" | "speaking"
    #[serde(default)]
    pub level: f32, // 0.0..1.0 real-time mic/speech energy
    #[serde(default)]
    pub heard: String,
    #[serde(default)]
    pub reply: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub active_tool: String,
    #[serde(default)]
    pub memories: Vec<String>,
}

pub const JARVIS_STATE_FILE: &str = "/tmp/vetra-jarvis-state.json";

pub fn read_jarvis_live_state() -> JarvisLiveState {
    fs::read_to_string(JARVIS_STATE_FILE)
        .ok()
        .and_then(|s| serde_json::from_str::<JarvisLiveState>(&s).ok())
        .unwrap_or_default()
}

pub fn write_jarvis_live_state(state: &JarvisLiveState) {
    if let Ok(raw) = serde_json::to_string(state) {
        let _ = fs::write(JARVIS_STATE_FILE, raw);
    }
}

pub fn launch_jarvis_hud(hands_free: bool) {
    let bin = if PathBuf::from("/usr/local/bin/vetra-jarvis-hud").exists() {
        "/usr/local/bin/vetra-jarvis-hud"
    } else {
        "vetra-jarvis-hud"
    };
    let mut cmd = Command::new(bin);
    if hands_free {
        cmd.arg("--hands-free");
    }
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn launch_jarvis_terminal(workspace: &str, hands_free: bool) {
    let mut cmd = Command::new("alacritty");
    cmd.args([
        "--title",
        "Vetra J.A.R.V.I.S. · Neural Voice Assistant",
        "-e",
        &jarvis_bin(),
        "--workspace",
        workspace,
    ]);
    if hands_free {
        cmd.arg("--hands-free");
    } else {
        cmd.arg("--interactive");
    }
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
