# VetraOS roadmap: what is missing and how to build it

Written after the audit of version 2.7.1 (December 2026). The "Today" lines describe version 2.7.1, before this work.

**State on 31 December 2026:** of 42 items, 26 are built, 8 are partly built and 8 are not built. Each item says what is still untested.

**How to use it.** Do the phases in order: each one makes the next safer. Inside a phase the items are independent unless "Needs" says otherwise. Before starting an item marked **L**, write a separate detailed plan for it in `docs/superpowers/plans/`.

**Size:** S = one or two files. M = one component and its tests. L = a new component, or a change across several.

**Rules for every item**
- The name people see is VetraOS. Internal names (`koda-bar`, `koda-panel`, `vibe-core`) stay.
- No blocking work on the UI threads of `panel.rs` and `bar.rs`: use `spawn_bg`.
- Never write to the Windows partition or to `EFI/Microsoft`.
- An action that cannot be undone needs a second press, and a failure is shown, never hidden.
- Every screen follows [DESIGN.md](DESIGN.md).
- Tests go in the crate, or in `tests/` for scripts. CI runs both.

## Overview

| Phase | Result | Items |
|---|---|---|
| 0. Prove it works | Install, update and desktop are tested on real Linux, automatically | 0.1–0.4 |
| 1. Safe to install and trust | Other people can install it without risk to their data | 1.1–1.8 |
| 2. A complete daily desktop | No terminal needed for ordinary tasks | 2.1–2.12 |
| 3. AI you can supervise | You see, approve and stop what the agent does | 3.1–3.9 |
| 4. Developer tools that deliver | Blueprints, stacks and ports work as described | 4.1–4.5 |
| 5. Public release | A download that anyone can verify and update | 5.1–5.4 |

**If you only do five things:** 0.1, 1.1, 1.2, 2.1 and 3.1.

---

## Phase 0: Prove it works

Before this work, no test had ever booted an image, installed one or run an update from start to finish. The tests below exist now. They were run in a virtual machine with an old ISO; a run with a newly built ISO is the next step.

