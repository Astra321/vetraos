# Boots the generated VibeOS ISO in QEMU (requires qemu-system-x86_64 on host)
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Iso = Get-ChildItem -Path (Join-Path $RepoRoot "build") -Filter "vibeos-*.iso" -ErrorAction SilentlyContinue | Select-Object -First 1

if (-not $Iso) {
    Write-Error "No VibeOS ISO found in build\. Run .\scripts\build-iso.ps1 first."
    exit 1
}

$Qemu = Get-Command qemu-system-x86_64 -ErrorAction SilentlyContinue
if (-not $Qemu) {
    Write-Host "qemu-system-x86_64 not found on Windows PATH." -ForegroundColor Yellow
    Write-Host "Install via: winget install SoftwareFreedomConservancy.QEMU" -ForegroundColor Cyan
    Write-Host "Or boot $($Iso.FullName) directly in VirtualBox / VMware / Hyper-V / USB (Ventoy/Rufus)." -ForegroundColor Cyan
    exit 1
}

Write-Host "Booting $($Iso.FullName) in QEMU (4 GB RAM, 4 vCPU, VirtIO GPU)..." -ForegroundColor Green
& qemu-system-x86_64 `
    -m 4096 `
    -smp 4 `
    -cdrom $Iso.FullName `
    -boot d `
    -vga virtio `
    -display sdl,gl=on `
    -net nic,model=virtio `
    -net user
