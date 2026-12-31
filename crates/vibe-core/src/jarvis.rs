use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::diagnostics::{log_error, log_warn};
use crate::harness::write_secret_file;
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
    /// Settings only the Python engine knows (`mic_device`, `silence_sec`, ...). Kept so that
    /// saving from the Settings window does not erase them.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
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
/// "auto": the more accurate speech model once it is on this computer, "base" until then.
fn default_whisper() -> String {
    "auto".into()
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
            extra: serde_json::Map::new(),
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
    ("en-GB-RyanNeural", "Ryan, British"),
    ("en-US-AndrewMultilingualNeural", "Andrew, English and Arabic"),
    ("en-US-BrianMultilingualNeural", "Brian, deep"),
    ("en-US-AvaMultilingualNeural", "Ava, warm"),
    ("ar-EG-ShakirNeural", "Shakir, Egyptian Arabic"),
    ("ar-EG-SalmaNeural", "Salma, Egyptian Arabic"),
];

pub fn jarvis_config_path() -> PathBuf {
    let dir = vibe_home();
    let _ = fs::create_dir_all(&dir);
    dir.join("jarvis.json")
}

/// What people can say they speak, and the name shown for it.
pub const SPOKEN_LANGUAGES: [(&str, &str); 5] =
    [("auto", "As the system"), ("en", "English"), ("ar", "Arabic"), ("en,ar", "English + Arabic"), ("any", "Any language")];

impl JarvisConfig {
    pub fn language(&self) -> &str {
        self.extra.get("language").and_then(|v| v.as_str()).unwrap_or("auto")
    }

    pub fn set_language(&mut self, language: &str) {
        self.extra.insert("language".into(), language.into());
    }

    /// What Jarvis calls the person, such as "sir", "ma'am" or a name. Empty: nothing.
    pub fn address(&self) -> &str {
        self.extra.get("address").and_then(|v| v.as_str()).unwrap_or("")
    }

    pub fn set_address(&mut self, address: &str) {
        self.extra.insert("address".into(), address.trim().into());
    }

    /// Which model talks: "auto" (a small, quick one), "same" as for work, or the name of a local one.
    pub fn talk_model(&self) -> &str {
        self.extra.get("talk_model").and_then(|v| v.as_str()).unwrap_or("auto")
    }

    pub fn set_talk_model(&mut self, model: &str) {
        self.extra.insert("talk_model".into(), model.into());
    }

    /// The city for the weather. Empty until the person says it.
    pub fn city(&self) -> &str {
        self.extra.get("city").and_then(|v| v.as_str()).unwrap_or("").trim()
    }

    pub fn set_city(&mut self, city: &str) {
        self.extra.insert("city".into(), city.trim().into());
    }
}

/// The more accurate speech model makes about a quarter of the mistakes in a room with echo.
pub fn has_better_hearing() -> bool {
    let cache = std::env::var_os("HF_HOME").map(PathBuf::from).or_else(|| Some(dirs::cache_dir()?.join("huggingface")));
    let versions = cache.map(|c| c.join("hub/models--Systran--faster-whisper-small/snapshots"));
    versions
        .and_then(|d| fs::read_dir(d).ok())
        .is_some_and(|mut found| found.any(|v| v.is_ok_and(|v| v.path().join("model.bin").exists())))
}

/// Downloads it, about 490 MB. A broken download goes on where it stopped.
pub fn get_better_hearing() -> Result<(), String> {
    let out = Command::new(jarvis_bin()).arg("--get-speech-model").output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no internet connection?").to_string())
}

