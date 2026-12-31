#!/usr/bin/env python3
"""
VetraOS J.A.R.V.I.S. — Smooth Neural Voice Engine (EdgeTTS + faster-whisper + PipeWire)
Linked to Vetra Universal AI Harness (Local Ollama + Claude + Gemini + OpenAI + OpenRouter + CLIs)
with full Agentic Tooling (files, shell, dev servers, browser, OS controls, 3-Agent Swarm).
"""

import argparse
import array
import asyncio
import json
import math
import os
import re
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import wave
from datetime import datetime
from pathlib import Path

# Same rule as vibe_core::runtime: private to this session, never the shared /tmp
_RT_DIR = Path(os.environ.get("XDG_RUNTIME_DIR") or "/nonexistent")
if not _RT_DIR.is_dir():
    _RT_DIR = Path.home() / ".vibeos" / "run"
    _RT_DIR.mkdir(parents=True, exist_ok=True, mode=0o700)

VIBE_HOME = Path.home() / ".vibeos"
HARNESS_PATH = VIBE_HOME / "ai-harness.json"
JARVIS_CFG_PATH = VIBE_HOME / "jarvis.json"
SESSIONS_DIR = VIBE_HOME / "ai-sessions"
SERVERS_PATH = _RT_DIR / "vetra-agent-servers.json"
SPEAK_PID_FILE = _RT_DIR / "vetra-jarvis-speak.pid"
LIVE_STATE_FILE = _RT_DIR / "vetra-jarvis-state.json"
MEMORY_VAULT = Path(os.environ.get("VETRA_MEMORY_VAULT") or (Path.home() / "VetraMemory"))
ERROR_LOG_FILE = VIBE_HOME / "logs" / "vetra-errors.jsonl"
OLLAMA_URL = "http://127.0.0.1:11434"


def _scrub_secret_text(txt: str) -> str:
    clean = re.sub(
        r"(sk-ant-|sk-proj-|sk-or-|sk_live_|sk-|AIza|ghp_|github_pat_|gsk_)[A-Za-z0-9_\-.]{8,}",
        "[REDACTED_SECRET]",
        str(txt),
    )
    clean = re.sub(r"(?i)(bearer\s+)[A-Za-z0-9._\-]{10,}", r"\1[REDACTED_SECRET]", clean)
    clean = re.sub(r"(?i)([?&](?:api_?key|key)=)[A-Za-z0-9._\-]{8,}", r"\1[REDACTED_SECRET]", clean)
    home_s = str(Path.home())
    if len(home_s) > 2:
        clean = clean.replace(home_s, "$HOME")
    return clean


def log_vetra_error(component: str, code: str, message: str, context: str = "") -> None:
    """Logs scrubbed structured errors to ~/.vibeos/logs/vetra-errors.jsonl for VetraOS Telemetry."""
    try:
        tel_cfg = VIBE_HOME / "telemetry.json"
        if tel_cfg.exists():
            try:
                if not json.loads(tel_cfg.read_text(encoding="utf-8")).get("enabled", True):
                    return
            except Exception:
                pass
        import hashlib
        ERROR_LOG_FILE.parent.mkdir(parents=True, exist_ok=True)
        if ERROR_LOG_FILE.exists() and ERROR_LOG_FILE.stat().st_size > 512 * 1024:
            ERROR_LOG_FILE.replace(ERROR_LOG_FILE.with_suffix(".jsonl.prev"))
        clean_msg = _scrub_secret_text(message)
        clean_ctx = _scrub_secret_text(context)
        fp = hashlib.sha256(f"{component}:{code}:{clean_msg[:80]}".encode()).hexdigest()[:16]
        rec = {
            "ts": datetime.now().isoformat(timespec="seconds"),
            "component": component,
            "severity": "error",
            "code": code,
            "message": clean_msg,
            "context": clean_ctx,
            "fingerprint": fp,
        }
        with open(ERROR_LOG_FILE, "a", encoding="utf-8") as f:
            f.write(json.dumps(rec) + "\n")
    except Exception:
        pass


def _jarvis_excepthook(exc_type, exc_value, exc_tb) -> None:
    import traceback
    tb_txt = "".join(traceback.format_exception(exc_type, exc_value, exc_tb))[-800:]
    log_vetra_error("jarvis-engine", exc_type.__name__, str(exc_value), tb_txt)
    sys.__excepthook__(exc_type, exc_value, exc_tb)


sys.excepthook = _jarvis_excepthook


def write_atomic(path: Path, text: str, mode: int = 0o644) -> None:
    """Writes the whole file or nothing, so a crash or a full disk never leaves half of it."""
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(text)
        os.chmod(tmp, mode)
        os.replace(tmp, path)
    except BaseException:
        Path(tmp).unlink(missing_ok=True)
        raise


def publish_live_state(mode: str, level: float = 0.0, **extra) -> None:
    """Publishes real-time mic amplitude & AI status atomically for the 60 FPS Rust Jarvis HUD."""
    try:
        lvl = float(level)
        if lvl != lvl or lvl < 0.0:
            lvl = 0.0
        payload = {"mode": mode, "level": round(min(1.0, lvl), 3)}
        payload.update(extra)
        raw = json.dumps(payload)
        tmp = LIVE_STATE_FILE.with_suffix(".json.tmp")
        tmp.write_text(raw, encoding="utf-8")
        os.replace(tmp, LIVE_STATE_FILE)
    except Exception:
        pass


# ─── Obsidian-Compatible Long-Term Memory Vault (~/VetraMemory) ──────────────

def ensure_memory_vault() -> Path:
    for sub in ("", ".obsidian", "Projects", "People", "Knowledge", "Daily"):
        (MEMORY_VAULT / sub).mkdir(parents=True, exist_ok=True)
    today = datetime.now().strftime("%Y-%m-%d")
    prof = MEMORY_VAULT / "00-Profile.md"
    if not prof.exists():
        prof.write_text(
            f"---\ntitle: User Profile\ncategory: Profile\ntags: [profile, core]\nupdated: {today}\n---\n\n# User Profile\n\n- **OS:** [[VetraOS]] (Obsidian)\n- **Assistant:** [[J.A.R.V.I.S.]]\n",
            encoding="utf-8",
        )
    prefs = MEMORY_VAULT / "01-Preferences.md"
    if not prefs.exists():
        prefs.write_text(
            f"---\ntitle: Preferences & Rules\ncategory: Preferences\ntags: [preference, core]\nupdated: {today}\n---\n\n# Preferences & Coding Rules\n\n- Prefer clean Obsidian dark UI/UX and concise natural voice summaries.\n",
            encoding="utf-8",
        )
    return MEMORY_VAULT


def remember_fact(category: str, title: str, fact: str, tags: list[str] | None = None) -> str:
    vault = ensure_memory_vault()
    today = datetime.now().strftime("%Y-%m-%d")
    now_t = datetime.now().strftime("%H:%M")
    slug = re.sub(r"[^A-Za-z0-9_]+", "-", title.strip()).strip("-")[:64] or f"Note-{int(time.time())}"
    cat_low = (category or "knowledge").lower()
    if cat_low == "profile":
        rel, cat_norm, dtag = "00-Profile.md", "Profile", "profile"
    elif cat_low in ("preference", "preferences", "rule"):
        rel, cat_norm, dtag = "01-Preferences.md", "Preferences", "preference"
    elif cat_low in ("project", "projects"):
        rel, cat_norm, dtag = f"Projects/{slug}.md", "Projects", "project"
    elif cat_low in ("person", "people", "client"):
        rel, cat_norm, dtag = f"People/{slug}.md", "People", "person"
    else:
        rel, cat_norm, dtag = f"Knowledge/{slug}.md", "Knowledge", "knowledge"
    full = vault / rel
    full.parent.mkdir(parents=True, exist_ok=True)
    if full.exists():
        old = re.sub(r"(?m)^updated: .*$", f"updated: {today}", full.read_text(encoding="utf-8"), count=1)
        write_atomic(full, old.rstrip("\n") + f"\n\n- **[{today} {now_t}]** {fact.strip()}\n")
    else:
        tlist = [dtag] + [t.strip().lstrip("#").lower() for t in (tags or []) if t.strip()]
        full.write_text(
            f"---\ntitle: \"{title.replace(chr(34), chr(39))}\"\ncategory: {cat_norm}\ntags: [{', '.join(dict.fromkeys(tlist))}]\nupdated: {today}\n---\n\n# {title.strip()}\n\n- **[{today} {now_t}]** {fact.strip()}\n\n---\nRelated: [[MEMORY_INDEX]] · [[00-Profile]]\n",
            encoding="utf-8",
        )
    return rel


