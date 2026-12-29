# VetraOS 2.2 — Update UEFI GRUB with RAM-Mode K: Installer & Reboot Straight Into Setup
# Run in an Administrator PowerShell on Windows 11.
$ErrorActionPreference = "Stop"

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Error "Please run this script in an Administrator PowerShell window."
    exit 1
}

$srcEfi = "C:\Users\ahmed\Documents\VibeOS\build\usbless\grubx64.efi"
if (-not (Test-Path $srcEfi)) {
    Write-Error "Missing $srcEfi"
    exit 1
}

Write-Host "Mounting EFI System Partition as S:..." -ForegroundColor Cyan
mountvol S: /S 2>$null | Out-Null
try {
    New-Item -ItemType Directory -Force -Path "S:\EFI\kodaos" | Out-Null
    Copy-Item -Force $srcEfi "S:\EFI\kodaos\grubx64.efi"
    Write-Host "✓ Updated S:\EFI\kodaos\grubx64.efi (with RAM-Mode K: Installer as default!)" -ForegroundColor Green
} finally {
    mountvol S: /D 2>$null | Out-Null
}

Write-Host "Queueing one-shot UEFI boot into VetraOS 2.2 RAM-Mode Installer..." -ForegroundColor Cyan
bcdedit /set "{fwbootmgr}" bootsequence "{253cc1de-9441-11f0-820e-b48c9d5016da}"
Write-Host ""
Write-Host "✓ READY! Run 'shutdown /r /t 0' to reboot into VetraOS 2.2 RAM-Mode!" -ForegroundColor Green
Write-Host "  (Boot takes ~15s extra while NVMe loads into RAM so K: is 100% unlocked for installation.)" -ForegroundColor Yellow