pub fn load_jarvis_config() -> JarvisConfig {
    fs::read_to_string(jarvis_config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Changes one thing in the settings as they are on disk now. The Jarvis window, AI Studio and the terminal
/// all write this file, and saving a copy from earlier would undo what another of them changed.
pub fn change_jarvis_config(change: impl FnOnce(&mut JarvisConfig)) -> (JarvisConfig, Result<(), String>) {
    let mut cfg = load_jarvis_config();
    change(&mut cfg);
    let saved = save_jarvis_config(&cfg);
    (cfg, saved)
}

pub fn save_jarvis_config(cfg: &JarvisConfig) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    write_secret_file(&jarvis_config_path(), &raw)
}

pub(crate) fn jarvis_bin() -> String {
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

fn parse_last_json<T: serde::de::DeserializeOwned>(stdout: &str) -> Option<T> {
    if let Ok(v) = serde_json::from_str::<T>(stdout.trim()) {
        return Some(v);
    }
    for line in stdout.lines().rev() {
        let t = line.trim();
        if t.starts_with('{') && t.ends_with('}') {
            if let Ok(v) = serde_json::from_str::<T>(t) {
                return Some(v);
            }
        }
    }
    None
}

fn reap_spawn(mut cmd: Command) {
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

pub fn check_microphone() -> MicStatus {
    let bin = jarvis_bin();
    let out = Command::new("timeout")
        .args(["12s", &bin, "--check-mic"])
        .output()
        .or_else(|_| Command::new(&bin).arg("--check-mic").output());
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            parse_last_json::<MicStatus>(&stdout).unwrap_or_else(|| MicStatus {
                detail: "Jarvis is not set up yet. Run setup-jarvis.sh in a terminal.".into(),
                ..Default::default()
            })
        }
        Err(_) => MicStatus {
            detail: "Jarvis is not set up yet. Run setup-jarvis.sh in a terminal.".into(),
            ..Default::default()
        },
    }
}

pub fn fix_microphone() -> MicStatus {
    let status = fix_microphone_once();
    crate::voice::microphone_changed();
    status
}

fn fix_microphone_once() -> MicStatus {
    let bin = jarvis_bin();
    let out = Command::new("timeout")
        .args(["15s", &bin, "--fix-mic"])
        .output()
        .or_else(|_| Command::new(&bin).arg("--fix-mic").output());
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            parse_last_json::<MicStatus>(&stdout).unwrap_or_else(|| MicStatus {
                detail: "The microphone could not be changed.".into(),
                ..Default::default()
            })
        }
        Err(e) => MicStatus {
            detail: format!("Jarvis did not start ({e}). Run setup-jarvis.sh in a terminal."),
            ..Default::default()
        },
    }
}

/// In hands-free mode the microphone hears everyone in the room. Returns what was said to Jarvis,
/// without the name, or `None` when nobody spoke to it. The result is empty for the name alone.
pub fn spoken_to_jarvis(heard: &str, wake_word: &str) -> Option<String> {
    let wake = wake_word.trim().to_lowercase();
    let names = [if wake.is_empty() { "jarvis" } else { wake.as_str() }, "جارفيس", "جارفس", "جارڤيس"];
    let words: Vec<&str> = heard.split_whitespace().collect();
    let plain = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    // The name may be written with a comma or "يا" stuck to it, and may consist of several words
    let at = (0..words.len()).find_map(|i| {
        names.iter().find_map(|name| {
            let n = name.split_whitespace().count();
            let said: Vec<String> = words.get(i..i + n)?.iter().map(|w| plain(w)).collect();
            let said = said.join(" ");
            (said == *name || said.strip_prefix("يا") == Some(name)).then_some((i, n))
        })
    });
    let (i, n) = at?;
    let after = words[i + n..].join(" ");
    let before = words[..i].join(" ");
    // "What time is it, Jarvis?" has the request in front of the name
    let before_is_call = matches!(plain(&before).as_str(), "" | "hey" | "ok" | "okay" | "hi" | "hello" | "يا" | "مرحبا");
    Some(match (before_is_call, after.is_empty()) {
        (true, _) => after,
        (false, true) => before,
        (false, false) => format!("{before} {after}"),
    })
}

pub fn listen_once() -> ListenResult {
    listen(&["--listen"])
}

/// For hands-free mode, which starts recording again and again while it waits for its name.
pub fn listen_quietly() -> ListenResult {
    listen(&["--listen", "--no-chime"])
}

