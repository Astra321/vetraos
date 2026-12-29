# VibeOS Unified Builder Container
# Compiles the Rust desktop/OS crates AND assembles the bootable bare-Linux mkosi ISO.
FROM debian:sid-slim

ENV DEBIAN_FRONTEND=noninteractive
ENV CARGO_HOME=/usr/local/cargo
ENV RUSTUP_HOME=/usr/local/rustup
ENV PATH="/usr/local/cargo/bin:${PATH}"

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    git \
    build-essential \
    pkg-config \
    libssl-dev \
    # Wayland + X11 + Vulkan/GL dev headers for iced (vibe-shell)
    libwayland-dev \
    libxkbcommon-dev \
    libx11-dev \
    libxcursor-dev \
    libxi-dev \
    libxrandr-dev \
    libfontconfig1-dev \
    libexpat1-dev \
    libfreetype6-dev \
    # mkosi + bootable UEFI/BIOS ISO assembly tools
    mkosi \
    apt \
    dpkg \
    systemd-container \
    systemd-repart \
    systemd-ukify \
    systemd-boot-efi \
    python3-pefile \
    udev \
    kmod \
    xorriso \
    squashfs-tools \
    erofs-utils \
    btrfs-progs \
    e2fsprogs \
    dosfstools \
    mtools \
    zstd \
    cpio \
    qemu-utils \
    && rm -rf /var/lib/apt/lists/*

# Install stable Rust toolchain
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain stable \
    && rustc --version && cargo --version

# Add GRUB UEFI+BIOS hybrid ISO rescue tools (appended to reuse cached Rust layer)
RUN apt-get update && apt-get install -y --no-install-recommends \
    grub-common \
    grub-efi-amd64-bin \
    grub-pc-bin \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /workspace
