# VetraOS 2.2 (Obsidian) — Complete Project & Context Handoff for Antigravity on VetraOS

> **READ THIS FIRST** when continuing VetraOS development natively inside **Antigravity on VetraOS 2.2**. You are now running directly on bare-metal persistent Linux NVMe — you can edit Rust code, run `cargo build --release`, copy binaries straight to `/usr/local/bin/`, and reload `koda-bar`/`koda-panel`/`vetra-ai-studio` live in seconds without Docker or rebooting!

---

## 1. Hardware & Disk Layout (ASUS TUF Gaming A15 `FA506IHRB`)
- **CPU / iGPU:** AMD Ryzen 5 4600H (Renoir, `eDP-1` 144Hz internal panel, `amdgpu_bl*` backlight)
- **dGPU:** NVIDIA GeForce GTX 1650 (4 GB VRAM, driver `550.163.01-7` DKMS + `nvidia-vulkan-icd` + `libcuda1`; note Ollama `0.40.26` ships CUDA 12.8/13 so use `OLLAMA_VULKAN=1` + `OLLAMA_FLASH_ATTENTION=0` via `scripts/fix-ollama-gtx1650.sh` for full GTX 1650 Vulkan GPU acceleration!)
- **Wi-Fi / Bluetooth:** MediaTek MT7921 (`mt7921e` + `btusb`, `wifi.powersave=2`)
- **Audio:** Realtek ALC256 (`alsa-ucm-conf` + `pipewire` / `pipewire-pulse` / `wireplumber` + `vetra-audio-init` / `vetra-audio-fix`)
- **RAM:** 16 GB + 8 GB `zram` (zstd) + tuned `earlyoom` (protects `ollama`, `labwc`, `koda-bar`)
- **NVMe (`SAMSUNG MZVLQ512HBLU-00B00`, 476.9 GB GPT):**
  - `/dev/nvme0n1p1` (0.3 GB FAT32, UUID `7C3C-C9B5`): UEFI EFI System Partition (`/boot/efi`)
    - `\EFI\VetraOS\grubx64.efi` — Obsidian Glass themed standalone UEFI GRUB2 Dual-Boot menu (VetraOS 2.2 + Windows 11 + BIOS)
    - `\EFI\VetraOS\vmlinuz` & `\EFI\VetraOS\initrd.img` — NVMe kernel & initrd
    - `\EFI\Microsoft\Boot\bootmgfw.efi` — Untouched Windows 11 Boot Manager
  - `/dev/nvme0n1p3` (453.6 GB NTFS): Windows 11 `C:` (read/access safely via `koda-winbridge open` → `~/Windows-C`)
  - `/dev/nvme0n1p5` (22.0 GB Btrfs, UUID `328f5242-1783-4166-a4e2-2127e09dbb0d`): **Live Persistent VetraOS 2.2** (`subvol=@` → `/`, `subvol=@home` → `/home`, `subvol=@snapshots` → `/.snapshots`, mounted `compress-force=zstd:3,noatime`)

---

## 2. Architecture & Source Code Map (`~/Projects/VetraOS`)
- **`crates/vibe-core/src/`** — Shared Rust OS core library:
  - `agent.rs` — Persistent session store (`~/.vibeos/ai-sessions/`), Ollama `/api/chat` + multi-provider agentic tool loop (`list_files`, `read_file`, `write_file`, `edit_file`, `delete_file`, `run_command`, `start_server`, `stop_server`, `open_url`), staging workflow (`~/.vibeos/staging/`, diff and apply), **Advisor Mode**, and **3-Agent Swarm** (`Architect → Builder → Reviewer`).
  - `harness.rs` — Universal AI Account Harness (`~/.vibeos/ai-harness.json`, `chmod 600` + `~/.vibeos/ai-env.sh`): Ollama + Anthropic + Gemini + OpenAI + OpenRouter + Custom OpenAI + Claude Code / Gemini / Codex Subscription CLIs.
  - `ai_monitor.rs` — Live Ollama `/api/ps` + `/api/tags` & API key status monitor.
  - `system_controls.rs` — PipeWire volume, `vetra-brightness` (`amdgpu_bl*`), Wi-Fi (`nmcli` auto-save `psk-flags=0` & `autoconnect=yes`), `wlr-randr` displays, Spotlight `?ai` / `/files`, battery, Focus Mode.
  - `ui_vault.rs` — Loads 24 baked-in offline React Bits / Shadcn / Motion TSX components from `/usr/share/vibeos/ui-vault/components.json`.
  - `commands.rs` — What Jarvis does by itself without a model: `understand()` (whole sentences only, otherwise the model gets them) and `carry_out()`. Switching off needs a press on the screen; models get only what `allowed_for_models()` lets through. Reminders are `systemd-run --user` timers named `vetra-reminder-<time>-<ms>`, each also a file in `~/.vibeos/reminders/`: `koda-desktop-start` sets them again after a restart (`--restore-reminders`) and Jarvis tells which ones were due while the computer was off. Weather comes from open-meteo.com, only on request.
  - `talk.rs` — Conversation with Jarvis: a small model talks (setting `talk_model`: `auto`, `same` or the name of a local model) and hands over to the model of the chat with the word WORK. What is sent is only ever added to: a changed start costs a local model about 3.5 s. `is_work()` finds plain work without asking. After changing the wording, run `cargo test -p vibe-core --lib live_ -- --ignored --nocapture` with Ollama running: `live_conversation` counts right hand-overs, `live_memory` what Jarvis knows after a restart.
  - `lookback.rs` — Memory over sessions and restarts, read from `~/VetraMemory`: `summary()` at the start of a conversation, `about()` for one question, `forget()`.
  - `voice.rs` — Talks to `jarvis_engine.py --serve`, which the Jarvis window keeps running, in JSON lines. Without it, one program per sentence as before.
  - `devtools.rs` — Offline JSON formatter/minifier, Base64, JWT decoder, UUID v4, Unix timestamp.
  - `apps.rs`, `blueprints.rs`, `clipboard.rs`, `ports.rs`, `skills.rs`, `telemetry.rs`.
