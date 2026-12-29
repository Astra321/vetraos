# VetraOS Open-Source Launch & Marketing Playbook

How open-source OS and developer-tool projects actually go viral—without spending a dollar on ads.

---

## 1. The Golden Rule of Open-Source Marketing (SLC + ORB)
Developers ignore hype, buzzwords, and "revolutionary AI OS" sales copy. They star, share, and install projects that show **real, verifiable engineering** in the first 10 seconds:
1. **Show, don't tell:** A 20-second screen recording of VetraOS booting in 4 seconds, idling at **0.8 GB RAM**, running a **3-Agent Swarm in Vetra AI Studio** that creates a React Bits site + live server, and double-clicking a Windows `.exe` beats 10 paragraphs of copy.
2. **Every rented channel points back to your owned hub (GitHub):** Every Reddit post, Hacker News thread, X video, and YouTube Short links straight to `https://github.com/Astra321/vetraos` so stars, issues, and contributors compound.
3. **Launch repeatedly, not once:** v2.2 ISO launch → "How I built a 50px Wayland dock in pure Rust" post → "24 offline React Bits components baked into an OS" post → "Running Qwen 3B on a 4 GB GTX 1650 via Vulkan" technical breakdown.

---

## 2. Pre-Launch Checklist (Do Before Posting!)
- [ ] Record one crisp **25–40 second 1080p demo video** (use `Win + Shift + R` inside VetraOS!) showing:
  1. Obsidian GRUB Dual-Boot menu → 4s boot into VetraOS (`0.8 GB RAM` visible on dock)
  2. Opening **Vetra AI Studio** (`Win+Shift+A`) in **Swarm Mode** → builds a dark portfolio site + launches `http://localhost:8080` live
  3. Opening **Vetra Hub → UI Vault** (`Win+K`) → 1-click Copy TSX on `SpotlightCard`
  4. Opening **WinBox** / Spotlight `?ai` / Obsidian Lock Screen (`Win+L`)
- [ ] Upload a public **`vetraos-2.2-universal-amd64.iso`** release to GitHub Releases (or SourceForge / Cloudflare R2 if >2 GB — GitHub Releases caps single files at 2 GB, so split or host the ISO on SourceForge/HuggingFace/Cloudflare R2 and link it in the Release notes!).
- [ ] Enable **GitHub Discussions** (for Q&A / hardware compatibility reports) and add GitHub repository topics: `linux`, `rust`, `wayland`, `operating-system`, `ollama`, `ai-agents`, `iced`, `wine`, `developer-tools`.

---

## 3. Launch Week Schedule (Highest-ROI Channels for Dev/OS Projects)

### Day 1 — **Reddit `r/unixporn` + `r/rust`** (Visual Hook + Technical Credibility)
- **`r/unixporn`** (huge traffic — 700k+ members who LOVE custom Wayland shells!):
  - Post your 3–4 best screenshots (`Vetra AI Studio`, `Obsidian Lock Screen`, `Desktop + Smooth Dock`, `GRUB Obsidian Boot Menu`) with a `[labwc]` flair.
  - Title: `[labwc] I built a custom Rust + Iced Wayland desktop & AI-native Linux OS (0.8 GB idle RAM)`
  - Comment immediately with details: Compositor (`labwc`), Bar/Panels (custom Rust `iced_layershell` + `zwlr_foreign_toplevel_manager_v1`), Theme (Obsidian Double-Bezel), Repo link.
- **`r/rust`**:
  - Focus on the Rust engineering: pure-Rust `zwlr_foreign_toplevel_manager_v1` taskbar, Iced 0.13 desktop apps (`vetra-ai-studio`, `vetra-install-gui`), zero-blocking background telemetry, and native agentic tool-calling loop.

### Day 2 — **Hacker News (`Show HN`)** (Highest-Value Developers & Contributors)
- Post between **14:00–16:00 UTC** (Tuesday–Thursday).
- **Title:** `Show HN: VetraOS – Lightweight Rust/Wayland Linux OS with a local+cloud AI harness`
- **First comment (plain, honest, technical — NO marketing fluff):**
  > Hi HN — I built VetraOS because I wanted a fast Debian/Wayland developer OS (~800 MB idle RAM) that boots on both Legacy BIOS and UEFI hardware, runs Windows .exe apps via Wine 12 + ntsync, and treats local+cloud AI agents as a native OS layer instead of a browser tab.
  >
  > The shell (`koda-bar`, `koda-panel`, `vetra-ai-studio`, `vetra-install-gui`) is written in Rust using Iced 0.13 + `wlr-layer-shell` + `zwlr_foreign_toplevel_manager_v1`. The built-in AI Studio connects local Ollama (auto-configured for Vulkan/CUDA per GPU via `vetra-hw-detect`) alongside Claude/Gemini/OpenAI/OpenRouter and CLI subscriptions, with a `.vetra-staging/` diff approval mode and a 3-agent Architect/Builder/Reviewer swarm.
  >
  > Everything is MIT licensed. Would love feedback on the hardware auto-detection script (`vetra-hw-detect`) and Legacy BIOS installer edge cases!

### Day 3 — **`r/LocalLLaMA` + `r/linux`**
- **`r/LocalLLaMA`**: Focus on running **local Qwen 2.5 Coder 3B in Agentic/Swarm mode on a 4 GB GTX 1650** (and how `vetra-hw-detect` automatically switches Ollama to Vulkan on NVIDIA <570 drivers so users never hit CUDA 12.8 mismatches!).
- **`r/linux` / `r/linuxmasterrace`**: Focus on the **Universal Hardware Auto-Detect**, **Legacy BIOS + UEFI hybrid boot**, **Btrfs `zstd:3` Time-Machine snapshots**, and **800 MB idle RAM**.

### Day 4 — **X (Twitter) + YouTube Shorts / TikTok / LinkedIn**
- Post the 30-second demo video directly as native video (never just a link — put the GitHub link in the first reply!).
- Hook line (first 2 seconds on screen): *"I built a lightweight Rust + Linux OS for vibe coders that runs on 800 MB RAM, runs Windows .exe apps, and has a built-in multi-agent AI Studio."*
- Tag/reply to open-source Linux & AI YouTubers (e.g. **DistroTube**, **The Linux Experiment**, **NetworkChuck**, **Fireship**, **Chris Titus Tech**, **Matthew Berman**) with a 2-sentence DM/comment and the ISO download link — ONE review video from a Linux/dev creator can bring 5,000–50,000 users overnight!

### Day 5 — **Product Hunt & Dev.to / Hashnode Technical Post**
- Write a short build-in-public story on **Dev.to**: *"How I built VetraOS from scratch in Rust + Debian Sid (and every hardware bug I hit along the way)"*.
- Launch on **Product Hunt** once you have 100+ GitHub stars and real community screenshots/testimonials from Days 1–4.

---

## 4. Ongoing Growth Loops (Compounding Open-Source Momentum)
1. **Hardware Compatibility Wall in README:** Invite users to submit a 1-line PR adding their laptop model (`Tested on ThinkPad T480`, `ASUS TUF A15`, `MacBook Pro 2015`) — people love seeing their hardware listed and share it.
2. **Community UI Vault PRs:** Let frontend devs submit their favorite React/Tailwind components to `os/build-ui-vault.py` — every contributor shares their merged PR on X/LinkedIn.
3. **Discord / GitHub Discussions:** Link a simple GitHub Discussions tab right at the top of the README so early testers become repeat contributors.
