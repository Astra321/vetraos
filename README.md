<div align="center">

<img src="brand/koda-mark.svg" width="96" alt="VetraOS Obsidian Emblem" />

# VetraOS (Obsidian)

**An ultra-lightweight (~800 MB idle RAM) Rust-powered Linux OS for AI-native developers — with a Neutral Obsidian desktop UI, 60 FPS J.A.R.V.I.S. Voice HUD + EdgeTTS, Obsidian Long-Term Memory Vault (`~/VetraMemory`), Universal Multi-Model AI Harness, 24 offline React UI components, Wine 12 `.exe` support, 1-Click OTA Updates, and Legacy BIOS + UEFI hardware auto-detection.**

[![License: MIT](https://img.shields.io/badge/License-MIT-38bdf8.svg)](LICENSE)
[![Rust CI](https://github.com/Astra321/vetraos/actions/workflows/ci.yml/badge.svg)](https://github.com/Astra321/vetraos/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Astra321/vetraos?color=34d399)](https://github.com/Astra321/vetraos/releases/latest)
[![Boot](https://img.shields.io/badge/Boot-UEFI%20%2B%20Legacy%20BIOS-a78bfa.svg)](os/make-iso.sh)

</div>

---

## Screenshots

### Vetra AI Studio — Universal Multi-Model Harness & Agentic Swarm
![Vetra AI Studio](docs/screenshots/vetra-ai-studio.png)

### Native Dual-Boot Setup Wizard & Obsidian Lock Screen
| Dual-Boot NVMe Installer | Obsidian Glass Lock Screen |
| :---: | :---: |
| ![Installer](docs/screenshots/vetra-installer.png) | ![Lock Screen](docs/screenshots/vetra-lock.png) |

---

## Why VetraOS?

Most developer Linux distros ship empty, burn 2–4 GB of RAM at idle, and leave you spending a weekend configuring GPU drivers, Wayland bars, Wi-Fi, audio, Wine, local LLMs, and coding agent skills.

**VetraOS boots straight into a ~800 MB idle Obsidian Wayland desktop built in Rust**, ready to build and ship code immediately:

| Pillar | What Ships Built-In |
| :--- | :--- |
| **Native Rust Smooth Shell** | `koda-bar` + `koda-panel` built on Iced 0.13 + `wlr-layer-shell` + `zwlr_foreign_toplevel_manager_v1` (Spotlight, Control Center, Port Radar, Clipboard Vault, Snip + Tesseract OCR) |
| **Vetra AI Studio (Universal Harness)** | Two-sided persistent chat (`~/.vibeos/ai-sessions/`), **4 modes** (`Chat`, `Agent`, `Advisor`, `3-Agent Swarm`), **Safe Staging** (see each change, then apply it), connects **Local Ollama** + **Claude / Gemini / OpenAI / OpenRouter / Custom** + **Claude Code / Gemini / Codex CLIs** |
| **Vetra J.A.R.V.I.S. Voice Mode (`Win + J`)** | an amber **hologram** that moves with the voice (`vetra-jarvis-hud`), spoken control of the computer without waiting for a model (volume, brightness, music, programs, reminders, weather, systems check, "what is on my screen?"), smooth streaming **EdgeTTS** neural voice (`en-GB-RyanNeural`, multilingual EN/AR, Egyptian Arabic) that starts while the answer is still being written, a small model for conversation and the big one for work, a memory that survives restarts, local **`faster-whisper`** STT, PipeWire mic auto-fix, and **Obsidian Long-Term Memory Vault (`~/VetraMemory`)** shared across all local + cloud AI models |
| **1-Click OTA Software Update** | Native **Settings → Software Update** (`Win + I`) & background auto-check timer: pulls the latest VetraOS version from GitHub (prebuilt programs are checked against their SHA-256), keeps the replaced files for `vetra-update --rollback`, saves a checkpoint of `~/Projects`, updates APT and Flatpak apps, and reloads the desktop without a reboot |
| **24 Baked-In Offline UI Components** | **Vetra Hub → UI Vault** (`Win + K`): offline React Bits, Shadcn/Radix, and Motion/Obsidian `.tsx` components (`SplitText`, `SpotlightCard`, `TiltedCard`, `FloatingDock`, `CommandPalette`, `BentoGrid`, etc.) with 1-click Copy TSX or Drop to `~/Projects` |
| **Synced AI Coding Skills** | One skills folder, shared by Antigravity, Claude Code, OpenCode, Aider, Goose, and VS Code |
| **Windows `.exe` Compatibility** | Wine 12 + Linux `/dev/ntsync` + DXVK + double-click `.exe`/`.msi` runner (`vibe-exe`) + safe Windows `C:` bridge |
| **Developer Power Stack** | Offline **DevTools** (JSON/Base64/JWT/UUID), `vetra-db` (1-cmd rootless Podman Postgres/Redis), `vetra-https` (local TLS proxy), `vetra-env` (API secret leak scanner), **Vetra App Store** (1-click Flathub/APT), Node 22/Bun/pnpm, Python/`uv`, OpenJDK 21 |
| **Universal Hardware & Legacy BIOS** | Hybrid **UEFI + Legacy BIOS (MBR)** ISO + automatic `vetra-hw-detect` first-boot driver engine for Intel, AMD, NVIDIA (auto-selecting CUDA vs Vulkan for Ollama), Wi-Fi, Audio, Backlight, and VMs |

---

## Universal Hardware Auto-Detection (`vetra-hw-detect`)

VetraOS is no longer tied to a single laptop—it runs worldwide on older **Legacy BIOS** machines, modern **UEFI** laptops/desktops, and **VMs**:

> Installing on a computer that starts in **Legacy BIOS** mode has not been tested yet. The live system starts there; for an installation, use UEFI mode where the computer has it.

- **CPU:** Auto-detects Intel (`intel-microcode`) vs AMD (`amd64-microcode`).
- **GPU:** Auto-detects NVIDIA (`nvidia-driver` + `nvidia-vulkan-icd` + `libcuda1`), AMD Radeon (`firmware-amd-graphics` + Mesa Vulkan), Intel Iris/Arc (`firmware-intel-graphics` + VA-API), and VMs (QEMU/VirtualBox/VMware software cursor + guest agents).
- **Local AI GPU Auto-Tuning:** Automatically selects **Vulkan GPU (`OLLAMA_VULKAN=1`)** on NVIDIA `<570` / AMD / Intel GPUs or **CUDA 12.8+** on NVIDIA `570+` so local Qwen/Ollama works out of the box without driver mismatches.
- **Networking, Audio & Display:** Auto-detects Intel `iwlwifi`, MediaTek `mt7921`, Realtek, Qualcomm/Atheros, and Broadcom Wi-Fi; PipeWire + ALSA UCM2 audio; and `intel_backlight` / `amdgpu_bl*` / `nvidia` display brightness.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Win + Space` | Spotlight (Apps, Open Windows, `/files`, `?ai`, `=math`, `>cmd`) |
| `Win + Shift + A` | **Vetra AI Studio** (Universal AI Harness & Agentic Swarm) |
| `Win + K` | **Vetra Hub** (Skills, **UI Vault**, Blueprints, **App Store**, **DevTools**, WinBox, Rewind) |
| `Win + A` / `Win + I` | Control Center / VetraOS Settings |
| `Win + Shift + S` / `Print` | Vetra Snip & Vision OCR (Screenshot + Text + AI) |
| `Win + V` | Clipboard Vault & AI Stack-Trace Explainer |
| `Win + Left / Right / Up / D` | Windows-style Window Snapping / Maximize / Show Desktop |
| `Win + L` | Obsidian Glass Lock Screen |
| `Alt + Shift` | Switch Keyboard Language (EN ↔ AR) |

---

## Privacy

Errors are recorded only on your computer, and nothing is sent on its own. **Settings → System & Install → Read a Report** shows you the exact text, with keys and personal paths removed. Only if you send it does it become a **public** issue in this repository.

---

## If Something Goes Wrong

| Problem | What to do |
| :--- | :--- |
| An update broke something | **Settings → Software Update → Go Back to Before an Update**, or pick a saved state in the start menu. Your files stay. Needs an installation on Btrfs with the start menu of this version |
| Only the VetraOS programs misbehave | `vetra-update --rollback` |
| Windows removed the VetraOS start menu | Start the USB stick and open **Repair VetraOS Start-up** |
| You want VetraOS gone | Open **Remove VetraOS from This Computer**: the computer then starts Windows, and you delete the VetraOS partition in Windows' Disk Management |

---

## Building From Source

### Build the Rust Desktop Shell & AI Studio
```bash
cargo build --release --locked --workspace
```

### Build the Universal Hybrid UEFI + Legacy BIOS ISO
```bash
docker build -t vetraos-builder -f docker/Dockerfile.builder .
docker run --rm --privileged -v "$PWD:/workspace" vetraos-builder bash /workspace/os/make-iso.sh
# Output: build/vetraos-<version>-universal-amd64.iso
```
Flash `vetraos-<version>-universal-amd64.iso` to any USB drive with **Rufus**, **Ventoy**, or **balenaEtcher** — boots on both **Legacy BIOS** and **UEFI** PCs!

### Run the Tests
```bash
cargo test --workspace --locked
for t in installer_guards updater_rollback desktop_helpers; do bash tests/$t.sh; done
for t in report_scrubbing report_preview jarvis_engine; do python3 tests/$t.py; done
bash tests/gui/smoke.sh target/debug             # opens every program on an invisible screen
bash tests/sandbox.sh target/debug/vibe-box      # what an AI agent's command can reach
python3 tests/vm/install_test.py build/*.iso     # installs the ISO in a virtual machine
```

---

## Roadmap & Contributing
See the [roadmap](docs/ROADMAP.md), [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/MARKETING_PLAYBOOK.md](docs/MARKETING_PLAYBOOK.md). Issues, hardware logs (`/var/log/vetra-hw-detect.log`), UI Vault components, and PRs are warmly welcomed!

## License
MIT © 2026 VetraOS Contributors