- **`crates/vibe-shell/src/`** — Native Wayland Iced 0.13 GUI suite (`wlr-layer-shell` + desktop apps):
  - `bar.rs` (`koda-bar`) — 50px floating Obsidian Smooth dock with `zwlr_foreign_toplevel_manager_v1` (`toplevels.rs`) focus/unminimize/minimize toggling, cursor-anchored right-click menus, telemetry, battery, Focus timer, Snip trigger.
  - `panel.rs` (`koda-panel`) — Spotlight 2.0 (`start`), Control Center 2.0 (`qs`), VetraOS Settings (`settings`), Vetra Hub (`hub`: `Skills | UI Vault | Blueprints | Store | DevTools | WinBox | Rewind`), Port Radar (`ports`), AI Radar (`ai`), Clipboard Vault (`clip`), Win+X (`winx`), Snip+OCR (`snip`), Hardware OSD (`osd`).
  - `ai_studio.rs` (`vetra-ai-studio`) — Full two-sided persistent chat & Universal AI Harness (`Chat | Agent | Advisor | Swarm`, `Staging` preview/apply tray, `Accounts` connector, `Live Servers`).
  - `installer_gui.rs` (`vetra-install-gui`) — 5-step graphical installer.
  - Views are apart from the logic: `panel_shell.rs`, `panel_settings.rs`, `panel_hub.rs`, `panel_desktop.rs` (parts of `koda-panel`), `studio_view.rs`, `files_view.rs`, `hud_view.rs`, `installer_view.rs`.
  - `jarvis_hud.rs`, `hud_view.rs`, `jarvis_orb.rs` (`vetra-jarvis-hud`) — the Jarvis window and its hologram. Also started without a window: `--remind TEXT` (by systemd when a reminder is due), `--restore-reminders` (at login), `--do TEXT`, `--do-for-model TEXT` and `--recall TEXT` (by `jarvis_engine.py`, answer in JSON).
  - `theme.rs` (colours, sizes, control styles), `ui.rs` (shared pieces), `glyphs.rs` (icon font, built by `scripts/build-icon-font.py`). Rules: `docs/DESIGN.md`.
- **`os/mkosi.extra/usr/local/bin/`** — Key OS helper scripts:
  - `koda-desktop-start`, `koda-lock` (frosted Obsidian `swaylock` with `--indicator-idle-visible`), `koda-osd`, `vetra-brightness`, `vetra-audio-init`, `vetra-ollama-chat`, `vetra-update`, `vetra-db`, `vetra-https`, `vetra-env`, `vetra-gparted`, `koda-installer`.

---

## 3. Fast Native Development Loop Inside VetraOS 2.2 (No Docker Needed!)
Once `~/Projects/VetraOS` is synced, you can modify and hot-deploy any OS binary directly on VetraOS in seconds:
```bash
cd ~/Projects/VetraOS
cargo build --release -p vibe-shell --bin koda-bar --bin koda-panel --bin vetra-ai-studio
sudo cp target/release/koda-bar target/release/koda-panel target/release/vetra-ai-studio /usr/local/bin/
pkill -x koda-bar; nohup /usr/local/bin/koda-bar >"$XDG_RUNTIME_DIR/koda-bar.log" 2>&1 &
```
To update the GRUB bootloader directly from inside VetraOS:
```bash
sudo bash ~/Projects/VetraOS/os/build-nvme-grub.sh
sudo cp ~/Projects/VetraOS/build/vetra-nvme/grubx64.efi /boot/efi/EFI/VetraOS/grubx64.efi
```

---

## 4. Known Preferences & Rules
- **Brand:** Always **VetraOS 2.2 (Obsidian)** (never KodaOS in user-facing UI/text; keep internal binary names `koda-bar`/`koda-panel` compatible).
- **Design System:** `docs/DESIGN.md`. Icons from the icon font, no emoji. Zero blocking I/O in `panel.rs`/`bar.rs` UI threads.
- **Safety:** NEVER modify Windows `C:` NTFS (`/dev/nvme0n1p3`) or `/boot/efi/EFI/Microsoft/`.
- **Installed AI & Dev Stack:** Antigravity, Claude Desktop, VS Code, Zed, Chromium, Thunar, Alacritty, Wine 12 + `/dev/ntsync`, Node 22/Bun/pnpm, Python 3/`uv`, OpenJDK 21, Ollama + GTX 1650 CUDA (`qwen2.5-coder:1.5b`/`3b` recommended for 4 GB VRAM), Podman, Tailscale, 200+ synced skills + 24 offline React Bits UI Vault components.