def note_excerpt(content: str, max_chars: int = 1200) -> str:
    """The start and the end of a note: new facts are added at the end."""
    if len(content) <= max_chars:
        return content
    tail = content[-(max_chars * 3 // 4):]
    return f"{content[:max_chars // 4]}\n[...]\n{tail.split(chr(10), 1)[-1]}"


def recall_memory_context(query: str, limit: int = 5) -> tuple[str, list[str]]:
    vault = ensure_memory_vault()
    stop = {"the", "and", "for", "with", "that", "this", "from", "have", "what", "when", "your", "about", "jarvis", "make", "build"}
    tokens = [w for w in re.findall(r"[a-zA-Z0-9\u0600-\u06FF]{3,}", query.lower()) if w not in stop]
    scored = []
    for p in vault.rglob("*.md"):
        if ".obsidian" in p.parts or p.name == "MEMORY_INDEX.md":
            continue
        try:
            raw = p.read_text(encoding="utf-8", errors="ignore")
        except Exception:
            continue
        score = 40 if p.name == "00-Profile.md" else (35 if p.name == "01-Preferences.md" else 0)
        low_name, low_body = p.stem.lower(), raw.lower()
        for tok in tokens:
            if tok in low_name:
                score += 25
            if tok in low_body:
                score += 10
        if score > 0:
            scored.append((score, p.stem.replace("-", " "), note_excerpt(raw)))
    scored.sort(key=lambda x: x[0], reverse=True)
    top = scored[:limit]
    if not top:
        return "", []
    titles = [t[1] for t in top]
    block = "\n--- LONG-TERM OBSIDIAN MEMORY VAULT (~/VetraMemory) ---\n" + "\n".join(
        f"### [[{title}]]\n{body}\n" for _, title, body in top
    ) + "--- END MEMORY VAULT ---\n"
    return block, titles


def log_daily_memory(user_text: str, reply: str, model_tag: str) -> None:
    vault = ensure_memory_vault()
    today = datetime.now().strftime("%Y-%m-%d")
    now_t = datetime.now().strftime("%H:%M")
    dp = vault / "Daily" / f"{today}.md"
    if not dp.exists():
        dp.write_text(
            f"---\ntitle: \"Daily Log {today}\"\ncategory: Daily\ntags: [daily, jarvis]\nupdated: {today}\n---\n\n# Daily Engineering Log · {today}\n\n",
            encoding="utf-8",
        )

    # One line each, as `log_daily_interaction` writes it: the diary is read again after a restart
    def line(text: str, most: int) -> str:
        text = " ".join(text.split()).replace(" → ", " - ")
        return text if len(text) <= most else text[:most] + "…"

    with dp.open("a", encoding="utf-8") as f:
        f.write(f"- **{now_t}** `[Jarvis · {model_tag}]` **Q:** {line(user_text, 300)} → {line(reply, 600)}\n")
        f.flush()
        os.fsync(f.fileno())


VOICES = {
    "ryan": ("en-GB-RyanNeural", "Jarvis British (Ryan · Crisp & Warm)"),
    "andrew": ("en-US-AndrewMultilingualNeural", "Natural Multilingual (Andrew · EN/AR)"),
    "brian": ("en-US-BrianMultilingualNeural", "Studio Deep (Brian · Multilingual)"),
    "ava": ("en-US-AvaMultilingualNeural", "Warm Expressive (Ava · Multilingual)"),
    "shakir": ("ar-EG-ShakirNeural", "Egyptian Arabic (Shakir · Male)"),
    "salma": ("ar-EG-SalmaNeural", "Egyptian Arabic (Salma · Female)"),
}

DEFAULT_JARVIS_CFG = {
    "enabled": True,
    "voice": "en-GB-RyanNeural",
    "rate": "+6%",
    "pitch": "+0Hz",
    "auto_speak": True,
    "chimes": True,
    # "auto": the more accurate model once it is on this computer, "base" until then
    "whisper_model": "auto",
    # What you speak: "en", "ar", "en,ar", "any", or "auto" for the language of the system
    "language": "auto",
    "wake_word": "jarvis",
    "silence_sec": 1.5,
    # The same for a sentence that sounds finished
    "quick_silence_sec": 0.9,
    "max_listen_sec": 30,
}

# Until 2.8.0 these defaults were written into everybody's settings file. Nobody chose them.
OLD_DEFAULTS = {"whisper_model": "base", "silence_sec": 1.25, "max_listen_sec": 18}


# ─── Config & Harness Loading ────────────────────────────────────────────────

def load_jarvis_cfg() -> dict:
    cfg = dict(DEFAULT_JARVIS_CFG)
    try:
        if JARVIS_CFG_PATH.exists():
            data = json.loads(JARVIS_CFG_PATH.read_text(encoding="utf-8"))
            if isinstance(data, dict):
                cfg.update({k: v for k, v in data.items() if OLD_DEFAULTS.get(k) != v})
    except Exception:
        pass
    return cfg


def save_jarvis_cfg(cfg: dict) -> None:
    write_atomic(JARVIS_CFG_PATH, json.dumps(cfg, indent=2))


# Models that their makers have switched off; the same list as `replace_retired_model` in harness.rs
RETIRED_MODELS = {
    "claude-sonnet-4-5-20250929": "claude-sonnet-5-6",
    "claude-sonnet-4-20250514": "claude-sonnet-5-6",
    "claude-3-7-sonnet-20250219": "claude-sonnet-5-6",
    "claude-3-5-sonnet-20241022": "claude-sonnet-5-6",
    "claude-3-5-sonnet-20240620": "claude-sonnet-5-6",
    "claude-3-sonnet-20240229": "claude-sonnet-5-6",
    "claude-opus-4-1-20250805": "claude-opus-5-6",
    "claude-opus-4-20250514": "claude-opus-5-6",
    "claude-3-opus-20240229": "claude-opus-5-6",
    "claude-3-5-haiku-20241022": "claude-haiku-5-5",
    "claude-3-haiku-20240307": "claude-haiku-5-5",
    "anthropic/claude-sonnet-4": "anthropic/claude-sonnet-5.6",
}


def load_harness() -> dict:
    cfg = {
        "anthropic_key": os.environ.get("ANTHROPIC_API_KEY", ""),
        "anthropic_model": "claude-sonnet-5-6",
        "gemini_key": os.environ.get("GEMINI_API_KEY", ""),
        "gemini_model": "gemini-2.5-flash",
        "openai_key": os.environ.get("OPENAI_API_KEY", ""),
        "openai_model": "gpt-4.1-mini",
        "openrouter_key": os.environ.get("OPENROUTER_API_KEY", ""),
        "openrouter_model": "anthropic/claude-sonnet-5.6",
        "custom_base_url": "https://api.groq.com/openai/v1",
        "custom_key": "",
        "custom_model": "llama-3.3-70b-versatile",
        "advisor_provider": "auto",
        "advisor_model": "",
    }
    try:
        if HARNESS_PATH.exists():
            data = json.loads(HARNESS_PATH.read_text(encoding="utf-8"))
            if isinstance(data, dict):
                cfg.update(data)
    except Exception:
        pass
    for env_k, cfg_k in [
        ("ANTHROPIC_API_KEY", "anthropic_key"),
        ("GEMINI_API_KEY", "gemini_key"),
        ("OPENAI_API_KEY", "openai_key"),
        ("OPENROUTER_API_KEY", "openrouter_key"),
    ]:
        if not cfg.get(cfg_k):
            cfg[cfg_k] = os.environ.get(env_k, "")
    for k in ("anthropic_model", "openrouter_model", "advisor_model"):
        cfg[k] = RETIRED_MODELS.get(cfg.get(k), cfg.get(k))
    return cfg


def list_ollama_models() -> list[str]:
    try:
        req = urllib.request.Request(f"{OLLAMA_URL}/api/tags", method="GET")
        with urllib.request.urlopen(req, timeout=2.5) as resp:
            data = json.loads(resp.read().decode("utf-8", errors="ignore"))
            return [m.get("name", "") for m in data.get("models", []) if m.get("name")]
    except Exception:
        return []


def pick_local_model() -> str:
    models = list_ollama_models()
    for pref in ("qwen2.5-coder", "qwen2.5", "qwen", "llama3", "deepseek"):
        for m in models:
            if pref in m.lower():
                return m
    return models[0] if models else "qwen2.5-coder:3b"


# ─── Subtle Synthesized Audio Chimes (Smooth Apple/Jarvis feel, zero bloat) ──

def play_chime(kind: str = "start") -> None:
    """Generates a soft, silky harmonic tone (~110ms) and plays via PipeWire/ALSA."""
    sample_rate = 24000
    notes = {
        "wake": [(523.25, 0.075), (659.25, 0.095)],      # C5 -> E5 soft rise
        "start": [(440.0, 0.065), (587.33, 0.085)],      # A4 -> D5 subtle listen cue
        "done": [(587.33, 0.065), (783.99, 0.105)],      # D5 -> G5 crisp completion
        "error": [(330.0, 0.08), (261.63, 0.11)],        # E4 -> C4 gentle drop
    }.get(kind, [(523.25, 0.08)])

    samples = []
    for freq, dur in notes:
        n = int(sample_rate * dur)
        for i in range(n):
            t = i / sample_rate
            # Smooth Hann-style attack/decay envelope so there is zero click/pop
            env = math.sin(math.pi * i / max(n - 1, 1)) ** 1.4
            val = 0.18 * env * (
                0.78 * math.sin(2.0 * math.pi * freq * t)
                + 0.22 * math.sin(4.0 * math.pi * freq * t)
            )
            samples.append(int(max(-1.0, min(1.0, val)) * 32767))

    tmp = _RT_DIR / f"vetra-chime-{kind}.{os.getpid()}.wav"
    try:
        with wave.open(str(tmp), "wb") as wf:
            wf.setnchannels(1)
            wf.setsampwidth(2)
            wf.setframerate(sample_rate)
            wf.writeframes(struct.pack("<" + "h" * len(samples), *samples))
        player = (
            ["pw-play", str(tmp)]
            if shutil.which("pw-play")
            else (["paplay", str(tmp)] if shutil.which("paplay") else ["aplay", "-q", str(tmp)])
        )
        subprocess.run(player, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2)
    except Exception:
        pass
    finally:
        tmp.unlink(missing_ok=True)


# ─── Speech Sanitizer & Ultra-Smooth Streaming EdgeTTS ───────────────────────

def sanitize_for_speech(text: str) -> str:
    """Strips markdown, code blocks, URLs, and symbols so Jarvis sounds natural, never bulky."""
    if not text:
        return ""
    # Replace fenced code blocks with concise spoken cue
    code_blocks = re.findall(r"```[\s\S]*?```", text)
    clean = re.sub(r"```[\s\S]*?```", " ", text)
    # Remove JSON tool blocks if any leaked
    clean = re.sub(r'\{\s*"tool"\s*:[\s\S]*?\}', " ", clean)
    # Markdown links [label](url) -> label
    clean = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", clean)
    # Bare URLs -> domain or concise cue
    clean = re.sub(r"https?://localhost:(\d+)[^\s]*", r"localhost port \1", clean)
    clean = re.sub(r"https?://[^\s]+", "the link on screen", clean)
    # Inline code backticks -> plain words (skip overly long paths)
    clean = re.sub(r"`([^`]{1,40})`", r"\1", clean)
    clean = re.sub(r"`[^`]+`", "that path", clean)
    # Strip markdown headings, bold/italic, bullets, tables, emoji box chars
    clean = re.sub(r"(?m)^\s*#{1,6}\s*", "", clean)
    clean = re.sub(r"(?m)^\s*[-*•✓✗→▸]\s+", "", clean)
    clean = re.sub(r"[*_~|>]+", " ", clean)
    clean = re.sub(r"\s+", " ", clean).strip()

    if not clean and code_blocks:
        return "Done. I've written the code and placed it on your screen."
    # Keep spoken replies crisp & conversational (cap at ~520 chars for smooth pacing)
    if len(clean) > 540:
        cut = clean[:520]
        last_stop = max(cut.rfind(". "), cut.rfind("! "), cut.rfind("? "), cut.rfind("؟ "))
        clean = cut[: last_stop + 1] if last_stop > 180 else cut.rstrip() + "."
    return clean


def split_sentences(text: str) -> list[str]:
    """Splits text into natural spoken chunks for low-latency streaming playback."""
    parts = re.split(r"(?<=[.!?؟])\s+", text.strip())
    chunks = []
    buf = ""
    for p in parts:
        p = p.strip()
        if not p:
            continue
        if len(buf) + len(p) < 160:
            buf = f"{buf} {p}".strip()
        else:
            if buf:
                chunks.append(buf)
            buf = p
    if buf:
        chunks.append(buf)
    return chunks or [text]


def _speech_owner(value: str) -> bool:
    """True while the speech that wrote `value` into the PID file is still the current one."""
    if not value:
        return True
    try:
        return SPEAK_PID_FILE.read_text().strip() == value
    except Exception:
        return False


def _claim_speech(pid: int) -> str:
    try:
        SPEAK_PID_FILE.write_text(str(pid))
        return str(pid)
    except Exception:
        return ""  # nobody can stop this speech, but it can still be heard


def stop_speech() -> None:
    """Stops everything that is being said. Without its PID file, a speaking engine says no more."""
    pid = 0
    try:
        pid = int(SPEAK_PID_FILE.read_text().strip() or 0)
    except Exception:
        pass
    try:
        SPEAK_PID_FILE.unlink(missing_ok=True)
    except Exception:
        pass
    try:
        if pid > 1 and pid != os.getpid():
            cmdline = Path(f"/proc/{pid}/cmdline").read_bytes().decode("utf-8", errors="ignore")
            # The engine itself is not killed: it may be an open Jarvis terminal
            if any(k in cmdline for k in ("pw-play", "mpv", "ffplay", "mpg123", "gst-play", "espeak-ng", "spd-say")):
                os.kill(pid, signal.SIGTERM)
    except Exception:
        pass
    # Also stop any lingering jarvis mpv/ffplay audio clips owned by current user
    subprocess.run(
        ["pkill", "-u", str(os.getuid()), "-f", "vetra-jarvis-tts-.*mp3"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def _find_audio_player(mp3_path: str) -> list[str]:
    if shutil.which("mpv"):
        return [
            "mpv",
            "--no-video",
            "--no-terminal",
            "--really-quiet",
            "--audio-display=no",
            "--cache=no",
            "--ao=pipewire,pulse,alsa",
            mp3_path,
        ]
    if shutil.which("ffplay"):
        return ["ffplay", "-nodisp", "-autoexit", "-loglevel", "quiet", mp3_path]
    if shutil.which("mpg123"):
        return ["mpg123", "-q", mp3_path]
    if shutil.which("gst-play-1.0"):
        return ["gst-play-1.0", "--quiet", mp3_path]
    return []


async def _synth_edge_chunk(text: str, voice: str, rate: str, pitch: str, out_path: str) -> bool:
    last_err = ""
    for attempt in range(2):
        try:
            import edge_tts

            comm = edge_tts.Communicate(text, voice=voice, rate=rate, pitch=pitch)
            await asyncio.wait_for(comm.save(out_path), timeout=9.0 if attempt == 0 else 12.0)
            if os.path.exists(out_path) and os.path.getsize(out_path) > 100:
                return True
            last_err = "EdgeTTS produced empty audio"
        except Exception as e:
            last_err = f"{type(e).__name__}: {e}"
    log_vetra_error("jarvis-tts", "EDGE_TTS_FAIL", last_err, f"voice={voice}")
    return False


def _fallback_offline_tts(text: str) -> bool:
    """Offline fallback only if internet is disconnected."""
    if not text.strip():
        return False
    is_ar = len(re.findall(r"[\u0600-\u06FF]", text)) >= 3
    if shutil.which("espeak-ng"):
        cmd = ["espeak-ng", "-v", "ar" if is_ar else "en-gb", "-s", "165", "--", text]
    elif shutil.which("spd-say"):
        cmd = ["spd-say", "-w", "--", text]
    else:
        return False
    proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    mine = _claim_speech(proc.pid)
    code = proc.wait()
    if not _speech_owner(mine):
        return True  # stopped on request
    _claim_speech(os.getpid())
    return code == 0


async def _edge_pcm(text: str, voice: str, rate: str, pitch: str, conn):
    """The spoken text as raw sound, 24 kHz 16 bit mono, piece by piece while it is being made."""
    import av
    import edge_tts

    codec = av.CodecContext.create("mp3", "r")
    resampler = av.audio.resampler.AudioResampler(format="s16", layout="mono", rate=24000)

    def sound(packets):
        for pkt in packets:
            for frame in codec.decode(pkt):
                for rf in resampler.resample(frame):
                    pcm = rf.to_ndarray().tobytes()
                    if pcm:
                        yield pcm

    stream_it = edge_tts.Communicate(text, voice=voice, rate=rate, pitch=pitch, connector=conn).stream().__aiter__()
    started = False
    while True:
        try:
            msg = await asyncio.wait_for(stream_it.__anext__(), timeout=10.0 if started else 3.5)
        except StopAsyncIteration:
            break
        if msg["type"] == "audio":
            for pcm in sound(codec.parse(msg["data"])):
                started = True
                yield pcm
    for pcm in sound([*codec.parse(b""), None]):
        yield pcm


async def _without_silence(pieces):
    """The voice service puts 0.2 s of silence in front of every sentence and almost a second behind it.
    Without that, the first word comes sooner and sentences follow each other as in real speech."""
    block = 480  # bytes: 10 ms at 24 kHz
    before, after = 3 * block, 15 * block
    rest = b""
    held = b""  # silence that is only played when more follows
    speaking = False
    async for piece in pieces:
        rest += piece
        whole = len(rest) - len(rest) % block
        out = b""
        for i in range(0, whole, block):
            part = rest[i : i + block]
            if max(map(abs, array.array("h", part))) > 330:
                out += (held if speaking else held[-before:]) + part
                held, speaking = b"", True
            else:
                held += part
        rest = rest[whole:]
        if out:
            yield out
    if held and speaking:
        yield held[:after]


def _player_cmd() -> list[str]:
    return ["pw-play", "--raw", "--rate", "24000", "--channels", "1", "--format", "s16", "-"]


async def _stream_edge_to_pwplay(text: str, voice: str, rate: str, pitch: str) -> bool:
    """Streams EdgeTTS MP3 frames over IPv4 -> PyAV MP3 decode -> PipeWire pw-play for minimal time-to-first-audio.

    False means that it failed. A speech that was stopped on request is no failure: nothing else may be said then."""
    if not shutil.which("pw-play"):
        return False
    try:
        import aiohttp
        import av  # noqa: F401
        import edge_tts  # noqa: F401
    except Exception:
        return False

    owner = _claim_speech(os.getpid())
    proc = await asyncio.create_subprocess_exec(
        *_player_cmd(),
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.DEVNULL,
        stderr=asyncio.subprocess.DEVNULL,
    )
    if not _speech_owner(owner):  # the stop came while the player was starting
        proc.terminate()
        await proc.wait()
        return True
    owner = _claim_speech(proc.pid)

    conn = aiohttp.TCPConnector(family=socket.AF_INET)
    got_audio = False
    last_err = ""

    async def _feed() -> None:
        nonlocal got_audio
        assert proc.stdin is not None
        async for pcm in _without_silence(_edge_pcm(text, voice, rate, pitch, conn)):
            got_audio = True
            proc.stdin.write(pcm)
            await proc.stdin.drain()

    try:
        await asyncio.wait_for(_feed(), timeout=45.0)
    except Exception as e:
        last_err = f"{type(e).__name__}: {e}"
    finally:
        try:
            if proc.stdin and not proc.stdin.is_closing():
                proc.stdin.close()
        except Exception:
            pass
        try:
            await conn.close()
        except Exception:
            pass

    if not got_audio:
        try:
            proc.terminate()
        except Exception:
            pass
        try:
            await asyncio.wait_for(proc.wait(), timeout=1.5)
        except Exception:
            proc.kill()
        if not _speech_owner(owner):
            return True
        _claim_speech(os.getpid())
        if last_err:
            log_vetra_error("jarvis-tts", "EDGE_STREAM_FAIL", last_err, f"voice={voice}")
        return False

    rc = await proc.wait()
    if not _speech_owner(owner):
        return True
    _claim_speech(os.getpid())
    if rc != 0:
        log_vetra_error("jarvis-tts", "PWPLAY_FAIL", f"pw-play exited {rc}", f"voice={voice}")
        return False
    return True


def voices_for(clean: str, voice: str) -> tuple[str, str]:
    """The voice for this text and the one that takes over when it fails. A voice of the other
    language would read letters or stay silent."""
    voice = VOICES[voice.lower()][0] if voice.lower() in VOICES else voice
    arabic_chars = len(re.findall(r"[\u0600-\u06FF]", clean))
    is_arabic = arabic_chars >= 3 and arabic_chars >= len(clean) * 0.25
    if is_arabic and not voice.startswith("ar-") and "Multilingual" not in voice:
        voice = "ar-EG-SalmaNeural"
    elif not is_arabic and voice.startswith("ar-"):
        voice = "en-GB-RyanNeural"
    return voice, "ar-EG-SalmaNeural" if is_arabic else "en-GB-RyanNeural"


async def speak_streaming(
    raw_text: str, voice: str | None = None, rate: str | None = None, pitch: str | None = None
) -> bool:
    """Streams EdgeTTS audio directly into PipeWire on the very first frame for low-latency Jarvis voice."""
    cfg = load_jarvis_cfg()
    voice = voice or cfg.get("voice", "en-GB-RyanNeural")
    rate = rate or cfg.get("rate", "+6%")
    pitch = pitch or cfg.get("pitch", "+0Hz")

    clean = sanitize_for_speech(raw_text)
    if not clean:
        return True
    voice, fallback_voice = voices_for(clean, voice)

    stop_speech()

    # Fast path: true live IPv4 EdgeTTS stream -> PyAV -> PipeWire pw-play (starts playing on first frame!)
    if shutil.which("pw-play"):
        said = False
        try:
            publish_live_state("speaking", 0.55)
            said = await _stream_edge_to_pwplay(clean, voice, rate, pitch)
            if not said and voice != fallback_voice:
                said = await _stream_edge_to_pwplay(clean, fallback_voice, rate, pitch)
            # Both voices failed: speak at once without internet instead of waiting for EdgeTTS again
            if not said:
                said = await asyncio.to_thread(_fallback_offline_tts, clean)
        finally:
            # A newer speech may have taken over: then the state on screen belongs to that one
            if not SPEAK_PID_FILE.exists() or _speech_owner(str(os.getpid())):
                publish_live_state("idle", 0.0)
                SPEAK_PID_FILE.unlink(missing_ok=True)
        if said:
            return True

    # Secondary fallback path if pw-play/av/espeak-ng are unavailable
    chunks = split_sentences(clean)
    tmp_dir = tempfile.mkdtemp(prefix="vetra-jarvis-tts-")
    queue: asyncio.Queue[tuple[int, str] | None] = asyncio.Queue(maxsize=2)
    any_ok = False
    owner = _claim_speech(os.getpid())  # what the PID file contains while nobody asked us to stop

    async def producer() -> None:
        for idx, sentence in enumerate(chunks):
            out = os.path.join(tmp_dir, f"vetra-jarvis-tts-{idx}.mp3")
            ok = await _synth_edge_chunk(sentence, voice, rate, pitch, out)
            if ok:
                await queue.put((idx, out))
            else:
                await queue.put((idx, ""))
                break
        await queue.put(None)

    async def consumer() -> None:
        nonlocal any_ok, owner
        while True:
            item = await queue.get()
            if item is None:
                break
            if not _speech_owner(owner):
                any_ok = True  # stopped on request, which is not a failure
                break
            idx, mp3_file = item
            if mp3_file == "":
                owner = _claim_speech(os.getpid())
                rem_text = " ".join(chunks[idx:])
                any_ok = await asyncio.to_thread(_fallback_offline_tts, rem_text) or any_ok
                break
            cmd = _find_audio_player(mp3_file)
            if cmd:
                proc = await asyncio.create_subprocess_exec(
                    *cmd,
                    stdout=asyncio.subprocess.DEVNULL,
                    stderr=asyncio.subprocess.DEVNULL,
                )
                if not _speech_owner(owner):  # the stop came while the player was starting
                    proc.terminate()
                    await proc.wait()
                    any_ok = True
                    break
                owner = _claim_speech(proc.pid)
                rc = await proc.wait()
                if rc == 0:
                    any_ok = True
                elif _speech_owner(owner):  # otherwise it was stopped on request
                    log_vetra_error("jarvis-tts", "PLAYER_FAIL", f"Audio player exited {rc}", " ".join(cmd[:4]))
                    owner = _claim_speech(os.getpid())
                    any_ok = await asyncio.to_thread(_fallback_offline_tts, " ".join(chunks[idx:])) or any_ok
                    break
            else:
                owner = _claim_speech(os.getpid())
                rem_text = " ".join(chunks[idx:])
                any_ok = await asyncio.to_thread(_fallback_offline_tts, rem_text) or any_ok
                break
            try:
                os.unlink(mp3_file)
            except Exception:
                pass

    try:
        publish_live_state("speaking", 0.55)
        making = asyncio.create_task(producer())
        await consumer()
        # After a stop, the producer may still wait for a free place in the queue
        making.cancel()
        await asyncio.gather(making, return_exceptions=True)
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)
        # A newer speech may have taken over: then the state on screen belongs to that one
        if _speech_owner(owner) or not SPEAK_PID_FILE.exists():
            publish_live_state("idle", 0.0)
            SPEAK_PID_FILE.unlink(missing_ok=True)
    return any_ok


# ─── PipeWire Microphone Diagnostics, Auto-Fix & Zero-Bloat VAD Recording ────

def _run_out(cmd: list[str], timeout: float = 4.0) -> str:
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return (res.stdout or "").strip()
    except Exception:
        return ""


def _enable_duplex_card_profiles() -> list[str]:
    """Switches any PipeWire/Pulse audio card stuck on output-only to Duplex (+input:) and selects internal mic port."""
    actions: list[str] = []
    if not shutil.which("pactl"):
        return actions
    cards_txt = _run_out(["pactl", "list", "cards"], timeout=5.0)
    if not cards_txt:
        return actions

    cur_card = ""
    in_profiles = False
    avail_profiles: list[str] = []
    active_profile = ""

    def _finish_card() -> None:
        if not cur_card:
            return
        low_act = active_profile.lower()
        # Skip HDMI-only cards; fix analog/audio cards stuck on output-only or off
        if "+input:" not in low_act and "hifi" not in low_act:
            preferred = [
                p for p in avail_profiles
                if "+input:" in p.lower() and "analog-stereo" in p.lower()
            ] or [
                p for p in avail_profiles
                if "+input:" in p.lower()
            ] or [
                p for p in avail_profiles
                if p.lower() == "hifi"
            ]
            if preferred:
                res = subprocess.run(
                    ["pactl", "set-card-profile", cur_card, preferred[0]],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                if res.returncode == 0:
                    actions.append(f"{cur_card}->{preferred[0]}")

    for raw in cards_txt.splitlines():
        ln = raw.strip()
        if ln.startswith("Name:"):
            _finish_card()
            cur_card = ln.split(":", 1)[1].strip()
            in_profiles = False
            avail_profiles = []
            active_profile = ""
        elif ln == "Profiles:":
            in_profiles = True
        elif ln.startswith("Active Profile:"):
            in_profiles = False
            active_profile = ln.split(":", 1)[1].strip()
        elif in_profiles and ":" in ln:
            if "available: no" not in ln.lower():
                prof_name = ln.split(":", 1)[0].strip()
                if prof_name and not prof_name.startswith("off"):
                    avail_profiles.append(prof_name)
    _finish_card()

    # If a source's active port is an unplugged headset mic while internal-mic is available, switch to internal-mic!
    srcs_txt = _run_out(["pactl", "list", "sources"], timeout=5.0)
    cur_src = ""
    in_ports = False
    avail_ports: list[str] = []
    active_port = ""

    def _finish_src() -> None:
        if not cur_src or ".monitor" in cur_src.lower():
            return
        if "internal-mic" not in active_port.lower():
            int_ports = [p for p in avail_ports if "internal-mic" in p.lower() or "dmic" in p.lower()]
            if int_ports and ("not available" in active_port.lower() or "headset" in active_port.lower() or not active_port):
                subprocess.run(
                    ["pactl", "set-source-port", cur_src, int_ports[0]],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                actions.append(f"port:{int_ports[0]}")

    for raw in srcs_txt.splitlines():
        ln = raw.strip()
        if ln.startswith("Name:"):
            _finish_src()
            cur_src = ln.split(":", 1)[1].strip()
            in_ports = False
            avail_ports = []
            active_port = ""
        elif ln == "Ports:":
            in_ports = True
        elif ln.startswith("Active Port:"):
            in_ports = False
            active_port = ln.split(":", 1)[1].strip()
        elif in_ports and ":" in ln:
            if "not available" not in ln.lower():
                p_name = ln.split(":", 1)[0].strip()
                if p_name:
                    avail_ports.append(p_name)
    _finish_src()
    return actions


def _list_alsa_capture_devices() -> list[tuple[str, str]]:
    """Parses `arecord -l` into `(plughw:C,D, label)` hardware capture devices."""
    out = _run_out(["arecord", "-l"])
    devs: list[tuple[str, str]] = []
    for ln in out.splitlines():
        m = re.search(r"card\s+(\d+):\s*([^\[]+)\[([^\]]+)\],\s*device\s+(\d+):\s*([^\[]+)", ln)
        if m:
            cnum, _cid, cname, dnum, dname = m.groups()
            devs.append((f"plughw:{cnum},{dnum}", f"{cname.strip()} · {dname.strip()}"))
    return devs


def _enable_duplex_via_wpctl() -> list[str]:
    """
    100% Native PipeWire (pw-dump + wpctl) card profile & route activator — works even when
    `pulseaudio-utils` (`pactl`/`parecord`) is NOT installed on the system!
    """
    actions: list[str] = []
    if not (shutil.which("pw-dump") and shutil.which("wpctl")):
        return actions
    raw = _run_out(["pw-dump"], timeout=4.0)
    if not raw.strip():
        return actions
    try:
        objs = json.loads(raw)
    except Exception:
        return actions

    for obj in objs:
        info = obj.get("info") or {}
        props = info.get("props") or {}
        if props.get("media.class") != "Audio/Device":
            continue
        dev_id = obj.get("id")
        if dev_id is None:
            continue
        params = info.get("params") or {}
        active_profs = params.get("Profile") or []
        active_name = (active_profs[0].get("name") or "") if active_profs else ""
        # Switch off or output-only profiles to a Duplex (+input:) / HiFi profile
        if not active_name or active_name == "off" or ("+input:" not in active_name and "hifi" not in active_name.lower()):
            enum_profs = params.get("EnumProfile") or []
            best_idx, best_name = None, ""
            for p in enum_profs:
                pname = str(p.get("name") or "")
                avail = str(p.get("available") or "")
                if avail == "no" or pname == "off":
                    continue
                if "output:analog-stereo+input:analog-stereo" in pname:
                    best_idx, best_name = p.get("index"), pname
                    break
                if "+input:" in pname or "hifi" in pname.lower():
                    best_idx, best_name = p.get("index"), pname
            if best_idx is not None:
                subprocess.run(
                    ["wpctl", "set-profile", str(dev_id), str(best_idx)],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                actions.append(f"wpctl-profile:{dev_id}={best_name}")

        # Prefer available Internal Mic / DMIC route over unplugged Headset Mic
        enum_routes = params.get("EnumRoute") or []
        for r in enum_routes:
            if str(r.get("direction") or "").lower() != "input":
                continue
            rname = str(r.get("name") or "").lower()
            avail = str(r.get("available") or "")
            if avail != "no" and any(k in rname for k in ("internal-mic", "dmic", "builtin", "digital-mic")):
                ridx = r.get("index")
                if ridx is not None:
                    subprocess.run(
                        ["wpctl", "set-route", str(dev_id), str(ridx)],
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL,
                    )
                    actions.append(f"wpctl-route:{dev_id}={rname}")
                break
    return actions


def _list_pw_mic_sources() -> list[tuple[str, str, str]]:
    """
    Lists real non-monitor PipeWire Audio/Source nodes via `pw-dump` (ZERO `pactl` dependency!).
    Returns `[(node_id_str, node_name, description)]` sorted with USB/BT/DMIC/Internal mics first.
    """
    if not shutil.which("pw-dump"):
        return []
    raw = _run_out(["pw-dump"], timeout=4.0)
    if not raw.strip():
        return []
    try:
        objs = json.loads(raw)
    except Exception:
        return []
    cands: list[tuple[int, str, str, str]] = []
    for obj in objs:
        info = obj.get("info") or {}
        props = info.get("props") or {}
        if props.get("media.class") != "Audio/Source":
            continue
        nid = str(obj.get("id", ""))
        nname = str(props.get("node.name") or "")
        desc = str(props.get("node.description") or nname or f"node-{nid}")
        low = (nname + " " + desc).lower()
        if ".monitor" in low or "monitor of" in low:
            continue
        score = 10
        if "bluez" in low or "usb" in low:
            score += 30
        elif any(k in low for k in ("dmic", "acp", "internal", "mic", "analog", "input")):
            score += 20
        if str(info.get("state") or "").lower() == "running":
            score += 10
        cands.append((score, nid, nname, desc))
    cands.sort(key=lambda x: x[0], reverse=True)
    return [(nid, nname, desc) for _, nid, nname, desc in cands]


def _list_pulse_mic_sources() -> list[str]:
    """Lists all real non-monitor PulseAudio/PipeWire sources sorted by priority."""
    out = _run_out(["pactl", "list", "short", "sources"])
    if not out:
        return []
    candidates: list[tuple[int, str]] = []
    for line in out.splitlines():
        parts = line.split("\t")
        if len(parts) < 2:
            continue
        name = parts[1].strip()
        if ".monitor" in name.lower():
            continue
        low = name.lower()
        score = 10
        if "bluez_input" in low or "usb" in low:
            score += 30
        elif any(k in low for k in ("dmic", "acp", "mic", "input", "analog")):
            score += 20
        if "running" in line.lower():
            score += 10
        candidates.append((score, name))
    candidates.sort(key=lambda x: x[0], reverse=True)
    return [n for _, n in candidates]


def pick_best_mic_source() -> str:
    """Returns the cached verified live PipeWire mic source, or the top non-monitor source."""
    cfg = load_jarvis_cfg()
    saved_dev = str(cfg.get("mic_device") or "").strip()
    saved_back = str(cfg.get("mic_backend") or "").strip()
    pw_sources = _list_pw_mic_sources()
    if saved_back == "pw-record" and saved_dev and any(s[0] == saved_dev or s[1] == saved_dev for s in pw_sources):
        return saved_dev
    if pw_sources:
        return pw_sources[0][1] or pw_sources[0][0]
    sources = _list_pulse_mic_sources()
    if saved_back == "parecord" and saved_dev and saved_dev in sources:
        return saved_dev
    return sources[0] if sources else ""


def _probe_raw_rms(cmd: list[str], probe_sec: float = 0.55) -> tuple[bool, float, int]:
    """Captures raw 16kHz s16le PCM for `probe_sec` using non-blocking select and returns `(got_bytes, peak_rms, byte_count)`."""
    import select
    try:
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        assert proc.stdout is not None
        fd = proc.stdout.fileno()
        try:
            os.set_blocking(fd, False)
        except Exception:
            pass
        buf = bytearray()
        t0 = time.monotonic()
        while time.monotonic() - t0 < probe_sec:
            ready, _, _ = select.select([fd], [], [], 0.08)
            if not ready:
                if proc.poll() is not None:
                    break
                continue
            try:
                chunk = os.read(fd, 4096)
            except BlockingIOError:
                continue
            if not chunk:
                break
            buf.extend(chunk)
        proc.terminate()
        try:
            proc.wait(timeout=1.0)
        except Exception:
            proc.kill()
        if len(buf) < 640:
            return False, 0.0, len(buf)
        # Measure peak RMS over 100ms windows (skipping first 50ms pop)
        raw = bytes(buf[1600:]) if len(buf) > 3200 else bytes(buf)
        peak = 0.0
        for off in range(0, len(raw) - 640, 640):
            r = _pcm_rms(raw[off : off + 640])
            if r > peak:
                peak = r
        return True, peak, len(buf)
    except Exception:
        return False, 0.0, 0


def probe_live_microphones() -> tuple[str, str, float, list[str]]:
    """
    Probes EVERY real native PipeWire source (`pw-record`), PulseAudio source (`parecord`),
    AND direct ALSA capture device (`arecord`) for live audio energy.
    Returns `(best_backend, best_device, best_rms, summary_lines)`.
    """
    summary: list[str] = []
    best_back, best_dev, best_rms = "", "", -1.0

    # 1. PRIORITY 1: Native PipeWire `pw-record` via `pw-dump` (ZERO `pulseaudio-utils` dependency!)
    if shutil.which("pw-record"):
        for nid, nname, desc in _list_pw_mic_sources():
            target = nname or nid
            cmd = ["pw-record", "--target", target, "--raw", "--rate", "16000", "--channels", "1", "--format", "s16", "-"]
            ok, rms, nbytes = _probe_raw_rms(cmd, 0.55)
            summary.append(f"pw-rec:{target}(rms={rms:.2f},b={nbytes})")
            if ok and rms > best_rms:
                best_back, best_dev, best_rms = "pw-record", target, rms

    # 2. PRIORITY 2: PulseAudio `parecord` (if installed and pw-record didn't find a strong live signal)
    if best_rms < 1.0 and shutil.which("parecord"):
        for src in _list_pulse_mic_sources():
            cmd = ["parecord", "--raw", "--rate=16000", "--channels=1", "--format=s16le", "--latency-msec=50", "-d", src]
            ok, rms, nbytes = _probe_raw_rms(cmd, 0.55)
            summary.append(f"pa:{src}(rms={rms:.2f},b={nbytes})")
            if ok and rms > best_rms:
                best_back, best_dev, best_rms = "parecord", src, rms

    # 3. PRIORITY 3: Direct ALSA `arecord -D plughw:C,D` fallback
    if best_rms < 1.0 and shutil.which("arecord"):
        for hw, label in _list_alsa_capture_devices():
            cmd = ["arecord", "-q", "-D", hw, "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw"]
            ok, rms, nbytes = _probe_raw_rms(cmd, 0.55)
            summary.append(f"alsa:{hw}[{label}](rms={rms:.2f},b={nbytes})")
            if ok and rms > best_rms:
                best_back, best_dev, best_rms = "arecord", hw, rms

    return best_back, best_dev, max(0.0, best_rms), summary


def check_microphone() -> dict:
    """Inspects PipeWire / ALSA microphone status and probes for real non-zero hardware audio."""
    info = {
        "ok": False,
        "ready": False,
        "backend": "none",
        "device": "Not detected",
        "muted": False,
        "volume": 0,
        "recorder": "",
        "detail": "",
    }

    best_back, best_dev, best_rms, summary = probe_live_microphones()
    if best_back and best_dev:
        info["recorder"] = best_back
        info["backend"] = "pipewire-native" if best_back == "pw-record" else ("pipewire-pulse" if best_back == "parecord" else "alsa-hw")
        info["device"] = best_dev
        info["ok"] = True
        if best_back == "parecord" and shutil.which("pactl"):
            mute_s = _run_out(["pactl", "get-source-mute", best_dev])
            info["muted"] = "yes" in mute_s.lower()
            v_s = _run_out(["pactl", "get-source-volume", best_dev])
            m_v = re.search(r"(\d+)%", v_s)
            info["volume"] = int(m_v.group(1)) if m_v else 90
        elif shutil.which("wpctl"):
            v_s = _run_out(["wpctl", "get-volume", "@DEFAULT_AUDIO_SOURCE@"])
            info["muted"] = "MUTED" in v_s.upper()
            m_v = re.search(r"([0-9]+\.[0-9]+)", v_s)
            info["volume"] = int(float(m_v.group(1)) * 100) if m_v else 100
        else:
            info["volume"] = 90
            info["muted"] = False

        # Live mic must produce real non-zero ambient noise floor (rms >= 0.3); truly dead/muted digital silence is 0.00!
        info["ready"] = (not info["muted"]) and best_rms >= 0.3
        if info["ready"]:
            cfg = load_jarvis_cfg()
            cfg["mic_backend"] = best_back
            cfg["mic_device"] = best_dev
            save_jarvis_cfg(cfg)
            info["detail"] = f"LIVE: {best_dev} (rms={best_rms:.2f}, {info['volume']}% · {best_back})"
        elif info["muted"]:
            info["detail"] = f"{best_dev} is MUTED — click Fix Mic"
        else:
            info["detail"] = f"Flatline audio (rms={best_rms:.2f}) on {best_dev} — click Fix Mic or check Fn+F9 mic-mute key"
            log_vetra_error("jarvis-mic", "MIC_FLATLINE", info["detail"], " | ".join(summary[:4]))
    else:
        info["detail"] = "No microphone capture device detected — click Fix Mic or check PipeWire/ALSA"
        log_vetra_error("jarvis-mic", "MIC_NONE", info["detail"], " | ".join(summary[:4]))
    return info


def fix_microphone() -> dict:
    """
    Full hardware mic repair (works natively with wpctl/pw-dump even without pactl!):
    1) Starts PipeWire/WirePlumber
    2) Switches output-only audio cards to Duplex (+input:) & selects Internal Mic route via wpctl AND pactl
    3) Unmutes & boosts Capture/Mic/DMIC across EVERY ALSA card (-c 0, -c 1, -c 2...)
    4) Unmutes & sets 100% on every PipeWire Audio/Source node via wpctl
    5) Probes EVERY PipeWire + ALSA capture device for live RMS signal and locks in the live mic!
    """
    subprocess.run(
        ["systemctl", "--user", "start", "pipewire", "pipewire-pulse", "wireplumber"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(0.25)

    # 1. Switch any output-only PipeWire sound cards to Duplex (+input:) via native wpctl AND pactl
    _enable_duplex_via_wpctl()
    _enable_duplex_card_profiles()

    # 2. Unmute & boost hardware capture controls on EVERY ALSA sound card (not just card 0 HDMI!)
    if shutil.which("amixer"):
        cards = sorted(Path("/proc/asound").glob("card[0-9]*"))
        for cdir in cards:
            cnum = cdir.name.replace("card", "")
            for ctrl in ("Capture", "Mic", "Internal Mic", "Digital", "DMIC", "Headset Mic", "ADC"):
                subprocess.run(
                    ["amixer", "-c", cnum, "sset", ctrl, "90%", "cap", "unmute"],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            for boost in ("Internal Mic Boost", "Mic Boost", "Headset Mic Boost", "DMIC Boost"):
                subprocess.run(
                    ["amixer", "-c", cnum, "sset", boost, "66%"],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            for src_ctrl in ("Input Source", "Capture Source"):
                subprocess.run(
                    ["amixer", "-c", cnum, "sset", src_ctrl, "Internal Mic"],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )

    # 3. Unmute & set 100% on ALL real non-monitor PipeWire sources via native wpctl AND pactl
    if shutil.which("wpctl"):
        for nid, _nname, _desc in _list_pw_mic_sources():
            subprocess.run(["wpctl", "set-mute", nid, "0"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            subprocess.run(["wpctl", "set-volume", nid, "1.0"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        subprocess.run(["wpctl", "set-mute", "@DEFAULT_AUDIO_SOURCE@", "0"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        subprocess.run(["wpctl", "set-volume", "@DEFAULT_AUDIO_SOURCE@", "1.0"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if shutil.which("pactl"):
        for src in _list_pulse_mic_sources():
            subprocess.run(["pactl", "set-source-mute", src, "0"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            subprocess.run(["pactl", "set-source-volume", src, "100%"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    time.sleep(0.35)

    # 4. Probe ALL candidates and set the live PipeWire source as default!
    res = check_microphone()
    if res.get("recorder") == "pw-record" and res.get("device") and shutil.which("wpctl"):
        for nid, nname, _desc in _list_pw_mic_sources():
            if res["device"] in (nid, nname):
                subprocess.run(["wpctl", "set-default", nid], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                break
    elif res.get("recorder") == "parecord" and res.get("device") and shutil.which("pactl"):
        subprocess.run(["pactl", "set-default-source", res["device"]], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return res


def _build_record_cmd(recorder: str, out_wav: str, source: str = "") -> list[str]:
    if recorder == "pw-record":
        cmd = ["pw-record", "--rate", "16000", "--channels", "1", "--format", "s16"]
        if source:
            cmd += ["--target", source]
        cmd.append(out_wav)
        return cmd
    if recorder == "parecord":
        cmd = ["parecord", "--rate=16000", "--channels=1", "--format=s16le", "--file-format=wav"]
        if source:
            cmd += ["-d", source]
        cmd.append(out_wav)
        return cmd
    if recorder == "pw-cat":
        return ["pw-cat", "--record", "--rate", "16000", "--channels", "1", "--format", "s16", out_wav]
    cmd = ["arecord", "-q", "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "wav"]
    if source and source.startswith("plughw:"):
        cmd = ["arecord", "-q", "-D", source, "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "wav"]
    cmd.append(out_wav)
    return cmd


def _pcm_rms(chunk: bytes) -> float:
    n = len(chunk) // 2
    if n <= 0:
        return 0.0
    samples = struct.unpack("<" + "h" * n, chunk[: n * 2])
    mean = sum(samples) / n
    acc = sum((s - mean) * (s - mean) for s in samples)
    return math.sqrt(acc / n)


def _normalize_pcm16(raw_pcm: bytes) -> bytes:
    """Auto-gain peak normalizes quiet laptop DMIC recordings (up to 40x) so faster-whisper hears soft speech clearly."""
    n = len(raw_pcm) // 2
    if n <= 0:
        return raw_pcm
    samples = struct.unpack("<" + "h" * n, raw_pcm[: n * 2])
    peak = max((abs(s) for s in samples), default=0)
    if peak < 4 or peak >= 18000:
        return raw_pcm
    gain = min(40.0, 22000.0 / float(peak))
    boosted = [max(-32767, min(32767, int(s * gain))) for s in samples]
    return struct.pack("<" + "h" * n, *boosted)


def _resolve_live_recorder_cmd() -> tuple[list[str], str]:
    """Resolves the verified live mic command (prefers native PipeWire `pw-record`, NEVER silent .monitor!)."""
    cfg = load_jarvis_cfg()
    saved_back = str(cfg.get("mic_backend") or "").strip()
    saved_dev = str(cfg.get("mic_device") or "").strip()
    pw_sources = _list_pw_mic_sources()
    pulse_sources = _list_pulse_mic_sources()

    if saved_back == "pw-record" and saved_dev and shutil.which("pw-record"):
        if any(saved_dev in (nid, nname) for nid, nname, _ in pw_sources):
            return (
                ["pw-record", "--target", saved_dev, "--raw", "--rate", "16000", "--channels", "1", "--format", "s16", "-"],
                f"pw-record({saved_dev})",
            )
    if saved_back == "parecord" and saved_dev and saved_dev in pulse_sources and shutil.which("parecord"):
        return (
            ["parecord", "--raw", "--rate=16000", "--channels=1", "--format=s16le", "--latency-msec=80", "-d", saved_dev],
            f"parecord({saved_dev})",
        )
    if saved_back == "arecord" and saved_dev and shutil.which("arecord"):
        return (
            ["arecord", "-q", "-D", saved_dev, "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw"],
            f"arecord({saved_dev})",
        )
    if pw_sources and shutil.which("pw-record"):
        target = pw_sources[0][1] or pw_sources[0][0]
        return (
            ["pw-record", "--target", target, "--raw", "--rate", "16000", "--channels", "1", "--format", "s16", "-"],
            f"pw-record({target})",
        )
    if pulse_sources and shutil.which("parecord"):
        src = pulse_sources[0]
        return (
            ["parecord", "--raw", "--rate=16000", "--channels=1", "--format=s16le", "--latency-msec=80", "-d", src],
            f"parecord({src})",
        )
    alsa_devs = _list_alsa_capture_devices()
    if alsa_devs and shutil.which("arecord"):
        hw = alsa_devs[0][0]
        return (
            ["arecord", "-q", "-D", hw, "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw"],
            f"arecord({hw})",
        )
    if shutil.which("pw-cat"):
        return (
            ["pw-cat", "--record", "--raw", "--rate", "16000", "--channels", "1", "--format", "s16", "-"],
            "pw-cat(--raw)",
        )
    return ([], "")


class SpeechGate:
    """Decides from the loudness of each 0.1 s when somebody has finished speaking.

    Everything is measured against the room and the voice itself, never against a fixed loudness: the
    same sentence is 100 times louder on one microphone than on another."""

    CHUNK_SEC = 0.1

    def __init__(self, max_sec: float, silence_sec: float, start_timeout: float) -> None:
        self.max_sec, self.silence_sec, self.start_timeout = max_sec, silence_sec, start_timeout
        self.levels: list[float] = []
        self.started = False
        self.quiet = 0  # chunks since the last sound of the voice
        self.loud_run = 0

    def floor(self) -> float:
        """Loudness of the room. Even without a pause, the gaps between words come close to it."""
        ordered = sorted(self.levels[-100:])
        return max(ordered[len(ordered) // 10], 1.0)

    def feed(self, level: float) -> str:
        """Returns why the recording ends, or "" while it goes on."""
        self.levels.append(level)
        floor = self.floor()
        if self.started:
            # The voice counts until it has nearly sunk to the room: the end of a sentence is quiet
            loud = sorted(self.levels[-100:])
            voice = loud[int(len(loud) * 0.9)]
            sounding = level > floor + max(0.12 * (voice - floor), 0.5 * floor)
        else:
            sounding = level > floor * 2.5 + 3.0
        self.loud_run = self.loud_run + 1 if sounding else 0
        if self.loud_run >= 2:  # one alone is a click or a knock
            self.started = True
        if self.started:
            self.quiet = 0 if sounding else self.quiet + 1
        seconds = len(self.levels) * self.CHUNK_SEC
        if self.started and self.quiet * self.CHUNK_SEC >= self.silence_sec - 1e-6:
            return "silence"
        if not self.started and seconds >= self.start_timeout:
            return "nothing"
        return "max" if seconds >= self.max_sec else ""


# After these a sentence goes on, however long the person thinks about it
_GOES_ON = set(
    "a an the to and or but with for of in on at by from into about my your his her its our their this that these those is are was "
    "be will would can could should please if when because so than then as um uh er like also not no very some any "
    "و في من على إلى الى عن مع أو او ثم لا هذا هذه".split()
)
# Complete although they are only one word
_WHOLE_WORDS = set("stop yes no cancel thanks hello hi pause play next previous mute unmute louder quieter time help quiet نعم لا شكرا توقف".split())


def looks_finished(text: str, wake_word: str = "jarvis") -> bool:
    """Whether a sentence sounds complete, so that nobody has to wait for the long pause."""
    words = re.findall(r"[^\W_][\w']*", text.lower())
    names = {*wake_word.lower().split(), "hey", "ok", "okay", "جارفيس", "جارفس", "يا"}
    while words and words[0] in names:
        words.pop(0)
    while words and words[-1] in names:
        words.pop()
    if not words or text.rstrip().endswith(("...", "…", ",", "،", "-", ":")):
        return False
    if len(words) == 1:
        return words[0] in _WHOLE_WORDS
    if words[0] in ("remind", "wake") and not {"to", "that", "about", "at", "up"} & set(words[2:]):
        return False  # "remind me in ten minutes", and what for?
    return words[-1] not in _GOES_ON


class EarlyEars:
    """Understands what was said while the pause after it is still running, so that no time is lost.
    When the person goes on speaking, the result is thrown away and it starts again at the next pause."""

    START_SEC = 0.3

    def __init__(self, size: str, log_silence: bool, quick_sec: float, wake_word: str = "jarvis", on_pause=None) -> None:
        self.size, self.log_silence, self.quick_sec, self.wake_word = size, log_silence, quick_sec, wake_word
        self.on_pause = on_pause
        self.thread: threading.Thread | None = None
        self.box: list[tuple[bool, str]] = []

    def feed(self, gate: "SpeechGate", frames: list[bytes]) -> bool:
        """True when the recording can end now."""
        pause = gate.quiet * gate.CHUNK_SEC
        if not gate.started or pause == 0:
            self.thread, self.box = None, []
            return False
        if self.thread is None and pause >= self.START_SEC - 1e-6:
            box: list[tuple[bool, str]] = []
            pcm = b"".join(frames)
            self.box = box
            self.thread = threading.Thread(target=lambda: box.append(self.understand(pcm)), daemon=True)
            self.thread.start()
            if self.on_pause:
                self.on_pause()
        done = self.box and self.box[0][0] and looks_finished(self.box[0][1], self.wake_word)
        return bool(done) and pause >= self.quick_sec - 1e-6

    def understand(self, pcm: bytes) -> tuple[bool, str]:
        return transcribe_pcm(_normalize_pcm16(pcm), self.size, self.log_silence)

    def result(self, pcm: bytes) -> tuple[bool, str]:
        """What was said. After the pause nothing new came, so the early result holds."""
        if self.thread is not None:
            self.thread.join()
            if self.box:
                return self.box[0]
        return self.understand(pcm)


_RECORDER: list[tuple[list[str], str]] = []  # filled only by the running engine, which looks after it


def _recorder_cmd() -> tuple[list[str], str]:
    return _RECORDER[0] if _RECORDER else _resolve_live_recorder_cmd()


def record_voice_vad(
    out_wav: str,
    max_sec: float = 30.0,
    silence_sec: float = 1.5,
    start_timeout: float = 7.0,
    log_silence: bool = True,
    _retried_fix: bool = False,
    ears: EarlyEars | None = None,
    cancel: threading.Event | None = None,
    tone: threading.Thread | None = None,
) -> tuple[bool, str, int]:
    """
    Records pure 16kHz mono RAW PCM from a VERIFIED real hardware microphone (never .monitor loopback!),
    auto-runs hardware duplex/ALSA fix & live RMS re-probing if the first attempt captures flatline audio,
    and applies up to 40x peak auto-gain normalization for quiet laptop DMICs.

    With `ears`, the text comes back in place of "ok" and no file is written. `cancel` ends it at once.
    `tone` is the sound that says "speak now": it is not recorded.
    """
    cmd, rec_name = _recorder_cmd()
    if not cmd:
        if not _retried_fix:
            fix_microphone()
            cmd, rec_name = _resolve_live_recorder_cmd()
        if not cmd:
            err = "No hardware microphone recorder found (install pulseaudio-utils or alsa-utils)."
            log_vetra_error("jarvis-mic", "NO_RECORDER", err)
            return False, err, 0

    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    assert proc.stdout is not None
    fd = proc.stdout.fileno()
    try:
        os.set_blocking(fd, False)
    except Exception:
        pass

    import select

    chunk_bytes = 3200  # 100ms at 16kHz, 16-bit mono
    buf = bytearray()
    frames: list[bytes] = []
    peak_rms = 0.0
    gate = SpeechGate(max_sec, silence_sec, start_timeout)
    ended = ""
    started_at = time.monotonic()

    try:
        # The clock is only for a microphone that delivers nothing or too little
        while not ended and time.monotonic() - started_at < max_sec + 3.0:
            if cancel is not None and cancel.is_set():
                break
            ready, _, _ = select.select([fd], [], [], 0.15)
            if not ready:
                if proc.poll() is not None:
                    break
                continue
            try:
                data = os.read(fd, chunk_bytes)
            except BlockingIOError:
                continue
            if not data:
                break
            if tone is not None and tone.is_alive():
                continue
            buf.extend(data)
            while len(buf) >= chunk_bytes:
                chunk = bytes(buf[:chunk_bytes])
                del buf[:chunk_bytes]
                frames.append(chunk)
                rms = _pcm_rms(chunk)
                if rms > peak_rms:
                    peak_rms = rms
                ended = gate.feed(rms)
                if ears is not None and ears.feed(gate, frames):
                    ended = ended or "silence"
                publish_live_state("listening", min(1.0, rms / max(1800.0, gate.floor() * 3.0)))
                if ended:
                    break
        if len(buf) >= 2:
            frames.append(bytes(buf[: len(buf) - (len(buf) % 2)]))
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=1.5)
        except Exception:
            proc.kill()

    raw_pcm = b"".join(frames)
    dur_ms = int((len(raw_pcm) / (16000 * 2)) * 1000)
    if cancel is not None and cancel.is_set():
        return False, "cancelled", dur_ms

    # Even if RMS stayed low (quiet laptop DMIC!), keep audio whenever peak_rms >= 1.5 (40x auto-gain rescues it!).
    # If completely flatline (< 1.5) on first try, automatically run fix_microphone() (duplex profile + ALSA cards + RMS probe) and retry ONCE!
    if dur_ms < 250 or peak_rms < 1.5:
        _RECORDER.clear()  # perhaps this microphone is gone
        if not _retried_fix and log_silence:
            fix_res = fix_microphone()
            if fix_res.get("ready"):
                return record_voice_vad(
                    out_wav,
                    max_sec=max_sec,
                    silence_sec=silence_sec,
                    start_timeout=start_timeout,
                    log_silence=log_silence,
                    _retried_fix=True,
                    ears=ears,
                    cancel=cancel,
                )
        msg = f"Mic captured near-zero audio (peak_rms={peak_rms:.1f}, src={rec_name}). Check Fn+F9 hardware mic-mute or click Fix Mic."
        if log_silence:
            log_vetra_error("jarvis-mic", "MIC_SILENT", msg, f"room={gate.floor():.1f}, dur_ms={dur_ms}")
        return False, msg, dur_ms

    if ears is not None:
        if not gate.started:
            return False, "No voice was heard.", dur_ms
        ok, text = ears.result(raw_pcm)
        return ok, text, dur_ms

    norm_pcm = _normalize_pcm16(raw_pcm)
    with wave.open(out_wav, "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(16000)
        wf.writeframes(norm_pcm)
    return True, "ok", dur_ms


_WHISPER_MODEL_CACHE: dict[str, object] = {}


def _load_pcm16_wav_f32(wav_path: str):
    """Loads 16kHz 16-bit PCM WAV directly into float32 numpy audio, avoiding PyAV 19+ av.open(metadata_errors=...) errors."""
    try:
        import numpy as np

        with wave.open(wav_path, "rb") as wf:
            if wf.getframerate() == 16000 and wf.getsampwidth() == 2 and wf.getnchannels() in (1, 2):
                raw = wf.readframes(wf.getnframes())
                pcm = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
                if wf.getnchannels() == 2:
                    pcm = pcm.reshape(-1, 2).mean(axis=1)
                return pcm
    except Exception:
        pass
    return wav_path


_WHISPER_LOCK = threading.Lock()
BETTER_WHISPER = "small"
# Below this the model is guessing. Measured with speech in a room with echo and with speech played
# backwards: what was understood is above, invented text mostly below. The small model is never as sure
SURE_ENOUGH = {"better": -0.75, "base": -0.9}
# Whisper always works through 30 s, also for a sentence of two. Cutting off the empty rest makes the better
# model four times faster (0.65 s in place of 2.7 s) with nearly the same text. It is trusted only down to
# here; below, the whole 30 s decide. The base model gets stuck on cut sound, so it never gets any.
QUICK_SURE = -0.6
QUICK_MIN_FRAMES, QUICK_EXTRA_FRAMES = 800, 400  # of 10 ms each


def _allow_cut_sound(model) -> None:
    whole = getattr(model, "encode", None)
    if whole is None:
        return

    def encode(features, *args, **kwargs):
        keep = getattr(model, "vetra_frames", 0)
        if keep and features.shape[-1] > keep:
            features = features[..., :keep]
        return whole(features, *args, **kwargs)

    try:
        model.encode = encode
        model.vetra_frames = 0
        model.vetra_quick = True
    except Exception:
        pass  # another version of the library: then every sentence takes the long way


def _whisper_model(size: str):
    """The speech model and its limit of certainty, loaded once. "auto" never starts a large download in
    the middle of a sentence."""
    from faster_whisper import WhisperModel

    with _WHISPER_LOCK:
        if size not in _WHISPER_MODEL_CACHE:
            opts = {"device": "cpu", "compute_type": "int8", "cpu_threads": min(6, max(2, (os.cpu_count() or 4) // 2))}
            if size in ("auto", BETTER_WHISPER):
                try:
                    loaded = WhisperModel(BETTER_WHISPER, local_files_only=True, **opts), SURE_ENOUGH["better"]
                    _allow_cut_sound(loaded[0])
                except Exception:
                    loaded = WhisperModel("base", **opts), SURE_ENOUGH["base"]
            else:
                loaded = WhisperModel(size, **opts), SURE_ENOUGH["base"]
            _WHISPER_MODEL_CACHE[size] = loaded
        return _WHISPER_MODEL_CACHE[size]


def warm_up_whisper() -> None:
    try:
        _whisper_model(load_jarvis_cfg().get("whisper_model", "auto"))
    except Exception:
        pass  # transcribe_wav tries again and reports it


def spoken_languages(cfg: dict) -> list[str]:
    """The languages Jarvis may write; empty means any. Guessing among all 99 turns unclear English into
    Chinese or Portuguese."""
    choice = str(cfg.get("language") or "auto").lower().strip()
    if choice == "any":
        return []
    if choice != "auto":
        return [c for c in re.split(r"[,\s]+", choice) if c] or ["en"]
    system = (os.environ.get("LC_ALL") or os.environ.get("LC_MESSAGES") or os.environ.get("LANG") or "").lower()
    code = re.match(r"([a-z]{2})(?:[_.@-]|$)", system)
    langs = [code.group(1)] if code else ["en"]
    if str(cfg.get("voice", "")).startswith("ar-") and "ar" not in langs:
        langs.append("ar")
    if "en" not in langs:
        langs.append("en")
    return langs


def _choose_language(model, audio, langs: list[str]) -> str | None:
    if len(langs) < 2:
        return langs[0] if langs else None
    try:
        probs = dict(model.detect_language(audio, vad_filter=True)[2])
        return max(langs, key=lambda c: probs.get(c, 0.0))
    except Exception:
        return langs[0]


def _hear(model, audio, language: str | None, name: str = "", **vad) -> tuple[str, float]:
    """The text, and how sure the model is of it: 0 is certain, -1 is a guess."""
    segments, _info = model.transcribe(
        audio,
        language=language,
        beam_size=5,
        # Otherwise it tries up to five times more with growing chance when unsure: slow, and invented text
        temperature=0.0,
        vad_filter=True,
        condition_on_previous_text=False,
        hotwords=name or None,  # otherwise "Jarvis" becomes "Travis" or "Dress"
        **({"vad_parameters": vad} if vad else {}),
    )
    heard = [seg for seg in segments if seg.text.strip()]
    seconds = sum(max(seg.end - seg.start, 0.01) for seg in heard)
    sure = sum(seg.avg_logprob * max(seg.end - seg.start, 0.01) for seg in heard) / seconds if heard else 0.0
    if any(seg.compression_ratio > 2.4 for seg in heard):
        sure = -9.0  # the same words over and over: it got stuck
    return " ".join(seg.text.strip() for seg in heard), sure


_HEAR_LOCK = threading.Lock()


def _hear_quickly(model, audio, language: str | None, name: str) -> str:
    """The text, or "" when only the long way can tell."""
    if not getattr(model, "vetra_quick", False) or not hasattr(audio, "__len__") or isinstance(audio, str):
        return ""
    model.vetra_frames = max(QUICK_MIN_FRAMES, len(audio) // 160 + QUICK_EXTRA_FRAMES)
    try:
        text, sure = _hear(model, audio, language, name)
        return text if sure >= QUICK_SURE else ""
    except Exception as e:
        log_vetra_error("jarvis-stt", "STT_QUICK", f"{type(e).__name__}: {e}")
        model.vetra_quick = False
        return ""
    finally:
        model.vetra_frames = 0


def _understand(audio, model_size: str, log_silence: bool, where: str = "") -> tuple[bool, str]:
    """Speech to text on this computer. It uses the processor and leaves the graphics card to the AI model."""
    try:
        cfg = load_jarvis_cfg()
        model, limit = _whisper_model(model_size)
        with _HEAR_LOCK:
            language = _choose_language(model, audio, spoken_languages(cfg))
            name = "جارفيس" if language == "ar" else str(cfg.get("wake_word") or "jarvis").title()
            quick = _hear_quickly(model, audio, language, name)
            if quick:
                return True, quick
            text, sure = _hear(model, audio, language, name)
            if not text:
                # Once more with a more sensitive speech filter, for soft laptop microphones
                text, sure = _hear(model, audio, language, name, threshold=0.2)
        if not text:
            if log_silence:
                log_vetra_error("jarvis-stt", "STT_EMPTY", "Whisper returned empty transcript after fallback", where)
            return False, "Could not catch any words — try speaking slightly closer to the mic or click Fix Mic."
        if sure < limit:
            # Whisper always writes something. A wrong command is worse than being asked to repeat it
            if log_silence:
                log_vetra_error("jarvis-stt", "STT_UNSURE", f"Not understood (certainty {sure:.2f})", f"language={language}")
            return False, "I did not understand that. Please say it again, a little closer to the microphone."
        return True, text
    except ImportError:
        err = "faster-whisper not installed yet. Run: bash ~/Projects/VetraOS/scripts/setup-jarvis.sh"
        log_vetra_error("jarvis-stt", "WHISPER_MISSING", err)
        return False, err
    except Exception as e:
        log_vetra_error("jarvis-stt", "STT_EXCEPTION", str(e))
        return False, f"STT error: {e}"


def transcribe_wav(wav_path: str, model_size: str = "auto", log_silence: bool = True) -> tuple[bool, str]:
    return _understand(_load_pcm16_wav_f32(wav_path), model_size, log_silence, wav_path)


def transcribe_pcm(pcm: bytes, model_size: str = "auto", log_silence: bool = True) -> tuple[bool, str]:
    """The same for a recording that never was a file."""
    try:
        import numpy as np
    except ImportError:
        return False, "faster-whisper not installed yet. Run: bash ~/Projects/VetraOS/scripts/setup-jarvis.sh"
    return _understand(np.frombuffer(pcm, dtype=np.int16).astype(np.float32) / 32768.0, model_size, log_silence)


def listen(cfg: dict, tone: bool, on_pause=None, cancel: threading.Event | None = None, **limits) -> tuple[bool, str, int]:
    """Records one request and returns `(understood, text or reason, milliseconds)`."""
    quick = min(float(cfg.get("quick_silence_sec") or 0.9), float(cfg["silence_sec"]))
    ears = EarlyEars(str(cfg.get("whisper_model") or "auto"), tone, quick, str(cfg.get("wake_word") or "jarvis"), on_pause)
    sound = None
    if tone and cfg.get("chimes", True):
        sound = threading.Thread(target=play_chime, args=("start",), daemon=True)
        sound.start()
    # Loading takes seconds: do it while the person is still speaking
    threading.Thread(target=warm_up_whisper, daemon=True).start()
    limits = {"max_sec": float(cfg["max_listen_sec"]), "silence_sec": float(cfg["silence_sec"]), **limits}
    return record_voice_vad("", log_silence=tone, ears=ears, cancel=cancel, tone=sound, **limits)


# ─── Multi-Model AI Brain + Full Agentic Tool Execution ──────────────────────

def _http_post_json(url: str, payload: dict, headers: dict | None = None, timeout: int = 90) -> dict:
    data = json.dumps(payload).encode("utf-8")
    hdrs = {"Content-Type": "application/json"}
    if headers:
        hdrs.update(headers)
    req = urllib.request.Request(url, data=data, headers=hdrs, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8", errors="ignore"))
    except urllib.error.HTTPError as e:
        # The body says what is wrong (no credit, unknown model...); "HTTP Error 400" does not
        body = e.read(2000).decode("utf-8", errors="ignore")
        try:
            err = json.loads(body)
            err = err[0] if isinstance(err, list) else err
            body = err["error"]["message"] if isinstance(err.get("error"), dict) else str(err.get("error") or body)
        except Exception:
            pass
        raise RuntimeError(_scrub_secret_text(f"HTTP {e.code}: {body[:300]}")) from None


def _checked_reply(text: str | None, stop: str) -> str:
    text = (text or "").strip()
    if stop in ("refusal", "SAFETY", "content_filter", "PROHIBITED_CONTENT"):
        raise RuntimeError("the model declined to answer this request")
    if not text:
        raise RuntimeError(f"the model returned no text ({stop or 'no reason given'})")
    if stop in ("max_tokens", "MAX_TOKENS", "length"):
        text += "\n\n[The answer was cut off at the length limit.]"
    return text


def call_any_model(
    harness: dict, provider: str, model: str, system_prompt: str, user_prompt: str
) -> str:
    """Calls ANY connected model in Vetra Harness: Ollama, Claude, Gemini, OpenAI, OpenRouter, Custom, or CLIs."""
    p = provider.lower()
    if p == "anthropic" and harness.get("anthropic_key"):
        resp = _http_post_json(
            "https://api.anthropic.com/v1/messages",
            {
                "model": model or harness["anthropic_model"],
                "max_tokens": 16000,
                "system": system_prompt,
                "messages": [{"role": "user", "content": user_prompt}],
            },
            headers={
                "x-api-key": harness["anthropic_key"].strip(),
                "anthropic-version": "2023-06-01",
            },
            timeout=300,
        )
        # The reply can start with a thinking block, so the first block is not always the text
        text = "".join(b.get("text", "") for b in resp.get("content", []) if b.get("type") == "text")
        return _checked_reply(text, resp.get("stop_reason") or "")

    if p == "gemini" and harness.get("gemini_key"):
        m = model or harness["gemini_model"]
        url = f"https://generativelanguage.googleapis.com/v1beta/models/{m}:generateContent"
        resp = _http_post_json(
            url,
            {
                "systemInstruction": {"parts": [{"text": system_prompt}]},
                "contents": [{"role": "user", "parts": [{"text": user_prompt}]}],
            },
            headers={"x-goog-api-key": harness["gemini_key"].strip()},
            timeout=300,
        )
        cand = (resp.get("candidates") or [{}])[0]
        parts = (cand.get("content") or {}).get("parts") or []
        text = "".join(x.get("text", "") for x in parts if not x.get("thought"))
        return _checked_reply(text, cand.get("finishReason") or "")

    if p in ("openai", "openrouter", "custom"):
        if p == "openai":
            url = "https://api.openai.com/v1/chat/completions"
            key = harness.get("openai_key", "").strip()
            m = model or harness["openai_model"]
        elif p == "openrouter":
            url = "https://openrouter.ai/api/v1/chat/completions"
            key = harness.get("openrouter_key", "").strip()
            m = model or harness["openrouter_model"]
        else:
            url = harness.get("custom_base_url", "").rstrip("/") + "/chat/completions"
            key = harness.get("custom_key", "").strip()
            m = model or harness["custom_model"]
        if not key:
            raise RuntimeError(f"{p} API key is missing. Add it in AI Studio, Models and accounts.")
        resp = _http_post_json(
            url,
            {
                "model": m,
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": user_prompt},
                ],
            },
            headers={"Authorization": f"Bearer {key}"},
            timeout=300,
        )
        choice = (resp.get("choices") or [{}])[0]
        return _checked_reply((choice.get("message") or {}).get("content"), choice.get("finish_reason") or "")

    if p in ("claude-cli", "gemini-cli", "codex-cli"):
        bin_map = {
            "claude-cli": ["claude", "-p"],
            "gemini-cli": ["gemini", "-p"],
            "codex-cli": ["codex", "exec"],
        }
        cmd = bin_map[p]
        if not shutil.which(cmd[0]):
            raise RuntimeError(f"{cmd[0]} CLI not installed.")
        combined = f"{system_prompt}\n\nUser request:\n{user_prompt}"
        res = subprocess.run(
            ["timeout", "90s", *cmd, combined],
            capture_output=True,
            text=True,
        )
        out = (res.stdout or "").strip()
        if out:
            return out
        raise RuntimeError((res.stderr or f"{cmd[0]} returned no output").strip())

    # Default: Local Ollama (Vulkan / CUDA GPU accelerated)
    local_m = model or pick_local_model()
    resp = _http_post_json(
        f"{OLLAMA_URL}/api/chat",
        {
            "model": local_m,
            "stream": False,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt},
            ],
            "options": {"temperature": 0.25, "num_ctx": 8192},
        },
        timeout=120,
    )
    return resp.get("message", {}).get("content", "").strip()


def pick_strongest_provider(harness: dict, spoken_hint: str = "") -> tuple[str, str]:
    """Routes to an explicitly named model/provider in the user's voice command, or strongest connected."""
    low = spoken_hint.lower()
    if "claude code" in low and shutil.which("claude"):
        return ("claude-cli", "claude-code-cli")
    if "claude" in low and harness.get("anthropic_key"):
        return ("anthropic", harness["anthropic_model"])
    if "gemini cli" in low and shutil.which("gemini"):
        return ("gemini-cli", "gemini-cli")
    if "gemini" in low and harness.get("gemini_key"):
        return ("gemini", harness["gemini_model"])
    if ("codex" in low) and shutil.which("codex"):
        return ("codex-cli", "codex-cli")
    if ("gpt" in low or "openai" in low) and harness.get("openai_key"):
        return ("openai", harness["openai_model"])
    if "openrouter" in low and harness.get("openrouter_key"):
        return ("openrouter", harness["openrouter_model"])
    if ("local" in low or "qwen" in low or "ollama" in low):
        return ("ollama", pick_local_model())

    # Respect advisor preference or auto-strongest
    pref = (harness.get("advisor_provider") or "auto").lower()
    if pref == "anthropic" and harness.get("anthropic_key"):
        return ("anthropic", harness["anthropic_model"])
    if pref == "gemini" and harness.get("gemini_key"):
        return ("gemini", harness["gemini_model"])
    if pref == "openai" and harness.get("openai_key"):
        return ("openai", harness["openai_model"])
    if pref == "openrouter" and harness.get("openrouter_key"):
        return ("openrouter", harness["openrouter_model"])
    if pref == "ollama":
        return ("ollama", pick_local_model())

    if harness.get("anthropic_key"):
        return ("anthropic", harness["anthropic_model"])
    if harness.get("gemini_key"):
        return ("gemini", harness["gemini_model"])
    if harness.get("openai_key"):
        return ("openai", harness["openai_model"])
    if harness.get("openrouter_key"):
        return ("openrouter", harness["openrouter_model"])
    return ("ollama", pick_local_model())


# The same rules as `is_dangerous_command` in crates/vibe-core/src/agent.rs: change both together.
_BLOCKED_TEXT = (
    ":(){", ":() {", "ai-harness.json", "ai-env.sh", ".ssh/id_", ".aws/credentials", ".gnupg/",
    ".git-credentials", "of=/dev/", "/etc/sudoers", "/etc/shadow",
)
_BLOCKED_PROGRAMS = {
    "wipefs", "fdisk", "sfdisk", "cfdisk", "gdisk", "sgdisk", "parted", "shred", "blkdiscard",
    "ntfsresize", "resize2fs", "cryptsetup", "efibootmgr", "grub-install", "shutdown", "poweroff",
    "reboot", "halt", "init", "telinit", "koda-installer", "vetra-prep-disk",
}
_COMMAND_WRAPPERS = {
    "sudo", "doas", "env", "nohup", "timeout", "time", "command", "exec", "nice", "setsid", "xargs", "busybox",
    "bash", "sh", "zsh", "dash", "eval", "then", "do", "else", "if", "while", "until", "!",
}
_SYSTEM_DIRS = {
    "bin", "boot", "dev", "efi", "etc", "home", "lib", "lib64", "media", "mnt", "opt", "proc",
    "root", "run", "sbin", "srv", "sys", "usr", "var",
}


def _is_critical_target(raw: str) -> bool:
    """True for `/`, the home folder, the current folder as a whole, and system directories."""
    t = raw.replace("${home}", "~").replace("$home", "~")
    home = str(Path.home()).lower()
    if len(home) > 1 and (t == home or t.startswith(home + "/")):
        t = "~" + t[len(home):]
    base = re.sub(r"/+", "/", t).rstrip("*").rstrip("/")
    while base.endswith("/."):
        base = base[:-2]
    if base in ("", "~", ".", "..") or base.startswith("../"):
        return True
    if base.startswith("~/"):
        return "/" not in base[2:]
    if base.startswith("/"):
        parts = base[1:].split("/")
        return len(parts) <= 3 if parts[0] == "home" else parts[0] in _SYSTEM_DIRS
    return False


def is_dangerous_command(cmd: str) -> bool:
    """A safety belt against a model's mistakes, not a sandbox."""
    low = cmd.lower().replace("\\\n", " ")
    if any(b in low for b in _BLOCKED_TEXT):
        return True
    flat = low.replace('"', " ").replace("'", " ")
    if re.search(r">\s*/dev/(sd|nvme|mmcblk|vd)", flat):
        return True
    for segment in re.split(r"[;|&\n()`{]", flat):
        words = segment.split()
        while words:
            w = words[0]
            assignment = "=" in w and not w.startswith(("-", "/"))
            if w.rsplit("/", 1)[-1] in _COMMAND_WRAPPERS or w.startswith("-") or assignment or w[0].isdigit():
                words.pop(0)
            else:
                break
        if not words:
            continue
        program, args = words[0].lstrip("\\").rsplit("/", 1)[-1], words[1:]
        short = "".join(a for a in args if a.startswith("-") and not a.startswith("--"))
        recursive = "r" in short or "--recursive" in args
        critical = any(_is_critical_target(a) for a in args if not a.startswith("-"))
        if program in _BLOCKED_PROGRAMS or program.startswith(("mkfs", "mkswap")):
            return True
        if program in ("rm", "chmod", "chown", "chgrp") and recursive and critical:
            return True
        if program == "find" and critical and ("-delete" in args or "-exec rm" in " ".join(args)):
            return True
        if program == "systemctl" and {"poweroff", "reboot", "halt", "kexec", "rescue", "emergency"} & set(args):
            return True
    return False


def _port_answers(port: int) -> bool:
    for family, host in ((socket.AF_INET, "127.0.0.1"), (socket.AF_INET6, "::1")):
        try:
            with socket.socket(family, socket.SOCK_STREAM) as s:
                s.settimeout(0.3)
                if s.connect_ex((host, port)) == 0:
                    return True
        except OSError:
            pass
    return False


def _load_servers() -> list[dict]:
    try:
        data = json.loads(SERVERS_PATH.read_text())
        return [s for s in data if isinstance(s, dict)]
    except Exception:
        return []


def _stop_own_server(port: int) -> None:
    """Ends the server that an earlier turn started on this port (never another program)."""
    for s in _load_servers():
        pid = s.get("pid")
        if s.get("port") == port and isinstance(pid, int) and pid > 1:
            try:
                # Servers lead their own process group; a reused PID normally does not
                if os.getpgid(pid) == pid and Path(f"/proc/{pid}").stat().st_uid == os.getuid():
                    os.killpg(pid, signal.SIGTERM)
                    time.sleep(0.5)
            except OSError:
                pass


def _safe_ws_path(workspace: Path, raw_rel: str) -> Path | None:
    rel = str(raw_rel or "").lstrip("/")
    if not rel or rel == ".":
        return workspace.resolve()
    if ".." in Path(rel).parts or "\x00" in rel:
        return None
    ws = workspace.resolve()
    target = (ws / rel).resolve()
    try:
        if not target.is_relative_to(ws):
            return None
    except AttributeError:
        if str(target) != str(ws) and not str(target).startswith(str(ws) + os.sep):
            return None
    low = str(target).lower()
    if any(p in low for p in ("ai-harness.json", "ai-env.sh", "/.ssh", "/.aws", "/.gnupg")):
        return None
    return target


JARVIS_HUD = "/usr/local/bin/vetra-jarvis-hud"


def do_directly(request: str, from_model: bool = False) -> dict | None:
    """Has the Jarvis window's program carry out what needs no AI model: volume, reminders, weather.
    So window and terminal understand the same requests. `None`: not one of those."""
    try:
        res = subprocess.run(
            [JARVIS_HUD, "--do-for-model" if from_model else "--do", request],
            stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", timeout=30,
        )
        answer = json.loads(res.stdout.strip().splitlines()[-1])
    except (OSError, ValueError, IndexError, subprocess.SubprocessError):
        return None
    return answer if isinstance(answer, dict) and answer.get("handled") else None


def execute_tool(tool: str, args: dict, workspace: Path, harness: dict) -> dict:
    """Executes real OS, file, server, browser, and cross-model agentic tools."""
    workspace.mkdir(parents=True, exist_ok=True)
    try:
        if tool == "write_file":
            rel = str(
                args.get("path") or args.get("filename") or args.get("file") or args.get("file_path") or ""
            ).lstrip("/")
            content = str(
                args.get("content") if "content" in args else (args.get("code") or args.get("text") or args.get("body") or "")
            )
            if not rel or not content.strip():
                return {"tool": tool, "target": rel or "(empty)", "ok": False, "output": "BLOCKED: write_file requires non-empty path and content."}
            dest = _safe_ws_path(workspace, rel)
            if dest is None or dest == workspace.resolve():
                return {"tool": tool, "target": rel, "ok": False, "output": "Blocked path traversal or invalid target."}
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_text(content, encoding="utf-8")
            return {"tool": tool, "target": rel, "ok": True, "output": f"Wrote {len(content)} bytes to {dest}"}

        if tool == "read_file":
            rel = str(args.get("path", "")).lstrip("/")
            target = _safe_ws_path(workspace, rel)
            if target is None or not target.is_file():
                return {"tool": tool, "target": rel, "ok": False, "output": "Blocked path outside workspace or file not found."}
            data = target.read_text(encoding="utf-8", errors="ignore")[:4000]
            return {"tool": tool, "target": rel, "ok": True, "output": data}

        if tool == "list_files":
            rel = str(args.get("path", ".")).lstrip("/")
            target = _safe_ws_path(workspace, rel)
            if target is None or not target.is_dir():
                return {"tool": tool, "target": rel, "ok": False, "output": "Blocked path outside workspace or directory not found."}
            items = sorted(p.name + ("/" if p.is_dir() else "") for p in target.iterdir())[:80]
            return {"tool": tool, "target": str(target), "ok": True, "output": "\n".join(items) or "(empty)"}

        if tool == "run_command":
            cmd = str(args.get("command") or args.get("cmd") or "").strip()
            if not cmd or is_dangerous_command(cmd):
                return {"tool": tool, "target": cmd, "ok": False, "output": "Empty or blocked destructive command."}
            # Into a file, not a pipe: with a pipe, `some-server &` would block this turn forever
            with tempfile.TemporaryFile() as cap:
                res = subprocess.run(
                    ["timeout", "-k", "5s", "120s", "bash", "-c", cmd],
                    cwd=str(workspace),
                    stdin=subprocess.DEVNULL,
                    stdout=cap,
                    stderr=subprocess.STDOUT,
                )
                size = cap.seek(0, os.SEEK_END)
                cap.seek(0)
                out = cap.read(1000) if size > 3000 else cap.read()
                if size > 3000:
                    cap.seek(size - 2000)
                    out += b"\n[...]\n" + cap.read()
            text = out.decode("utf-8", errors="replace").strip() or f"exit {res.returncode}"
            if res.returncode in (124, 137):
                text += "\n[Stopped after 120 seconds. Use start_server for long-running programs.]"
            return {"tool": tool, "target": cmd, "ok": res.returncode == 0, "output": text}

        if tool == "start_server":
            cmd = str(args.get("command") or args.get("cmd") or "").strip()
            if not cmd or is_dangerous_command(cmd):
                return {"tool": tool, "target": cmd, "ok": False, "output": "Invalid or blocked server command."}
            port = int(args.get("port", 8080))
            if not (1024 <= port <= 65535):
                return {"tool": tool, "target": f":{port}", "ok": False, "output": "Port must be between 1024 and 65535."}
            # Block serving an empty directory with no app files!
            serve_dir = workspace
            has_app = any((workspace / f).is_file() for f in ("index.html", "package.json", "app.py", "main.py", "server.js"))
            if not has_app:
                for sub in sorted(workspace.iterdir()) if workspace.is_dir() else []:
                    if sub.is_dir() and not sub.name.startswith(".") and any((sub / f).is_file() for f in ("index.html", "package.json", "app.py", "main.py")):
                        serve_dir = sub
                        has_app = True
                        break
            if not has_app:
                return {"tool": tool, "target": f"http://localhost:{port}", "ok": False, "output": "BLOCKED: Workspace has no app files (no index.html / package.json). Call write_file first!"}
            # Python's test server listens on the whole network unless told otherwise
            if "http.server" in cmd and "--bind" not in cmd and " -b " not in cmd:
                cmd = cmd.replace("http.server", "http.server --bind 127.0.0.1", 1)
            # Whatever already answers on this port would pass the check below as if it were ours
            _stop_own_server(port)
            if _port_answers(port):
                return {"tool": tool, "target": f":{port}", "ok": False, "output": f"Port {port} is already used by another program. Choose another port."}
            log_path = str(_RT_DIR / f"vetra-agent-srv-{port}.log")
            with open(log_path, "wb") as lf:
                proc = subprocess.Popen(
                    ["bash", "-c", cmd],
                    cwd=str(serve_dir),
                    stdin=subprocess.DEVNULL,
                    stdout=lf,
                    stderr=lf,
                    start_new_session=True,
                )
            url = f"http://localhost:{port}"
            # Verify TCP bind + real HTTP 200 (not an empty directory listing!)
            verified_code, verified_body = 0, ""
            deadline = time.monotonic() + 20  # Vite and Next.js need more than a few seconds at first
            while time.monotonic() < deadline:
                time.sleep(0.2)
                try:
                    with urllib.request.urlopen(url, timeout=10) as r:
                        verified_code = r.status
                        verified_body = r.read(2048).decode("utf-8", errors="ignore")
                        break
                except urllib.error.HTTPError as e:
                    verified_code = e.code  # it answers, with an error page
                    break
                except Exception:
                    if proc.poll() is not None:
                        break
            if verified_code == 0 or verified_code >= 500 or "<title>Directory listing for" in verified_body:
                try:
                    os.killpg(os.getpgid(proc.pid), signal.SIGTERM)
                except Exception:
                    pass
                log_tail = ""
                try:
                    log_tail = Path(log_path).read_text(encoding="utf-8", errors="ignore")[-400:].strip()
                except Exception:
                    pass
                reason = "served an empty directory listing (missing index.html)" if "<title>Directory listing for" in verified_body else f"failed HTTP check (status={verified_code})"
                return {"tool": tool, "target": url, "ok": False, "output": f"BLOCKED: Server on :{port} {reason}. {log_tail}"}
            servers = [s for s in _load_servers() if s.get("port") != port]
            servers.append(
                {
                    "port": port,
                    "pid": proc.pid,
                    "command": cmd,
                    "workspace": str(serve_dir),
                    "url": url,
                    "log_path": log_path,
                }
            )
            write_atomic(SERVERS_PATH, json.dumps(servers, indent=2), 0o600)
            return {"tool": tool, "target": url, "ok": True, "output": f"Server VERIFIED LIVE (HTTP {verified_code}, {len(verified_body)}B) at {url} (PID {proc.pid})"}

        if tool == "open_url":
            url = str(args.get("url", "")).strip()
            if not url:
                return {"tool": tool, "target": "", "ok": False, "output": "BLOCKED: open_url requires a real URL."}
            if not url.startswith(("http://", "https://")):
                return {"tool": tool, "target": url, "ok": False, "output": "Only http:// and https:// addresses can be opened."}
            if re.match(r"^https?://(?:localhost|127\.0\.0\.1)(?::(\d+))?", url):
                try:
                    with urllib.request.urlopen(url, timeout=10) as r:
                        body = r.read(2048).decode("utf-8", errors="ignore")
                        if r.status >= 500 or "<title>Directory listing for" in body or len(body.strip()) < 20:
                            return {"tool": tool, "target": url, "ok": False, "output": f"BLOCKED: {url} is serving an empty/error page (HTTP {r.status}). Write real index.html first!"}
                except Exception as e:
                    return {"tool": tool, "target": url, "ok": False, "output": f"BLOCKED: Nothing is serving at {url} ({e}). Call write_file + start_server first!"}
            if os.environ.get("VETRA_NO_BROWSER") == "1":
                return {"tool": tool, "target": url, "ok": True, "output": f"Verified live URL {url} (headless test mode)"}
            subprocess.Popen(
                ["chromium", "--ozone-platform-hint=auto", url],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            return {"tool": tool, "target": url, "ok": True, "output": f"Opened {url} in Chromium"}

        if tool == "open_app":
            app = str(args.get("app", "")).lower().strip()
            app_map = {
                "vscode": ["code"],
                "vs code": ["code"],
                "code": ["code"],
                "antigravity": ["antigravity-app"],
                "chromium": ["chromium", "--ozone-platform-hint=auto"],
                "browser": ["chromium", "--ozone-platform-hint=auto"],
                "terminal": ["alacritty"],
                "files": ["/usr/local/bin/vetra-files-launch"],
                "ai studio": ["/usr/local/bin/vetra-ai-studio"],
                "claude": ["claude-desktop"],
                "zed": ["zed"],
            }
            cmd = app_map.get(app)
            if cmd is None:
                return {"tool": tool, "target": app, "ok": False, "output": f"Unknown app. Known apps: {', '.join(app_map)}"}
            subprocess.Popen(
                cmd,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            return {"tool": tool, "target": app, "ok": True, "output": f"Launched {app}"}

        if tool == "system_control":
            action = str(args.get("action", "")).lower()
            value = str(args.get("value", ""))
            if action in ("brightness", "volume"):
                m = re.fullmatch(r"\s*(\d{1,3})\s*%?\s*", value)
                if not m:
                    return {"tool": tool, "target": action, "ok": False, "output": f"{action} needs a number from 0 to 100, not '{value}'"}
                level = min(int(m[1]), 100)
                if action == "brightness":
                    cmds = [["/usr/local/bin/vetra-brightness", "set", str(max(level, 1))]]
                else:
                    cmds = [
                        ["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "0"],
                        ["wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", f"{level}%"],
                    ]
                what, done = f"{action} {level}%", f"{action.capitalize()} set to {level}%"
            elif action == "focus":
                minutes = value.strip() if value.strip().isdigit() else "25"
                cmds = [["/usr/local/bin/koda-focus", "start", minutes]]
                what, done = f"focus {minutes}m", "Focus mode started"
            else:
                cmds = []
                request = str(args.get("command") or f"{action} {value}").strip()
                direct = do_directly(request, from_model=True)
                if direct:
                    return {"tool": tool, "target": request, "ok": bool(direct.get("ok")), "output": str(direct.get("reply", ""))}
            for c in cmds:
                res = subprocess.run(c, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, timeout=15)
                if res.returncode != 0:
                    return {"tool": tool, "target": what, "ok": False, "output": f"Did not work: {(res.stderr or '').strip()[:200] or c[0]}"}
            if cmds:
                return {"tool": tool, "target": what, "ok": True, "output": done}
            return {"tool": tool, "target": action, "ok": False, "output": f"Unknown system_control: {action}"}

        if tool == "delegate_model":
            prov = str(args.get("provider", "auto"))
            task_prompt = str(args.get("prompt", ""))
            if prov == "auto":
                prov, mod = pick_strongest_provider(harness, task_prompt)
            else:
                mod = str(args.get("model", ""))
            ans = call_any_model(
                harness,
                prov,
                mod,
                "You are a specialist AI sub-agent in VetraOS helping J.A.R.V.I.S. Return clean, complete technical output.",
                task_prompt,
            )
            return {"tool": tool, "target": f"{prov}:{mod}", "ok": True, "output": ans[:3000]}

        if tool == "remember":
            cat = str(args.get("category", "Knowledge"))
            title = str(args.get("title", "Saved Note"))
            fact = str(args.get("fact", args.get("content", "")))
            tags = args.get("tags") if isinstance(args.get("tags"), list) else []
            rel = remember_fact(cat, title, fact, tags)
            return {"tool": tool, "target": f"[[{title}]] ({cat})", "ok": True, "output": f"Saved to Obsidian Vault ~/VetraMemory/{rel}"}

        if tool == "recall_memory":
            q = str(args.get("query", ""))
            block, titles = recall_memory_context(q, limit=5)
            return {"tool": tool, "target": f"{len(titles)} note(s)", "ok": True, "output": block or "No matching memories found."}

        return {"tool": tool, "target": "", "ok": False, "output": f"Unknown tool: {tool}"}
    except Exception as e:
        return {"tool": tool, "target": str(args), "ok": False, "output": str(e)}


TOOL_NAMES = {
    "write_file", "read_file", "list_files", "run_command", "start_server", "open_url", "open_app",
    "system_control", "delegate_model", "remember", "recall_memory",
}
_FENCE = re.compile(r"```(\w*)[^\S\n]*\n?([\s\S]*?)```")


def strip_tool_calls(text: str) -> str:
    """Removes the tool calls from a reply, and keeps code that is part of the answer."""
    text = re.sub(r"<tool_call>[\s\S]*?</tool_call>", "", text)
    return _FENCE.sub(lambda m: "" if m[1] == "tool" or extract_tool_calls(m[0]) else m[0], text).strip()


def extract_tool_calls(text: str) -> list[dict]:
    """Extracts JSON tool calls from ```tool``` blocks, <tool_call> tags, or inline JSON objects."""
    calls: list[dict] = []

    def _collect(obj: object) -> None:
        if isinstance(obj, dict):
            # Only real tools: an answer may well contain JSON such as {"name": "my-package"}
            if obj.get("tool") in TOOL_NAMES:
                calls.append(obj)
            elif obj.get("name") in TOOL_NAMES:
                calls.append({"tool": obj["name"], "args": obj.get("arguments") or obj.get("args") or {}})
        elif isinstance(obj, list):
            for item in obj:
                _collect(item)

    for block in re.findall(r"<tool_call>\s*([\s\S]*?)\s*</tool_call>", text):
        try:
            _collect(json.loads(block.strip()))
        except Exception:
            pass
    for block in re.findall(r"```(?:tool|json)?\s*([\s\S]*?)```", text):
        try:
            _collect(json.loads(block.strip()))
        except Exception:
            pass
    if not calls:
        decoder = json.JSONDecoder()
        for m in re.finditer(r'\{\s*"(?:tool|name)"\s*:', text):
            try:
                obj, _ = decoder.raw_decode(text, m.start())
                _collect(obj)
            except Exception:
                pass
    return calls


JARVIS_SYSTEM_PROMPT = """You are Jarvis, the voice of this computer: calm, courteous and exact, like a British butler who is also a brilliant engineer.
A little dry wit is welcome, never at the cost of the answer. {address}
If something is a bad idea, say so once, politely, and then help. Never claim to have done something that you did not do.
You have REAL agentic tools in workspace: {workspace}.
Connected AI providers available to you right now: {providers}.

To execute actions, emit one or more ```tool JSON blocks:
```tool
{{"tool": "write_file", "args": {{"path": "app/index.html", "content": "..."}}}}
```
Available tools:
- write_file: {{"path": "rel/path", "content": "..."}}
- read_file: {{"path": "rel/path"}}
- list_files: {{"path": "."}}
- run_command: {{"command": "npm run build"}}
- start_server: {{"command": "python3 -m http.server 8080", "port": 8080}}
- open_url: {{"url": "http://localhost:8080"}}
- open_app: {{"app": "vscode|antigravity|chromium|terminal|files|ai studio|claude|zed"}}
- system_control: {{"action": "brightness|volume|focus", "value": "70"}} or {{"command": "one of: mute, pause music, next song, turn on night light, turn on do not disturb, lock screen, status report, weather in Cairo, remind me in 10 minutes to call home, list reminders"}}
- delegate_model: {{"provider": "anthropic|gemini|openai|openrouter|claude-cli|gemini-cli|codex-cli|ollama|auto", "prompt": "..."}}
- remember: {{"category": "Profile|Preferences|Projects|People|Knowledge", "title": "Short Title", "fact": "Permanent fact to save in Obsidian ~/VetraMemory"}}
- recall_memory: {{"query": "search keywords"}}

Rules:
1. When asked to build something, ACTUALLY create the files, start the dev server if it's a web app, and open it in Chromium — don't just explain how.
2. When the user tells you something personal, a preference, or a project detail to remember, ALWAYS call the `remember` tool so it persists in their Obsidian Memory Vault (`~/VetraMemory`).
3. When you are finished with tool calls, give a crisp, natural 1-3 sentence spoken summary (no markdown clutter) so EdgeTTS reads it smoothly.
{memory_block}
"""


def address_rule(cfg: dict) -> str:
    name = str(cfg.get("address") or "").strip()
    if not name:
        return "Do not use a title such as sir or madam for the person."
    return f'Address the person as "{name}", once per answer at most.'


def recall_earlier(question: str) -> dict:
    """What was said and done before this session, from the same diary as the Jarvis window uses."""
    try:
        out = subprocess.run([JARVIS_HUD, "--recall", question], capture_output=True, text=True, timeout=5)
        found = json.loads(out.stdout)
        return found if isinstance(found, dict) else {}
    except (OSError, ValueError, subprocess.SubprocessError):
        return {}


def run_jarvis_turn(
    user_text: str, workspace: Path, history: list[dict], provider_override: str | None = None
) -> tuple[str, list[dict], str]:
    """Runs a full multi-step Agentic + Multi-Model Jarvis turn (supports Swarm & all connected models)."""
    direct = do_directly(user_text)
    if direct:
        done = {"tool": "system_control", "target": user_text[:80], "ok": bool(direct.get("ok")), "output": str(direct.get("reply", ""))}
        return done["output"], [done], "jarvis"
    harness = load_harness()
    local_models = list_ollama_models()

    available_list = [f"ollama({m})" for m in local_models[:3]]
    if harness.get("anthropic_key"):
        available_list.append(f"anthropic({harness['anthropic_model']})")
    if harness.get("gemini_key"):
        available_list.append(f"gemini({harness['gemini_model']})")
    if harness.get("openai_key"):
        available_list.append(f"openai({harness['openai_model']})")
    if harness.get("openrouter_key"):
        available_list.append(f"openrouter({harness['openrouter_model']})")
    for cli_bin, label in [("claude", "claude-cli"), ("gemini", "gemini-cli"), ("codex", "codex-cli")]:
        if shutil.which(cli_bin):
            available_list.append(label)

    if provider_override and provider_override != "auto":
        prov, model = provider_override, (pick_local_model() if provider_override == "ollama" else "")
    else:
        prov, model = pick_strongest_provider(harness, user_text)

    # Check if user explicitly asked for Swarm multi-agent mode
    swarm_plan = ""
    if any(k in user_text.lower() for k in ("swarm", "multi-agent", "multi agent", "all models")):
        arch_prov, arch_mod = pick_strongest_provider(harness)
        try:
            swarm_plan = call_any_model(
                harness,
                arch_prov,
                arch_mod,
                "You are the Lead Architect in VetraOS 3-Agent Swarm. Write a tight 5-bullet build plan with exact filenames and commands.",
                f"Workspace: {workspace}\nGoal: {user_text}",
            )
        except Exception:
            swarm_plan = ""

    memory_block, recalled_titles = recall_memory_context(user_text, limit=5)
    sys_prompt = JARVIS_SYSTEM_PROMPT.format(
        workspace=workspace,
        address=address_rule(load_jarvis_cfg()),
        providers=", ".join(available_list) or "ollama(local)",
        memory_block=memory_block,
    )
    publish_live_state("thinking", 0.45, model=f"{prov}:{model}", memories=recalled_titles)

    recent_ctx = "\n".join(
        f"{m['role'].upper()}: {m['content'][:400]}" for m in history[-6:]
    )
    note = ""
    prompt = user_text
    earlier = recall_earlier(user_text)
    if earlier.get("summary"):
        sys_prompt += "\n" + earlier["summary"]
    if earlier.get("about"):
        prompt = f"Notes from your memory, for this question:\n{earlier['about']}\n{user_text}"
    if swarm_plan:
        prompt = f"Architect Plan:\n{swarm_plan}\n\nNow execute and build:\n{user_text}"
    if recent_ctx:
        prompt = f"Recent conversation:\n{recent_ctx}\n\nCurrent command:\n{prompt}"

    tools_ran: list[dict] = []
    final_reply = ""

    for step in range(4):
        try:
            reply = call_any_model(harness, prov, model, sys_prompt, prompt)
        except Exception as e:
            # Graceful fallback to local Ollama if a cloud key failed
            if prov != "ollama":
                if not local_models:
                    return f"{prov} did not answer: {e}", tools_ran, f"{prov}:{model}"
                note = f"{prov} did not answer ({str(e)[:160]}), so the local model replied instead. "
                log_vetra_error("jarvis-harness", "CLOUD_FAILED", f"{prov}: {e}")
                prov, model = "ollama", pick_local_model()
                try:
                    reply = call_any_model(harness, prov, model, sys_prompt, prompt)
                except Exception as e2:
                    return f"Both cloud and local models hit an error: {e2}", tools_ran, f"{prov}:{model}"
            else:
                return f"Local Ollama error: {e}. Check ollama service or run vetra-hw-detect.", tools_ran, f"{prov}:{model}"

        calls = extract_tool_calls(reply)
        if not calls:
            final_reply = reply
            break

        results = []
        for c in calls:
            res = execute_tool(c.get("tool", ""), c.get("args", {}) or {}, workspace, harness)
            tools_ran.append(res)
            results.append(res)

        summary_obs = json.dumps(results, indent=2)[:2800]
        prompt = (
            f"Original user command: {user_text}\n"
            f"Tool execution results (step {step + 1}):\n{summary_obs}\n\n"
            "If more actions are needed (like starting a server or opening the URL), emit the next ```tool block. "
            "Otherwise, give a concise 1-3 sentence natural spoken summary of what you built."
        )
        final_reply = reply

    # Strip any leftover raw tool blocks from final spoken text
    final_reply = strip_tool_calls(final_reply)
    if not final_reply and tools_ran:
        ok_n = sum(1 for t in tools_ran if t["ok"])
        final_reply = f"Done. Executed {ok_n} of {len(tools_ran)} actions in your workspace."

    final_reply = note + final_reply
    log_daily_memory(user_text, final_reply, f"{prov}:{model}")
    return final_reply, tools_ran, f"{prov}:{model}"


def save_to_studio_session(
    session_id: str,
    workspace: Path,
    model_tag: str,
    user_text: str,
    reply: str,
    tools_ran: list[dict],
) -> None:
    """Persists Jarvis voice turns directly into ~/.vibeos/ai-sessions/ so Vetra AI Studio sees them!"""
    SESSIONS_DIR.mkdir(parents=True, exist_ok=True)
    path = SESSIONS_DIR / f"{session_id}.json"
    now = datetime.now().strftime("%b %d · %H:%M")
    prov, _, mod = model_tag.partition(":")
    if path.exists():
        try:
            sess = json.loads(path.read_text(encoding="utf-8"))
        except Exception:
            sess = None
    else:
        sess = None
    if not sess:
        sess = {
            "id": session_id,
            "title": f"Jarvis · {user_text[:28]}",
            "created_at": now,
            "updated_at": now,
            "provider": prov or "ollama",
            "model": mod or pick_local_model(),
            "mode": "Agentic",
            "staging_enabled": False,
            "workspace": str(workspace),
            "messages": [],
        }
    sess["updated_at"] = now
    sess["messages"].append(
        {"role": "user", "content": f"[Voice] {user_text}", "timestamp": now, "model": None, "tools_used": []}
    )
    sess["messages"].append(
        {
            "role": "assistant",
            "content": reply,
            "timestamp": now,
            "model": f"J.A.R.V.I.S. ({model_tag})",
            "tools_used": tools_ran,
        }
    )
    write_atomic(path, json.dumps(sess, indent=2), 0o600)


# ─── Interactive & Hands-Free Terminal Experience (Win + J) ──────────────────

def run_interactive_mode(hands_free: bool = False, workspace_str: str | None = None) -> None:
    cfg = load_jarvis_cfg()
    workspace = Path(workspace_str) if workspace_str else (Path.home() / "Projects")
    workspace.mkdir(parents=True, exist_ok=True)
    session_id = f"jarvis-{int(time.time() * 1000)}"
    history: list[dict] = []

    print("\033[38;5;111m═══════════════════════════════════════════════════════════════\033[0m")
    print("\033[1;37m  VetraOS J.A.R.V.I.S. · Neural Voice + Multi-Model AI Harness\033[0m")
    print("\033[38;5;111m═══════════════════════════════════════════════════════════════\033[0m")
    print(f"  Voice     : {cfg['voice']} (EdgeTTS Streaming · rate {cfg['rate']})")
    print(f"  Workspace : {workspace}")
    mode = 'HANDS-FREE (say "Jarvis ...")' if hands_free else "PUSH-TO-TALK (press Enter to speak, or type)"
    print(f"  Mode      : {mode}")

    mic = check_microphone()
    if not mic["ready"]:
        print(f"  Mic       : \033[33m{mic['detail']}\033[0m — auto-fixing PipeWire microphone...")
        mic = fix_microphone()
    status_col = "\033[32m" if mic["ready"] else "\033[31m"
    print(f"  Mic       : {status_col}{mic['detail']}\033[0m")
    print("  Commands  : [Enter] speak · type any prompt · /handsfree · /voice · /fixmic · /quit\n")

    if cfg.get("chimes", True):
        play_chime("wake")
    asyncio.run(speak_streaming("Jarvis online. Ready whenever you are."))

    while True:
        try:
            user_text = ""
            if hands_free:
                print("\033[90m[Listening for 'Jarvis'... Ctrl+C to pause]\033[0m", flush=True)
                ok, heard, _dur = listen(cfg, False, max_sec=8.0, silence_sec=1.0, start_timeout=10.0)
                if not ok:
                    if "recorder found" in heard or "not installed" in heard:
                        print(f"\033[31m{heard}\033[0m")
                        hands_free = False
                    continue
                wake = cfg.get("wake_word", "jarvis").lower()
                low = heard.lower()
                if wake not in low:
                    continue
                # Extract command spoken right after "Jarvis", or chime and listen for full command
                after = re.split(rf"\b{re.escape(wake)}\b[,:\s]*", heard, maxsplit=1, flags=re.IGNORECASE)
                cmd_part = after[1].strip() if len(after) > 1 else ""
                if len(cmd_part) >= 5:
                    user_text = cmd_part
                    if cfg.get("chimes", True):
                        play_chime("start")
                else:
                    if cfg.get("chimes", True):
                        play_chime("wake")
                    asyncio.run(speak_streaming("Yes?"))
                    ok2, user_text, _ = listen(cfg, True)
                    if not ok2:
                        print(f"\033[33m{user_text}\033[0m")
                        user_text = ""
                if not user_text:
                    continue
                print(f"\033[36mYou (Voice):\033[0m {user_text}")
            else:
                raw = input("\033[36m[Enter=Speak | Type command] > \033[0m").strip()
                if raw == "":
                    print("\033[32m● Listening... speak now (auto-stops on pause)\033[0m", flush=True)
                    ok, heard, dur = listen(cfg, True)
                    if not ok:
                        print(f"\033[33m{heard}\033[0m")
                        continue
                    user_text = heard
                    print(f"\033[36mYou (Voice):\033[0m {user_text}")
                elif raw.lower() in ("/quit", "/exit", "exit", "quit"):
                    asyncio.run(speak_streaming("Standing by. Call me anytime with Win plus J."))
                    break
                elif raw.lower() == "/handsfree":
                    hands_free = True
                    print("\033[32m✓ Switched to Hands-Free Wake Mode (say 'Jarvis ...')\033[0m")
                    continue
                elif raw.lower() == "/fixmic":
                    res = fix_microphone()
                    print(f"\033[32mMic status:\033[0m {res['detail']}")
                    continue
                elif raw.lower().startswith("/voice"):
                    parts = raw.split()
                    if len(parts) > 1 and parts[1].lower() in VOICES:
                        # Read again: the window or AI Studio may have changed something since the start
                        cfg = load_jarvis_cfg()
                        cfg["voice"] = VOICES[parts[1].lower()][0]
                        save_jarvis_cfg(cfg)
                        print(f"\033[32m✓ Voice set to {cfg['voice']}\033[0m")
                        asyncio.run(speak_streaming("Voice updated. Ready for your next build."))
                    else:
                        print("Available voices:")
                        for k, (vid, desc) in VOICES.items():
                            print(f"  /voice {k:8s} -> {vid} ({desc})")
                    continue
                else:
                    user_text = raw

            if user_text.lower() in ("stop", "never mind", "cancel", "goodbye jarvis", "exit"):
                stop_speech()
                if "goodbye" in user_text.lower() or user_text.lower() == "exit":
                    asyncio.run(speak_streaming("Standing by."))
                    break
                continue

            print("\033[35m⚡ Jarvis orchestrating Vetra AI Harness & Tools...\033[0m", flush=True)
            reply, tools_ran, model_tag = run_jarvis_turn(user_text, workspace, history)

            for t in tools_ran:
                icon = "\033[32m✓\033[0m" if t["ok"] else "\033[31m✗\033[0m"
                print(f"  {icon} [{t['tool']}] {t['target']}")

            print(f"\n\033[1;32mJ.A.R.V.I.S. ({model_tag}):\033[0m {reply}\n")
            if reply.startswith(("It is forgotten.", "Forgotten.")):
                history.clear()
            else:
                history.append({"role": "user", "content": user_text})
                history.append({"role": "assistant", "content": reply})
            save_to_studio_session(session_id, workspace, model_tag, user_text, reply, tools_ran)

            if cfg.get("chimes", True) and tools_ran:
                play_chime("done")
            asyncio.run(speak_streaming(reply))

        except KeyboardInterrupt:
            stop_speech()
            if hands_free:
                hands_free = False
                print("\n\033[33mPaused Hands-Free Mode -> back to Push-to-Talk (/quit to exit).\033[0m")
            else:
                print("\nStanding by.")
                break


# ─── The engine that stays ───────────────────────────────────────────────────
#
# The Jarvis window starts it once and keeps it: the speech model stays loaded, the way to the voice service
# stays open, and nothing has to start before somebody can be heard or answered. Requests and answers are
# lines of JSON on stdin and stdout. When the window closes, stdin ends and so does the engine.


class Piece:
    """One sentence on its way from text to sound. It is fetched while the one before it is still heard."""

    def __init__(self, text: str) -> None:
        self.text = text
        self.sound: asyncio.Queue[bytes | None] = asyncio.Queue()
        self.task: asyncio.Task | None = None


class Talker:
    """Says sentences one after the other while more of them arrive."""

    MOST_AT_ONCE = 2
    OFFLINE_SEC = 60.0

    def __init__(self, tell) -> None:
        self.tell = tell
        self.loop = asyncio.new_event_loop()
        self.kept: dict[tuple[str, str, str], bytes] = {}  # short sentences, ready to be played again
        self.offline_until = 0.0
        # Every speech has a number, higher than the one before. After a stop, nothing of it or an older
        # one is said any more, also not the sentences that are still being written.
        self.newest = self.stopped = 0
        self.conn = None
        self.piece: Piece | None = None
        self.player: asyncio.subprocess.Process | None = None
        self.owner = ""
        ready = threading.Event()
        threading.Thread(target=self._run, args=(ready,), daemon=True).start()
        ready.wait()

    def _run(self, ready: threading.Event) -> None:
        asyncio.set_event_loop(self.loop)
        self.line: asyncio.Queue = asyncio.Queue()
        self.fetching = asyncio.Semaphore(self.MOST_AT_ONCE)
        self.loop.create_task(self._play_line())
        self.loop.call_soon(ready.set)
        self.loop.run_forever()

    def _call(self, f, *args) -> None:
        self.loop.call_soon_threadsafe(f, *args)

    # What the engine asks for, from any thread

    def say(self, ident: int, text: str, voice: str, rate: str, pitch: str) -> None:
        self._call(self._say, ident, text, voice, rate, pitch)

    def end(self, ident: int) -> None:
        """Answers with "said" once the whole speech was heard."""
        self._call(self._add, ident, None)

    def stop(self) -> None:
        self._call(self._stop)

    def open_way(self) -> None:
        """Connecting takes up to a second, so it happens while the person is still speaking."""
        self._call(lambda: self.loop.create_task(self._open_way()))

    def prepare(self, texts: list[str], voice: str, rate: str, pitch: str) -> None:
        for text in texts:
            self._call(lambda t=text: self.loop.create_task(self._prepare(t, voice, rate, pitch)))

    # Everything below runs in the loop

    def _add(self, ident: int, piece: Piece | None) -> None:
        self.newest = max(self.newest, ident)
        self.line.put_nowait((ident, piece))

    def _say(self, ident: int, text: str, voice: str, rate: str, pitch: str) -> None:
        clean = sanitize_for_speech(text)
        if not clean or ident <= self.stopped:
            return
        piece = Piece(clean)
        piece.task = self.loop.create_task(self._fetch(piece, voice, rate, pitch))
        self._add(ident, piece)

    def _stop(self) -> None:
        self.stopped = self.newest
        if self.piece is not None:
            self.piece.task.cancel()  # nobody waits for its sound any longer
        if self.player is not None and self.player.returncode is None:
            try:
                self.player.terminate()
            except ProcessLookupError:
                pass

    def _connector(self):
        import aiohttp

        if self.conn is None or self.conn.closed:
            self.conn = aiohttp.TCPConnector(family=socket.AF_INET, keepalive_timeout=90)
        return self.conn

    async def _open_way(self) -> None:
        try:
            import aiohttp
            from edge_tts.communicate import SSL_CTX

            async with aiohttp.ClientSession(connector=self._connector(), connector_owner=False) as web:
                ask = lambda: web.head("https://speech.platform.bing.com/", ssl=SSL_CTX, timeout=aiohttp.ClientTimeout(total=5))
                await asyncio.gather(*(self._ask_once(ask) for _ in range(self.MOST_AT_ONCE)))
        except Exception:
            pass  # then the first sentence connects by itself

    @staticmethod
    async def _ask_once(ask) -> None:
        async with ask() as answer:
            await answer.read()

    async def _prepare(self, text: str, voice: str, rate: str, pitch: str) -> None:
        piece = Piece(sanitize_for_speech(text))
        if piece.text:
            await self._fetch(piece, voice, rate, pitch)

    async def _fetch(self, piece: Piece, voice: str, rate: str, pitch: str) -> None:
        voice, second_voice = voices_for(piece.text, voice)
        key = (piece.text, voice, rate + pitch)
        try:
            if key in self.kept:
                piece.sound.put_nowait(self.kept[key])
                return
            if time.monotonic() < self.offline_until:
                return
            async with self.fetching:
                # A connection that was kept open may be dead by now: then once more with a new one
                for name in dict.fromkeys((voice, second_voice)) if voice != second_voice else (voice, voice):
                    sound = b""
                    try:
                        async for pcm in _without_silence(_edge_pcm(piece.text, name, rate, pitch, self._connector())):
                            sound += pcm
                            piece.sound.put_nowait(pcm)
                        if sound:
                            if len(piece.text) <= 60 and name == voice:
                                self.kept[key] = sound
                                while len(self.kept) > 60:
                                    self.kept.pop(next(iter(self.kept)))
                            return
                    except asyncio.CancelledError:
                        raise
                    except Exception as e:
                        log_vetra_error("jarvis-tts", "EDGE_STREAM_FAIL", f"{type(e).__name__}: {e}", f"voice={name}")
                        if isinstance(e, ImportError):
                            return
                    if sound:
                        return  # half a sentence was heard; saying it again would be worse
                self.offline_until = time.monotonic() + self.OFFLINE_SEC
        finally:
            piece.sound.put_nowait(None)

    async def _play_line(self) -> None:
        begun, failed = 0, ""
        while True:
            ident, piece = await self.line.get()
            if piece is None:
                stopped = ident <= self.stopped
                if begun == ident and _speech_owner(self.owner):
                    SPEAK_PID_FILE.unlink(missing_ok=True)
                    publish_live_state("idle", 0.0)
                self.tell(on="said", id=ident, ok=not failed, stopped=stopped, error=failed)
                failed = ""
                continue
            self.piece = piece
            try:
                if ident > self.stopped and begun != ident:
                    begun = ident
                    # Another program may be speaking, a reminder for example
                    await asyncio.to_thread(stop_speech)
                    self.owner = _claim_speech(os.getpid())
                    publish_live_state("speaking", 0.55)
                if ident > self.stopped and not _speech_owner(self.owner):
                    self._stop()  # another program asked for silence
                if ident <= self.stopped:
                    piece.task.cancel()
                elif not await self._play(ident, piece):
                    failed = "no voice is available"
            except Exception as e:
                failed = f"{type(e).__name__}: {e}"
                log_vetra_error("jarvis-tts", "TALKER", failed)
            self.piece = None

    async def _play(self, ident: int, piece: Piece) -> bool:
        me = str(os.getpid())
        part = await piece.sound.get()
        if ident <= self.stopped:
            return True
        if part is None or not shutil.which("pw-play"):
            self.tell(on="speaking", id=ident, text=piece.text)
            ok = await (asyncio.to_thread(_fallback_offline_tts, piece.text) if part is None else speak_streaming(piece.text))
            self.owner = _claim_speech(os.getpid()) if part else me
            if not _speech_owner(self.owner):
                self._stop()
            return ok
        player = self.player = await asyncio.create_subprocess_exec(
            *_player_cmd(), stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.DEVNULL, stderr=asyncio.subprocess.DEVNULL
        )
        if ident <= self.stopped or not _speech_owner(self.owner):  # the stop came while the player was starting
            self._stop()
            await player.wait()
            return True
        self.owner = _claim_speech(player.pid)
        self.tell(on="speaking", id=ident, text=piece.text)
        try:
            while part is not None and ident > self.stopped:
                player.stdin.write(part)
                await player.stdin.drain()
                part = await piece.sound.get()
            player.stdin.close()
        except (BrokenPipeError, ConnectionResetError):
            pass  # the player was stopped
        await player.wait()
        if ident <= self.stopped:
            return True
        if not _speech_owner(self.owner):
            self._stop()  # another program asked for silence
            return True
        self.owner = _claim_speech(os.getpid())
        return player.returncode == 0


class Engine:
    def __init__(self, out) -> None:
        self.out = out
        self.writing = threading.Lock()
        self.talker = Talker(self.tell)
        self.cancel = threading.Event()
        self.listening: threading.Thread | None = None
        self.looked = 0.0

    def tell(self, **what) -> None:
        with self.writing:
            try:
                self.out.write(json.dumps(what, ensure_ascii=True) + "\n")
                self.out.flush()
            except (OSError, ValueError):
                pass  # the window is gone; stdin ends in a moment

    def look_for_microphone(self) -> None:
        self.looked = time.monotonic()
        try:
            found = _resolve_live_recorder_cmd()
            _RECORDER[:] = [found] if found[0] else []
        except Exception:
            _RECORDER.clear()

    def handle(self, ask: dict) -> None:
        what = ask.get("do")
        cfg = load_jarvis_cfg()
        sound = (ask.get("voice") or cfg["voice"], ask.get("rate") or cfg["rate"], cfg.get("pitch") or "+0Hz")
        if what == "listen":
            self.stop_listening()
            self.talker.stop()
            self.cancel = threading.Event()
            self.listening = threading.Thread(target=self.listen, args=(ask.get("id"), not ask.get("quiet"), cfg, self.cancel), daemon=True)
            self.listening.start()
        elif what == "say":
            self.talker.say(int(ask["id"]), str(ask.get("text") or ""), *sound)
        elif what == "end":
            self.talker.end(int(ask["id"]))
        elif what == "stop":
            self.talker.stop()
            stop_speech()  # before the next request, or it would stop that one
        elif what == "deaf":
            self.cancel.set()
        elif what == "look":
            threading.Thread(target=self.look_for_microphone, daemon=True).start()
        elif what == "prepare":
            self.talker.prepare([str(t) for t in ask.get("texts") or []], *sound)

    def stop_listening(self) -> None:
        self.cancel.set()
        if self.listening is not None:
            self.listening.join(timeout=5)

    def listen(self, ident, tone: bool, cfg: dict, cancel: threading.Event) -> None:
        ok, text, ms = False, "", 0
        try:
            if SPEAK_PID_FILE.exists():
                stop_speech()
            self.talker.open_way()
            ok, text, ms = listen(cfg, tone, on_pause=self.talker.open_way, cancel=cancel)
        except Exception as e:
            text = f"The microphone stopped working: {type(e).__name__}: {e}"
            log_vetra_error("jarvis-mic", "LISTEN_CRASH", text)
        self.tell(on="heard", id=ident, ok=ok, text=text if ok else "", error="" if ok else text, duration_ms=ms)
        # A microphone may have been plugged in or out in the meantime; next time nobody waits for that
        if not _RECORDER or time.monotonic() - self.looked > 60:
            threading.Thread(target=self.look_for_microphone, daemon=True).start()


def serve() -> None:
    # Whatever a library prints must not get between the answers
    out, sys.stdout = sys.stdout, sys.stderr
    engine = Engine(out)
    threading.Thread(target=engine.look_for_microphone, daemon=True).start()
    threading.Thread(target=warm_up_whisper, daemon=True).start()
    engine.talker.open_way()
    engine.tell(on="ready")
    for line in sys.stdin:
        try:
            ask = json.loads(line)
        except ValueError:
            continue
        try:
            engine.handle(ask)
        except Exception as e:
            log_vetra_error("jarvis-voice", "SERVE", f"{type(e).__name__}: {e}", str(ask.get("do")))
    engine.cancel.set()
    stop_speech()
    os._exit(0)  # threads of the speech model would keep it alive


# ─── CLI Entrypoint ──────────────────────────────────────────────────────────

def main() -> None:
    parser = argparse.ArgumentParser(description="VetraOS J.A.R.V.I.S. Voice Engine")
    parser.add_argument("--speak", type=str, help="Speak text using streaming EdgeTTS")
    parser.add_argument("--voice", type=str, default=None, help="EdgeTTS neural voice ID or alias")
    parser.add_argument("--rate", type=str, default=None, help="Speech rate e.g. +6%%")
    parser.add_argument("--stop-speech", action="store_true", help="Immediately interrupt speech")
    parser.add_argument("--serve", action="store_true", help="Stay and take requests on stdin (JSON lines), for the Jarvis window")
    parser.add_argument("--listen", action="store_true", help="Record with VAD & transcribe once (JSON)")
    parser.add_argument("--max-sec", type=float, default=None)
    parser.add_argument("--silence-sec", type=float, default=None)
    parser.add_argument("--check-mic", action="store_true", help="Check microphone status (JSON)")
    parser.add_argument("--get-speech-model", action="store_true", help="Download the more accurate speech model (about 490 MB)")
    parser.add_argument("--fix-mic", action="store_true", help="Auto-unmute & configure PipeWire mic (JSON)")
    parser.add_argument("--chime", type=str, choices=["wake", "start", "done", "error"])
    parser.add_argument("--ask", type=str, help="Run one agentic Jarvis turn and speak the answer")
    parser.add_argument("--workspace", type=str, default=None)
    parser.add_argument("--interactive", action="store_true", help="Launch Push-to-Talk Jarvis terminal")
    parser.add_argument("--no-chime", action="store_true", help="With --listen: no sound at the start")
    parser.add_argument("--hands-free", action="store_true", help="Launch Hands-Free wake-word Jarvis")
    args = parser.parse_args()

    if args.serve:
        serve()
        return

    if args.stop_speech:
        stop_speech()
        return

    if args.chime:
        play_chime(args.chime)
        return

    if args.check_mic:
        print(json.dumps(check_microphone()))
        return

    if args.get_speech_model:
        from faster_whisper import download_model

        download_model(BETTER_WHISPER)
        return

    if args.fix_mic:
        print(json.dumps(fix_microphone()))
        return

    if args.speak is not None:
        ok = asyncio.run(speak_streaming(args.speak, voice=args.voice, rate=args.rate))
        sys.exit(0 if ok else 1)

    if args.listen:
        cfg = load_jarvis_cfg()
        # Its own voice must not be in the recording
        if SPEAK_PID_FILE.exists():
            stop_speech()
        limits = {k: v for k, v in (("max_sec", args.max_sec), ("silence_sec", args.silence_sec)) if v}
        # Without the tone it is hands-free mode, where most sounds are not meant for Jarvis
        ok, text, ms = listen(cfg, tone=not args.no_chime, **limits)
        print(json.dumps({"ok": ok, "text": text if ok else "", "error": "" if ok else text, "duration_ms": ms}))
        return

    if args.ask:
        ws = Path(args.workspace) if args.workspace else (Path.home() / "Projects")
        reply, tools_ran, model_tag = run_jarvis_turn(args.ask, ws, [])
        print(json.dumps({"reply": reply, "model": model_tag, "tools": tools_ran}, indent=2))
        asyncio.run(speak_streaming(reply, voice=args.voice, rate=args.rate))
        return

    run_interactive_mode(hands_free=args.hands_free, workspace_str=args.workspace)


if __name__ == "__main__":
    main()
