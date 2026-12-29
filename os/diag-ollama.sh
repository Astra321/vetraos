#!/usr/bin/env bash
set -u
R="/var/tmp/vibeos-out/rootfs"
chroot "$R" bash -c '
echo "=== ID OLLAMA ==="
id ollama 2>&1 || true
ls -ld /usr/share/ollama /usr/share/ollama/.ollama 2>&1 || true
echo "=== ENABLED UNITS ==="
ls -la /etc/systemd/system/default.target.wants/ /etc/systemd/system/multi-user.target.wants/ 2>&1 | grep -iE "ollama|earlyoom|nvidia" || true
echo "=== NVIDIA/CUDA PKGS ==="
dpkg -l 2>&1 | grep -iE "nvidia|cuda|vulkan|rocm" || true
echo "=== OLLAMA CUDA_V12 ==="
ls -la /usr/local/lib/ollama/cuda_v12/ 2>&1 | head -n 20 || true
echo "=== MODULES LOAD ==="
cat /etc/modules-load.d/* 2>&1 || true
echo "=== LIBCUDA CHECK ==="
find /usr/lib -name "libcuda*" -o -name "libnvidia-ptx*" 2>/dev/null || true
'
