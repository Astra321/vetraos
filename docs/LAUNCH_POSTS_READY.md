# VetraOS 2.4 — Ready-to-Publish Launch Kit

All owned hubs are live:
- **Website:** https://astra321.github.io/vetraos/
- **GitHub Repo:** https://github.com/Astra321/vetraos
- **Latest Release (v2.4.0):** https://github.com/Astra321/vetraos/releases/tag/v2.4.0
- **Discussions:** https://github.com/Astra321/vetraos/discussions

Below are clean, zero-fluff launch posts tailored to each community's culture, plus 1-click submit links.

---

## 1. Hacker News (`Show HN`) — Best Posted Tue–Thu, 14:00–16:00 UTC

- **1-Click Pre-Filled Submit Link:**
  https://news.ycombinator.com/submitlink?u=https%3A%2F%2Fgithub.com%2FAstra321%2Fvetraos&t=Show+HN%3A+VetraOS+%E2%80%93+800+MB+Rust%2FWayland+Linux+OS+with+a+local%2Bcloud+AI+harness

- **First Comment (paste immediately after submitting):**
  > Hi HN,
  >
  > I built VetraOS because I wanted a minimal Debian Sid + Wayland developer OS (~800 MB idle RAM) that boots on both Legacy BIOS and UEFI machines, runs Windows `.exe` apps via Wine 12 + `/dev/ntsync`, and integrates local and cloud coding agents natively into the desktop instead of browser tabs.
  >
  > A few technical details:
  > - **Native Rust desktop (Iced 0.13 + Wayland):** The floating dock (`koda-bar`), Spotlight/Control Center/Settings (`koda-panel`), file explorer (`vetra-files`, plus `yazi`), dual-boot installer (`vetra-install-gui`), AI Studio (`vetra-ai-studio`), and 60 FPS voice HUD (`vetra-jarvis-hud`) are compiled Rust binaries using `wlr-layer-shell` and `zwlr_foreign_toplevel_manager_v1`.
  > - **Hardened multi-model AI harness:** Connects local Ollama (auto-tuned per GPU via `vetra-hw-detect`—for example, switching to `OLLAMA_VULKAN=1` on NVIDIA drivers <570 to avoid CUDA 12.8 mismatches) alongside Anthropic, Gemini, OpenAI, OpenRouter, and CLI tools. Includes backoff retry + provider failover, declarative JSON plugin tools (`~/.vibeos/harness-plugins/`), loop circuit-breakers, automatic context compaction, `.vetra-staging/` diff approval, and JSONL audit logs.
  > - **Voice + Obsidian memory vault:** `Win+J` opens a mic-reactive HUD using PipeWire `pw-record` + local `faster-whisper` (CPU `int8`) + streaming EdgeTTS. All long-term memories are stored as plain Obsidian Markdown notes with `[[wikilinks]]` in `~/VetraMemory/`.
  > - **1-click OTA updates:** `Settings -> Software Update` takes a Btrfs snapshot first, downloads prebuilt release binaries (`vetraos-bins-amd64.tar.gz`), swaps them atomically, and hot-reloads the shell.
  >
  > Repo: https://github.com/Astra321/vetraos  
  > Website: https://astra321.github.io/vetraos/  
  > Everything is MIT licensed. Feedback on `vetra-hw-detect`, the Rust Wayland shell, or Legacy BIOS installer edge cases is very welcome.

---

## 2. Reddit — `r/rust`

- **1-Click Pre-Filled Submit Link:**
  https://www.reddit.com/r/rust/submit?url=https%3A%2F%2Fgithub.com%2FAstra321%2Fvetraos&title=VetraOS+2.4+%E2%80%93+Building+a+Wayland+desktop+shell%2C+file+explorer%2C+60+FPS+voice+HUD%2C+and+AI+harness+in+Rust+%2B+Iced+0.13

