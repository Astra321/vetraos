<div align="center">

<img src="brand/koda-mark.svg" width="96" alt="VetraOS Obsidian Emblem" />

# VetraOS 2.3 (Obsidian)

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
| **Native Rust Smooth Shell** | `koda-bar` + `koda-panel` built on Iced 0.13 + `wlr-layer-shell` + `zwlr_foreign_toplevel_manager_v1` (0% idle CPU, Spotlight 2.0, Control Center, Port Radar, Clipboard Vault, Snip + Tesseract OCR) |
| **Vetra AI Studio (Universal Harness)** | Two-sided persistent chat (`~/.vibeos/ai-sessions/`), **4 modes** (`Chat`, `Agent`, `Advisor`, `3-Agent Swarm`), **Safe Staging** (`.vetra-staging/` preview/apply), connects **Local Ollama** + **Claude / Gemini / OpenAI / OpenRouter / Custom** + **Claude Code / Gemini / Codex CLIs** |
| **Vetra J.A.R.V.I.S. Voice Mode (`Win + J`)** | 60 FPS GPU **Arc-Reactor Visualization HUD** (`vetra-jarvis-hud`), smooth streaming **EdgeTTS** neural voice (`en-GB-RyanNeural`, multilingual EN/AR, Egyptian Arabic), local **`faster-whisper`** STT, PipeWire mic auto-fix, and **Obsidian Long-Term Memory Vault (`~/VetraMemory`)** shared across all local + cloud AI models |
| **1-Click OTA Software Update** | Native **Settings → Software Update** (`Win + I`) & background auto-check timer: pulls latest VetraOS releases from GitHub, creates a **Btrfs Time-Machine safety snapshot**, updates Rust shell/Jarvis/APT/Flatpak, and hot-reloads the desktop with zero reboot |
| **24 Baked-In Offline UI Components** | **Vetra Hub → UI Vault** (`Win + K`): offline React Bits, Shadcn/Radix, and Motion/Obsidian `.tsx` components (`SplitText`, `SpotlightCard`, `TiltedCard`, `FloatingDock`, `CommandPalette`, `BentoGrid`, etc.) with 1-click Copy TSX or Drop to `~/Projects` |
| **200+ Synced AI Coding Skills** | Pre-synced across Antigravity, Claude Code, OpenCode, Aider, Goose, and VS Code |
| **Windows `.exe` Compatibility** | Wine 12 + Linux `/dev/ntsync` + DXVK + double-click `.exe`/`.msi` runner (`vibe-exe`) + safe Windows `C:` bridge |
| **Developer Power Stack** | Offline **DevTools** (JSON/Base64/JWT/UUID), `vetra-db` (1-cmd rootless Podman Postgres/Redis), `vetra-https` (local TLS proxy), `vetra-env` (API secret leak scanner), **Vetra App Store** (1-click Flathub/APT), Node 22/Bun/pnpm, Python/`uv`, OpenJDK 21, Rust |
| **Universal Hardware & Legacy BIOS** | Hybrid **UEFI + Legacy BIOS (MBR)** ISO + automatic `vetra-hw-detect` first-boot driver engine for Intel, AMD, NVIDIA (auto-selecting CUDA vs Vulkan for Ollama), Wi-Fi, Audio, Backlight, and VMs |

---

## Universal Hardware Auto-Detection (`vetra-hw-detect`)

VetraOS is no longer tied to a single laptop—it runs worldwide on older **Legacy BIOS** machines, modern **UEFI** laptops/desktops, and **VMs**:

- **CPU:** Auto-detects Intel (`intel-microcode`) vs AMD (`amd64-microcode`).
- **GPU:** Auto-detects NVIDIA (`nvidia-driver` + `nvidia-vulkan-icd` + `libcuda1`), AMD Radeon (`firmware-amd-graphics` + Mesa Vulkan), Intel Iris/Arc (`firmware-intel-graphics` + VA-API), and VMs (QEMU/VirtualBox/VMware software cursor + guest agents).
- **Local AI GPU Auto-Tuning:** Automatically selects **Vulkan GPU (`OLLAMA_VULKAN=1`)** on NVIDIA `<570` / AMD / Intel GPUs or **CUDA 12.8+** on NVIDIA `570+` so local Qwen/Ollama works out of the box without driver mismatches.
- **Networking, Audio & Display:** Auto-detects Intel `iwlwifi`, MediaTek `mt7921`, Realtek, Qualcomm/Atheros, and Broadcom Wi-Fi; PipeWire + ALSA UCM2 audio; and `intel_backlight` / `amdgpu_bl*` / `nvidia` display brightness.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Win + Space` | Spotlight 2.0 (Apps, Open Windows, `/files`, `?ai`, `=math`, `>cmd`) |
| `Win + Shift + A` | **Vetra AI Studio** (Universal AI Harness & Agentic Swarm) |
| `Win + K` | **Vetra Hub** (Skills, **UI Vault**, Blueprints, **App Store**, **DevTools**, WinBox, Rewind) |
| `Win + A` / `Win + I` | Control Center / VetraOS Settings |
| `Win + Shift + S` / `Print` | Vetra Snip & Vision OCR (Screenshot + Text + AI) |
| `Win + V` | Clipboard Vault & AI Stack-Trace Explainer |
| `Win + Left / Right / Up / D` | Windows-style Window Snapping / Maximize / Show Desktop |
| `Win + L` | Obsidian Glass Lock Screen |
| `Alt + Shift` | Switch Keyboard Language (EN ↔ AR) |

---

## Building From Source

### Build the Rust Desktop Shell & AI Studio
```bash
cargo build --release --workspace
```

### Build the Universal Hybrid UEFI + Legacy BIOS ISO
```bash
docker build -t vetraos-builder -f docker/Dockerfile.builder .
docker run --rm --privileged -v "$PWD:/workspace" vetraos-builder bash /workspace/os/make-iso.sh
# Output: build/vetraos-2.2-universal-amd64.iso
```
Flash `vetraos-2.2-universal-amd64.iso` to any USB drive with **Rufus**, **Ventoy**, or **balenaEtcher** — boots on both **Legacy BIOS** and **UEFI** PCs!

---

## Roadmap & Contributing
See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/MARKETING_PLAYBOOK.md](docs/MARKETING_PLAYBOOK.md). Issues, hardware logs (`/var/log/vetra-hw-detect.log`), UI Vault components, and PRs are warmly welcomed!

## License
MIT © 2026 VetraOS Contributors