### 0.1 Boot and install test in a virtual machine (L)
- **Status: Built.** `tests/vm/install_test.py`. Its steps were done by hand in a virtual machine (UEFI, Btrfs, an older ISO with today's installer): Windows' files were identical afterwards. Still to do on a new ISO: the script as a whole, Legacy BIOS, ext4, a kernel update followed by a restart, and the real `grub-mkstandalone`.
- **Today:** `tests/installer_guards.sh` checks only the refusals of `koda-installer`, on simulated disks.
- **Build:** `tests/vm/install.sh`: QEMU with OVMF, a 64 GB disk holding a fake EFI partition (with a file in `EFI/Microsoft`) and an NTFS partition. Boot the ISO, run `koda-installer --auto` over the serial console, restart from the disk.
- **Done when:** the installed system reaches the desktop and `systemctl --failed` is empty; the NTFS partition and `EFI/Microsoft` have the same checksums as before; a second run in Legacy BIOS mode also boots.

### 0.2 ISO build in CI (M)
- **Status: Built.** `.github/workflows/iso.yml`. It has never run yet.
- **Today:** `ci.yml` checks code and scripts. Nobody notices when a Debian Sid package is renamed until someone builds an ISO.
- **Build:** `.github/workflows/iso.yml`, weekly and on demand: `docker/Dockerfile.builder`, then `os/make-iso.sh`, then upload the result.
- **Done when:** the job fails if `mkosi.postinst.chroot` reports anything in its `skipped` list, and 0.1 runs on the ISO it built.

### 0.3 Update test (M)
- **Status: Built.** `tests/vm/update_inside.sh`: broken download, update, snapshot and rollback pass in a virtual machine.
- **Today:** `tests/updater_rollback.sh` covers installing and restoring files, not the whole update.
- **Build:** in the VM from 0.1, install the previous release, run `vetra-update --apply`, then `vetra-update --rollback`.
- **Done when:** the version shown changes and changes back, and cutting the network in the middle leaves the old version working.

### 0.4 Screen tests for the desktop programs (M)
- **Status: Built.** `tests/gui/smoke.sh`: 22 screens pass in a virtual machine. The CI job `desktop` has never run yet.
- **Today:** none of the Iced programs has a test that opens it.
- **Build:** `tests/gui/smoke.sh`: labwc with the headless wlroots backend and the `pixman` renderer; open each panel mode, take a picture with `grim`.
- **Done when:** a program that stops, or an empty picture, fails CI.

---

## Phase 1: Safe to install and trust

### 1.1 Replace unlimited `sudo` with a small root helper (L)
- **Status: Not built.** Best done next: 2.6 and 2.8 wait for it.
- **Today:** the account may do anything as root without a password (`mkosi.postinst.chroot:53`, `koda-installer:321`). Any program, including an AI agent's command, can take over the computer. It cannot simply be removed: updates, GParted and the Windows drive depend on it.
- **Build:** a new crate `vetra-helper`, started through D-Bus and polkit, with fixed actions and no free text: `apply_update`, `rollback_update`, `install_apt(package)`, `mount_windows`, `set_time_zone`, `set_hostname`, `set_password`. Move the callers over one at a time, then change the `sudo` rule to ask for a password.
- **Done when:** `sudo -n true` fails for the user, all callers still work, and a package name such as `x; rm -rf /` is rejected by a unit test.
- **Blocks:** 2.6, 2.8.

### 1.2 Choice of disk encryption, and a BitLocker warning (L)
- **Status: Partly built.** The BitLocker page is there. Encryption of the VetraOS partition is not.
- **Today:** the root partition is never encrypted. BitLocker partitions are protected from being chosen, but the person is not told that changing the boot order can make Windows ask for the recovery key.
- **Build:** a LUKS2 option in `koda-installer` and `installer_gui.rs`, with an unlock prompt at start-up (Plymouth). A page that must be confirmed when `lsblk` reports `BitLocker`: "Have your recovery key ready."
- **Done when:** 0.1 passes with encryption on, and the BitLocker page appears in a test with a BitLocker header.

### 1.3 Secure Boot (L)
- **Status: Not built.** Needs your decision about the kernel (below).
- **Today:** there is no signing in `make-iso.sh` or `koda-installer`; Secure Boot must be turned off first, which most people will not manage.
- **Build:** Debian's signed `shim`, GRUB and kernel for the ISO and the installed system. The NVIDIA module needs its own key: `mokutil` enrolment with a guided page.
- **Done when:** 0.1 passes with OVMF Secure Boot keys enrolled.
- **Decide first:** whether the ISO may use Debian's stock kernel. Signing a custom one requires a Microsoft-signed shim, which takes an application process.

### 1.4 Boot files that fit a small EFI partition (M)
- **Status: Built.** `vetra-boot-setup`: 16 MB on the EFI partition are enough. Existing installations change over with "Repair VetraOS Start-up", which also works without the USB stick. A second VetraOS on the same computer stays in the menu. `grub-mkstandalone` itself was replaced by a stand-in in the test, because the old ISO lacks its files.
- **Today:** kernel and initrd are copied to the EFI partition, and the installer refuses when they do not fit (`koda-installer:193-196`). Windows creates 100 MB partitions, so many computers are refused.
- **Build:** keep only GRUB on the EFI partition and load the kernel from `/boot` on the root partition. With 1.2, use a small separate `/boot`.
- **Done when:** 0.1 passes with a 100 MB EFI partition that has 60 MB free.

### 1.5 Real system snapshots (L)
- **Status: Built.** `vetra-snapshot`, the start menu and Settings. Only for installations made or repaired with the new start menu, on Btrfs. The states are writable, and at most three are kept: the oldest ones make room when less than 3 GB are free.
- **Today:** `vetra-update` saves the VetraOS files it replaces, and a checkpoint of `~/Projects`. A bad Debian package update cannot be undone.
- **Build:** Btrfs subvolumes `@` and `@home` in the installer; a read-only snapshot of `@` before each update; the last three in the GRUB menu; "Go back to before the update" in Settings.
- **Done when:** after a deliberately broken package, the previous state starts from GRUB and `/home` is unchanged.
- **Needs:** 0.1.

### 1.6 Signed updates and release channels (M)
- **Status: Built.** With `ssh-keygen` instead of `minisign`, which the image already has. Waits for the signing key: see `docs/RELEASING.md`.
- **Today:** updates follow every commit on `main`. The SHA-256 file comes from the same place as the download, so it detects damage, not a taken-over account.
- **Build:** sign `SHA256SUMS` in `release-ota.yml` with `minisign`, with the public key in the image; channels `stable` (tags, the default) and `edge` (`main`) in `updater.json`.
- **Done when:** a changed archive or a wrong signature is refused in `tests/updater_rollback.sh`, and a new commit without a tag is not offered on `stable`.

### 1.7 Wi-Fi password not visible to other programs (S)
- **Status: Not built.** Needs a computer with Wi-Fi hardware to try it on.
- **Today:** `connect_wifi_with_password` in `system_controls.rs` passes it to `nmcli` as an argument, visible for a moment in the process list. Left as it is because a change must be tried on real Wi-Fi hardware.
- **Build:** NetworkManager's D-Bus interface through the `zbus` crate (`AddAndActivateConnection2`).
- **Done when:** connecting works for new, saved and changed passwords, and the password never appears in `/proc/*/cmdline`.

### 1.8 Private control files (S)
- **Status: Built.**
- **Today:** dock and panel exchange commands through fixed names in `/tmp` (`bar.rs:32-35`, `panel.rs:60-63`), and so do the updater, the focus timer and the server list. Another account could read or replace them.
- **Build:** `vibe_core::runtime_path(name: &str) -> PathBuf` using `$XDG_RUNTIME_DIR`; use it on the Rust side, in the scripts and in `jarvis_engine.py` in the same change.
- **Done when:** `grep -rn '"/tmp/' crates` finds only the fallback, and dock, panel and focus mode work in 0.4.

---

## Phase 2: A complete daily desktop

### 2.1 File manager (L)
- **Status: Built.**
- **Today:** `files.rs` opens, creates folders, previews and moves to the trash. It cannot copy, move, rename, select several files, show or empty the trash, or show USB drives.
- **Build:** `crates/vibe-core/src/fileops.rs` with `copy`, `move_to`, `rename` and `list_mounts`, each with progress and cancel. In the UI: Ctrl/Shift selection, Ctrl+C/X/V, F2, a trash view with "Restore", drives in the side list with "Eject".
- **Done when:** unit tests cover a name that already exists (ask, never overwrite silently), copying a folder into itself, a full disk (no partial file remains) and links.

### 2.2 Notification centre (M)
- **Status: Built.** Not tried with the real `mako`.
- **Today:** messages from `mako` disappear and cannot be read again.
- **Build:** a panel mode `notifications` that reads `makoctl history -j`; a button in the dock with a count; "Do not disturb" linked to focus mode.
- **Done when:** a missed message is still there later, and "Clear all" empties the list.

### 2.3 System tray and calendar (M)
- **Status: Partly built.** The calendar is there. Tray icons are not.
- **Today:** programs with a tray icon (Discord, Steam, VPN clients) have nowhere to show it, and the clock opens nothing.
- **Build:** a `StatusNotifierHost` in `koda-bar` with the `system-tray` crate; a month view when the clock is pressed.
- **Done when:** Steam can be opened again from its tray icon after its window was closed.

### 2.4 Log out, suspend and screen off (S)
- **Status: Built.** Not tried on real hardware.
- **Today:** the panel offers only lock, reboot and power off. The screen dims at 15 minutes and locks at 20, but never switches off.
- **Build:** "Suspend" (`systemctl suspend`) and "Log out" (`labwc --exit`) next to the present buttons, with the same second press; `wlopm --off '*'` in `koda-desktop-start`.
- **Done when:** suspend locks first, and the screen switches off after the lock and returns on a key press.

### 2.5 Login screen (M)
- **Status: Partly built.** New installations ask for the password at the start (text screen). `greetd` is not built.
- **Today:** the computer signs in by itself on `tty1` (`koda-installer:327`). Anyone who starts it reaches the desktop.
- **Build:** `greetd` with a greeter in the VetraOS style; "Sign in automatically" becomes a choice in the installer, off by default.
- **Done when:** a wrong password is refused, and the desktop still starts after `koda-bar` fails.

### 2.6 Settings that need no terminal (L)
- **Status: Partly built.** Sound, keyboard, mouse and touchpad, time zone and default programs. Language, users, password and printers are missing (they need 1.1).
- **Today:** the tabs are Display, Network, Power, Shortcuts, WinBox, System and Update. Missing: keyboard layouts (fixed to English and Arabic in `vibe-session/src/main.rs:76`), sound devices, mouse and touchpad, time zone, language, users and password, default programs, printers.
- **Build:** one tab at a time in this order: Sound (`wpctl`), Keyboard, Mouse, Date and language, Default programs (`xdg-mime`), Users, Printers (CUPS). The tabs are in `panel_settings.rs`.
- **Done when:** each setting survives a restart.
- **Needs:** 1.1 for time zone, users and printers.

### 2.7 Display settings that last and cannot lock you out (S)
- **Status: Built.** Not tried with a real monitor.
- **Today:** `set_display_mode` and `set_display_scale` call `wlr-randr`; the choice is gone after a restart, and an unsupported mode leaves a black screen.
- **Build:** "Keep these settings?" with a 15-second countdown that returns to the old mode; save in the `kanshi` configuration, which is already started.
- **Done when:** without an answer the old mode returns, and a kept mode is still there after a restart.

### 2.8 Installer: language, keyboard, time zone, partitions (M)
- **Status: Partly built.** Language, keyboard, time zone and the log. "Use free space" and "Shrink Windows" are missing.
- **Today:** one language (`locales` is installed but never set up) and a prepared partition is required.
- **Build:** pages for language, keyboard and time zone; "Use free space" and "Shrink Windows" (only with BitLocker off and Fast Startup off, and only after a backup confirmation); a log in `/var/log/vetra-install.log`.
- **Done when:** 0.1 passes with Arabic and Cairo selected, starting from an unpartitioned area.

### 2.9 Accessibility (M)
- **Status: Not built.**
- **Today:** no text size, contrast or screen reader setting. Iced 0.13 has no screen reader support.
- **Build:** text size (scales all VetraOS programs), high contrast, sticky keys, larger pointer; full keyboard use of the panel with a visible focus. Check newer Iced versions for screen reader support and record the answer.
- **Done when:** every panel mode can be used without a mouse.

### 2.10 Arabic interface (L)
- **Status: Not built.**
- **Today:** Jarvis speaks and understands Arabic, but every label is English and nothing is mirrored.
- **Build:** move texts to Fluent files (`crates/vibe-shell/i18n/`), check Arabic letter shaping in Iced's text engine first, then mirror the layout.
- **Done when:** panel, installer and files are complete in Arabic, and CI fails on a missing text.

### 2.11 Clipboard pictures and pinned entries (S)
- **Status: Built.**
- **Today:** `ClipEntry` holds text only.
- **Build:** a `kind` field (text or image) and `pinned`; pictures as files with mode 0600 and a total limit of 50 MB.
- **Done when:** a screenshot can be pasted again from the history, and pinned entries survive "Clear History".

### 2.12 Settings files that reach existing installations (M)
- **Status: Built.**
- **Today:** `vetra-update` does not bring new shortcuts or menu entries (`rc.xml`, `menu.xml`) to a home folder that already has them. The Jarvis shortcut is the only exception.
- **Build:** compare with the version that was delivered: unchanged files are replaced; for changed ones, show the new entries and offer to add them.
- **Done when:** a new shortcut arrives, and a person's own shortcut is never lost.

---

## Phase 3: AI you can supervise

### 3.1 See each change before it is applied (M)
- **Status: Built.**
- **Today:** AI Studio lists the staged file names with "Apply All" and "Discard".
- **Build:** `vibe_core::agent::staged_diff(workspace: &str, file: &str) -> Vec<DiffLine>` with the `similar` crate; a view with removed and added lines, and "Apply" and "Discard" per file.
- **Done when:** one of three files can be applied while the other two stay staged, and binary files show only their size.

### 3.2 Run agent commands in the sandbox (L)
- **Status: Built.** On by default. `tests/sandbox.sh` passes with the real `bwrap`. The way to the X server of the desktop is closed too, on Linux 6.12 and later.
- **Today:** `run_command` works directly on the computer, and staging does not cover it. `is_dangerous_command` catches mistakes; it is not a barrier.
- **Build:** run through `vibe-box` with the project writable, the home folder hidden and the network on; a list of folders a project may additionally use.
- **Done when:** an agent command cannot read `~/.ssh` or write outside the project, while `npm install` and `cargo build` work.

### 3.3 Stop button (M)
- **Status: Built.**
- **Today:** a running answer cannot be stopped; `run_chat_turn` has no way to be told.
- **Build:** pass `cancel: Arc<AtomicBool>` through `run_chat_turn`, the model call and `run_captured`, and end their child programs.
- **Done when:** within a second of "Stop", no `curl` or command of that turn is left, and the chat keeps what was already done.

### 3.4 Answers that appear as they are written (M)
- **Status: Built.** Tried with a local model, not with the cloud providers.
- **Today:** every request uses `"stream": false`; long answers look frozen.
- **Build:** read the event stream for each provider and send parts to the UI.
- **Done when:** the first words of a local answer appear before the whole answer is ready, and a broken connection keeps the text received so far.
- **Needs:** 3.3.

### 3.5 Tools through the providers' own interface (L)
- **Status: Built.** Tested with recorded answers, not with real accounts.
- **Today:** cloud models write tool calls as text, which is then searched for.
- **Build:** each provider's tool interface for Anthropic, OpenAI and Gemini, with the text method kept for models without tools. Send the results back as tool results.
- **Done when:** recorded sample answers per provider produce the same `ToolExecution` list as today.

### 3.6 One engine for text and voice (L)
- **Status: Partly built.** Requests that need no model have one implementation, `commands.rs`, which the terminal version asks through `vetra-jarvis-hud --do`. The file and command tools still exist twice; tests compare their safety rules.
- **Today:** the tool rules exist twice, in `agent.rs` and in `jarvis_engine.py`. `tests/jarvis_engine.py` checks that the dangerous-command rules agree, but other behaviour can drift apart.
- **Build:** a program `vibe-agent` that runs one turn from JSON on standard input; the Python engine keeps only microphone, speech recognition and voice.
- **Done when:** `execute_tool` is gone from the Python file and the Jarvis tests still pass.

### 3.7 Wake word in the voice window, and voice without internet (M)
- **Status: Partly built.** Hands-free reacts only after the wake word (recognised from the text). Voices without internet are missing: they need a download and a licence check. They are also the next step for speed: measured from the end of a sentence to the first word of the answer, about 3.3 s pass, and 0.8 to 2.3 s of that are the wait for the voice service.
- **Today:** the wake word works only in the terminal version; the window's hands-free mode reacts to everything it hears. The natural voice needs the internet, and the fallback `espeak-ng` sounds robotic.
- **Build:** a small wake-word model (check licences first), and Piper voices for English and Arabic.
- **Done when:** ordinary conversation starts nothing, and with the network off Jarvis hears and answers.

### 3.8 The local model gets all tools (S)
- **Status: Built.** Small models get a shorter list. The success rate was not measured.
- **Today:** `delete_file`, `stop_server`, `open_app`, `delegate_model`, `remember` and `recall_memory` work in `agent.rs`, but the tool list sent to Ollama (`builtin_tools_schema`) has only the other seven.
- **Build:** add them to that list (`delete_file` last, since it moves files to the trash); measure with a 3B model, since more tools can make small models choose worse.
- **Done when:** a unit test shows that every tool in the `match` is in the list, and the measured success rate has not dropped.

### 3.9 Cost and usage (S)
- **Status: Built.** Not compared with a provider's own page.
- **Today:** nothing shows what cloud answers cost.
- **Build:** store the token counts that providers return, per chat and per month; an optional monthly limit.
- **Done when:** the total matches the provider's page for a test day, and at the limit the app asks before going on.

---

## Phase 4: Developer tools that deliver

### 4.1 Blueprints that run (M)
- **Status: Built.** FastAPI and Rust were built, Java was compiled. React and Next.js have not been built yet: the CI job does that.
- **Today:** `blueprints.rs` writes starters that are incomplete: the React one has no Vite, TypeScript or Tailwind configuration, so `npm run build` cannot succeed.
- **Build:** complete starters as real folders in `os/mkosi.extra/usr/share/vibeos/blueprints/`, copied with the name filled in.
- **Done when:** CI creates all five and each one builds.

### 4.2 Port Radar for every port (S)
- **Status: Built.**
- **Today:** only 11 fixed ports are checked (`ports.rs`, `WATCHED_DEV_PORTS`).
- **Build:** read every listening port of the user from `ss -ltnpH`, with the program name; the fixed list only supplies friendly names.
- **Done when:** a server on port 9123 appears, and system services do not.

### 4.3 Stacks that describe a whole setup (M)
- **Status: Built.** Not tried on a second computer.
- **Today:** `vibe-stack` saves which AI skills are on or off, and nothing else.
- **Build:** add APT and Flatpak packages, VS Code extensions and settings; show the list before applying.
- **Done when:** a stack saved on one computer gives the same tools on a fresh one.

### 4.4 Tools the image promises (S)
- **Status: Partly built.** Rust comes with `rustup`. Tailscale is not included.
- **Today:** not in the image: the Rust toolchain, Yazi (Files has a button for it), `socat` and Tailscale.
- **Build:** `rustup` on first use; install Yazi or remove the button; Tailscale from its own repository, when the person asks for it.
- **Done when:** no button leads to a missing program (check in 0.4).

### 4.5 Plugins (L)
- **Status: Not built.**
- **Today:** skills can be switched on and off, but there is no way to add tools from outside.
- **Build:** support MCP servers in AI Studio, with a page to add, allow and remove them. Prefer this to a format of our own.
- **Done when:** a standard MCP file server works, and each new tool asks for permission once.
- **Needs:** 3.2, 3.5.

---

## Phase 5: Public release

### 5.1 ISO as a release download (M)
- **Status: Not built.** Needs 0.2 to run once, and a place for a file of several GB.
- **Today:** `release-ota.yml` publishes only the programs, not an ISO.
- **Build:** publish the ISO from 0.2 with a signature and checksum. GitHub limits release files to 2 GB each, so choose other hosting if it is larger.
- **Done when:** someone else can download, verify and start it by following the README.
- **Needs:** 0.1, 1.6.

### 5.2 Hardware list (S)
- **Status: Partly built.** The list and the form are there. It needs reports from other computers.
- **Today:** developed on one laptop (ASUS TUF A15); nothing records what works elsewhere.
- **Build:** `docs/HARDWARE.md` and an issue form that asks for `/var/log/vetra-hw-detect.log`.
- **Done when:** at least five computers from different makers are recorded.

### 5.3 Repair and uninstall (M)
- **Status: Built.** "Repair VetraOS Start-up" and "Remove VetraOS from This Computer". Both passed in a virtual machine; Windows' start files were identical.
- **Today:** there is no tool for either.
- **Build:** "Repair start-up" in the live system; an uninstaller that removes `EFI/VetraOS` and its boot entry and explains how to give the space back to Windows.
- **Done when:** in 0.1, Windows' boot files are unchanged after uninstalling.

### 5.4 Private error reports (M)
- **Status: Built.** You read the exact text first; nothing is sent on its own.
- **Today:** reports are off by default and, when sent, become public GitHub issues.
- **Build:** a private receiver, or a preview of the exact text before each report.
- **Done when:** nothing leaves the computer that the person has not been able to read.

---

## Clean-up (needs a decision, nothing was deleted)

These one-off scripts did their work once and are replaced by the image build. They can confuse contributors, and some contain old settings:
- `os/deploy-*.sh`, `os/patch-*.sh`, `os/diag-*.sh`, `os/verify-*.sh`, `os/fix-*.sh`
- `os/install-koda-2.0-*.sh`, `os/finish-koda-2.0-packages.sh`, `os/repack-prep-fix.sh`, `os/pack-vetra-ollama.sh` (does not work)
- `os/repack-iso.sh`, `scripts/repack-iso.ps1`, `os/build-nvme-grub.sh`, `os/build-usbless-efi.sh`

These Windows scripts change partitions or start-up entries of one particular laptop, and some do not ask first. Move them out of the public repository: `scripts/unlock-and-shrink-c.ps1`, `prepare-nvme-partition.ps1`, `boot-install-to-k.ps1`, `finish-vetra-nvme-boot.ps1`, `setup-usbless-liveboot.ps1`, `update-usbless-grub.ps1`. Keep `remove-usbless-liveboot.ps1` until its boot entry is gone.

The old shell `vibe-shell` (`crates/vibe-shell/src/main.rs`, 2,000 lines) repeats what `koda-bar` and `koda-panel` do. Only a check in `vibe-doctor` and an alias in `.bashrc` still name it. Removing it also means changing the list of 14 programs in `vetra-update`, `release-ota.yml`, `build-rust.ps1` and `build-iso.ps1`.