- **Comment:**
  > Sharing a project I've been building: **VetraOS**, a minimal Debian Sid + `labwc` Wayland Linux OS where the desktop shell and core developer apps are built in Rust (`crates/vibe-core`, `crates/vibe-shell`, `crates/vibe-exe`, `crates/vibe-skills`, `crates/vibe-tools`).
  >
  > Highlights for Rust folks:
  > - `koda-bar` / `koda-panel`: `iced_layershell` + `zwlr_foreign_toplevel_manager_v1` window tracking with zero busy-polling (`blocking_dispatch` in a background thread).
  > - `vetra-files`: Native Iced file explorer with live text/code preview, breadcrumbs, and 1-click handoff to `yazi`, VS Code, or Wine 12.
  > - `vetra-jarvis-hud`: Iced `Canvas` 60 FPS Arc-Reactor orb reacting to live PipeWire mic RMS amplitude via `/tmp/vetra-jarvis-state.json`.
  > - `vibe-core`: Provider failover, JSON tool plugins, context compaction, loop circuit-breakers, Obsidian Markdown memory vault (`~/VetraMemory`), and a Btrfs-backed OTA updater.
  >
  > Release builds use `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, and publish `vetraos-bins-amd64.tar.gz` via GitHub Actions. Happy to answer questions or take PRs!

---

## 3. Reddit — `r/LocalLLaMA`

- **1-Click Pre-Filled Submit Link:**
  https://www.reddit.com/r/LocalLLaMA/submit?title=I+built+a+800+MB+Rust%2FWayland+Linux+OS+with+auto-configured+Vulkan%2FCUDA+Ollama%2C+a+60+FPS+Jarvis+voice+HUD%2C+and+an+Obsidian+long-term+memory+vault

- **Body:**
  > I got tired of burning 3–4 GB of RAM on a desktop environment and fighting NVIDIA CUDA mismatches on a 4 GB GTX 1650 just to run local coding models, so I built **VetraOS** (open-source, MIT).
  >
  > What makes it useful for local LLM workflows:
  > - **Automatic GPU tuning (`vetra-hw-detect`):** Detects your GPU & driver on first boot. On NVIDIA drivers `<570` (where newer Ollama builds bundle CUDA 12.8 and fail), it automatically configures `OLLAMA_VULKAN=1` + `OLLAMA_FLASH_ATTENTION=0` so Qwen 2.5 Coder 3B runs cleanly on older GPUs.
  > - **Hybrid local + cloud harness (`vetra-ai-studio`):** Run local Ollama models alongside Anthropic/Gemini/OpenAI/OpenRouter APIs or CLI subscriptions in Chat, Agentic (real files + shell + dev servers), Advisor, or 3-Agent Swarm mode, with automatic context compaction and loop circuit-breakers.
  > - **Voice HUD (`Win+J`):** Uses PipeWire + `faster-whisper` (`int8` on CPU so GPU VRAM stays free for Ollama) + streaming EdgeTTS neural voices.
  > - **Obsidian Memory Vault (`~/VetraMemory`):** Saves facts, preferences, and daily logs as standard Markdown `[[wikilinks]]` and recalls them automatically on every prompt.
  >
  > GitHub: https://github.com/Astra321/vetraos  
  > Site: https://astra321.github.io/vetraos/

---

## 4. Reddit — `r/unixporn` (Post Right After Capturing Fresh v2.4.0 Screenshots!)

- **Title:** `[labwc] Built a Neutral Obsidian Rust + Iced Wayland desktop, native file explorer & 60 FPS voice HUD (~800 MB idle RAM)`
- **Required Details Comment:**
  - **OS:** VetraOS 2.4 (Debian Sid base, open source: https://github.com/Astra321/vetraos)
  - **WM / Compositor:** `labwc` (custom pure `#0A0A0C` Obsidian `themerc-override`)
  - **Dock & Panels:** Custom Rust `koda-bar` + `koda-panel` (`iced_layershell` + `zwlr_foreign_toplevel_manager_v1`)
  - **File Explorer:** Custom Rust `vetra-files` + `yazi`
  - **Terminal:** Alacritty + Starship + `eza` + `bat`
  - **Font:** Inter / Plus Jakarta Sans + JetBrains Mono

---

## 5. X / Twitter Launch Post (Attach a 25–40s Raw Screen Recording!)

- **1-Click Pre-Filled Compose Link:**
  https://twitter.com/intent/tweet?text=I+built+an+open-source+800+MB+Rust+%2B+Wayland+Linux+OS+for+AI+developers.%0A%0A%E2%80%A2+Native+Rust+dock%2C+file+explorer+%26+AI+Studio%0A%E2%80%A2+60+FPS+J.A.R.V.I.S.+voice+HUD+%28Whisper+%2B+EdgeTTS%29%0A%E2%80%A2+Obsidian+long-term+memory+vault%0A%E2%80%A2+Wine+12+.exe+support+%26+1-click+OTA+updates%0A%0AMIT+licensed%3A+https%3A%2F%2Fgithub.com%2FAstra321%2Fvetraos

- **Reply 1 (keep link + interactive site here if attaching video to main tweet):**
  > Live overview & interactive Jarvis Orb preview: https://astra321.github.io/vetraos/  
  > Source code + v2.4.0 prebuilt Rust binaries: https://github.com/Astra321/vetraos

---

## 6. Creator / YouTuber Outreach Email (DistroTube, The Linux Experiment, Chris Titus Tech, NetworkChuck, Matthew Berman)

- **Subject:** `Built an 800 MB Rust + Wayland Linux OS with a native Jarvis HUD & local/cloud AI harness (MIT)`
- **Body:**
  > Hey [Name],
  >
  > I just open-sourced **VetraOS 2.4** — a lightweight (~800 MB idle RAM) Debian Sid + Wayland OS where the dock, Spotlight, file explorer, AI Studio, and a 60 FPS PipeWire/EdgeTTS voice HUD are written in Rust (Iced 0.13). It boots on both Legacy BIOS and UEFI, auto-detects NVIDIA/AMD/Intel GPUs for local Ollama, stores AI long-term memory in an Obsidian Markdown vault (`~/VetraMemory`), runs Windows `.exe` apps via Wine 12 + `ntsync`, and has 1-click Btrfs-backed OTA updates.
  >
  > Repo: https://github.com/Astra321/vetraos  
  > Overview: https://astra321.github.io/vetraos/
  >
  > Thought your audience might get a kick out of tearing it apart or testing it on bare metal/QEMU. Happy to send any build notes if you want to check it out!
  >
  > Best,  
  > Ahmed