fn listen(args: &[&str]) -> ListenResult {
    if let Some(heard) = crate::voice::listen(args.contains(&"--no-chime")) {
        return heard;
    }
    let bin = jarvis_bin();
    let out = Command::new("timeout")
        // Recording alone may take 30 s; transcription on a slow CPU comes on top
        .args(["-k", "3s", "90s", &bin])
        .args(args)
        .output()
        .or_else(|_| Command::new(&bin).args(args).output());
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let parsed = parse_last_json::<ListenResult>(&stdout).unwrap_or_else(|| ListenResult {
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
                // Silence is normal use, not a fault worth reporting
                log_warn("jarvis-voice", "LISTEN_FAIL", &parsed.error, "");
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

/// Says a text and waits until it was heard.
pub fn speak_blocking(text: &str, voice: &str, rate: &str) -> Result<(), String> {
    crate::voice::speak(text, voice, rate)
}

/// The same with a program of its own, for when no voice engine is running
pub(crate) fn speak_once(text: &str, voice: &str, rate: &str) -> Result<(), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let bin = jarvis_bin();
    let speak_arg = format!("--speak={trimmed}");
    let voice_arg = format!("--voice={voice}");
    let rate_arg = format!("--rate={rate}");
    let status = Command::new("timeout")
        .args(["-k", "3s", "90s", &bin, &speak_arg, &voice_arg, &rate_arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .or_else(|_| {
            Command::new(&bin)
                .args([&speak_arg, &voice_arg, &rate_arg])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
        })
        .map_err(|e| format!("TTS launch failed: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("TTS exited with code {:?}", status.code()))
    }
}

pub fn speak_async(text: &str, voice: &str, rate: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut cmd = Command::new(jarvis_bin());
    cmd.args([
        format!("--speak={trimmed}"),
        format!("--voice={voice}"),
        format!("--rate={rate}"),
    ]);
    reap_spawn(cmd);
}

pub fn stop_speaking() {
    crate::voice::stop_everything();
}

pub(crate) fn stop_speaking_once() {
    let mut cmd = Command::new(jarvis_bin());
    cmd.arg("--stop-speech");
    reap_spawn(cmd);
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

pub fn jarvis_state_path() -> PathBuf {
    crate::runtime::runtime_path("vetra-jarvis-state.json")
}

pub fn read_jarvis_live_state() -> JarvisLiveState {
    fs::read_to_string(jarvis_state_path())
        .ok()
        .and_then(|s| serde_json::from_str::<JarvisLiveState>(&s).ok())
        .unwrap_or_default()
}

pub fn write_jarvis_live_state(state: &JarvisLiveState) {
    if let Ok(raw) = serde_json::to_string(state) {
        let path = jarvis_state_path();
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &raw).is_ok() {
            let _ = fs::rename(&tmp, &path);
        } else {
            let _ = fs::write(&path, &raw);
        }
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
    reap_spawn(cmd);
}

pub fn launch_jarvis_terminal(workspace: &str, hands_free: bool) {
    let mut cmd = Command::new("alacritty");
    cmd.args([
        "--title",
        "Jarvis",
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
    reap_spawn(cmd);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_speech_to_jarvis_counts() {
        let said = |t: &str| spoken_to_jarvis(t, "jarvis");
        assert_eq!(said("Hey Jarvis, open the browser").as_deref(), Some("open the browser"));
        assert_eq!(said("What time is it, Jarvis?").as_deref(), Some("What time is it,"));
        assert_eq!(said("Jarvis.").as_deref(), Some(""));
        assert_eq!(said("يا جارفيس افتح المتصفح").as_deref(), Some("افتح المتصفح"));
        assert_eq!(said("ياجارفيس، كم الساعة").as_deref(), Some("كم الساعة"));
        assert_eq!(said("we should eat before the film"), None);
        assert_eq!(said("the jarvisville road"), None);
        assert_eq!(spoken_to_jarvis("ok computer stop", "OK Computer").as_deref(), Some("stop"));
    }

    #[test]
    fn saving_keeps_settings_of_the_python_engine() {
        let raw = r#"{"voice":"ar-EG-SalmaNeural","mic_device":"alsa_input.usb","silence_sec":1.4}"#;
        let mut cfg: JarvisConfig = serde_json::from_str(raw).unwrap();
        cfg.chimes = false;
        let out: serde_json::Value = serde_json::to_value(&cfg).unwrap();
        assert_eq!(out["mic_device"], "alsa_input.usb");
        assert_eq!(cfg.language(), "auto");
        cfg.set_language("en");
        assert_eq!(serde_json::to_value(&cfg).unwrap()["language"], "en");
        assert_eq!(cfg.language(), "en");
        assert_eq!(out["silence_sec"], 1.4);
        assert_eq!(out["voice"], "ar-EG-SalmaNeural");
        assert_eq!(out["chimes"], false);
    }
}
