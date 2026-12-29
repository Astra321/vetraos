# Contributing to VetraOS

Thanks for helping build **VetraOS** — the lightweight, Rust-powered, AI-native Linux desktop with Windows `.exe` compatibility.

## Local Development (Linux / VetraOS)

```bash
# Check & build the Rust desktop shell and core crates
cargo build --release --workspace

# Hot-swap binaries on a running VetraOS install
sudo cp target/release/koda-bar target/release/koda-panel target/release/vetra-ai-studio /usr/local/bin/
pkill -x koda-bar && nohup /usr/local/bin/koda-bar >/tmp/koda-bar.log 2>&1 &
```

## Ways to Contribute
- **Hardware profiles (`os/mkosi.extra/usr/local/bin/vetra-hw-detect`):** Add auto-detection for additional laptop WMI quirks, Wi-Fi chipsets, or GPUs.
- **UI Vault (`os/build-ui-vault.py`):** Contribute clean, accessible React + TypeScript + Tailwind components to the offline UI/UX reference library.
- **Vetra AI Harness (`crates/vibe-core/src/harness.rs` & `agent.rs`):** Add new AI providers, tool sandboxes, or streaming improvements.
- **Legacy BIOS & UEFI Testing:** Test the hybrid ISO on older BIOS laptops, ThinkPads, MacBooks, and VMs and open an Issue with `/var/log/vetra-hw-detect.log`.
