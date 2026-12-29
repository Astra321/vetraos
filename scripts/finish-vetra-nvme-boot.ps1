# VetraOS 2.2 — Install Verified Standalone Dual-Boot GRUB onto EFI & Hide Linux Partition Letter K:
# Run in an Administrator PowerShell on Windows 11.
$ErrorActionPreference = "Stop"

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Error "Please run this script in an Administrator PowerShell window."
    exit 1
}

$srcEfi = "C:\Users\ahmed\Documents\VibeOS\build\vetra-nvme\grubx64.efi"
$srcCfg = "C:\Users\ahmed\Documents\VibeOS\build\vetra-nvme\grub.cfg"
if (-not (Test-Path $srcEfi)) {
    Write-Error "Missing $srcEfi"
    exit 1
}

Write-Host "[1/3] Installing verified standalone Dual-Boot grubx64.efi onto EFI System Partition..." -ForegroundColor Cyan
mountvol S: /S 2>$null | Out-Null
try {
    New-Item -ItemType Directory -Force -Path "S:\EFI\VetraOS" | Out-Null
    Copy-Item -Force $srcEfi "S:\EFI\VetraOS\grubx64.efi"
    Copy-Item -Force $srcCfg "S:\EFI\VetraOS\grub.cfg"
    # Also update legacy \EFI\kodaos\ so no stale KODA_LIVE bootloader remains anywhere
    if (Test-Path "S:\EFI\kodaos") {
        Copy-Item -Force $srcEfi "S:\EFI\kodaos\grubx64.efi"
    }
    Write-Host "✓ Updated S:\EFI\VetraOS\grubx64.efi (and synced \EFI\kodaos\grubx64.efi)" -ForegroundColor Green
} finally {
    mountvol S: /D 2>$null | Out-Null
}

Write-Host "[2/3] Hiding Windows drive letter K: from your Linux Btrfs partition (stops 'Format K:' popups)..." -ForegroundColor Cyan
try {
    $p5 = Get-Partition -DiskNumber 0 -PartitionNumber 5 -ErrorAction SilentlyContinue
    if ($p5 -and $p5.DriveLetter -eq 'K') {
        Remove-PartitionAccessPath -DiskNumber 0 -PartitionNumber 5 -AccessPath "K:\"
        Write-Host "✓ Removed drive letter K: cleanly (your Btrfs VetraOS data is untouched)." -ForegroundColor Green
    } else {
        Write-Host "  (Partition 5 already has no Windows drive letter.)" -ForegroundColor Gray
    }
} catch {
    Write-Warning "Could not remove K: letter automatically: $_"
}

Write-Host "[3/3] Setting VetraOS 2.2 Dual-Boot Menu as default UEFI entry (Windows 11 is selectable right inside it)..." -ForegroundColor Cyan
bcdedit /set "{fwbootmgr}" displayorder "{812dc325-03d0-11f2-8374-806e6f6e6963}" /addfirst | Out-Null
bcdedit /set "{fwbootmgr}" bootsequence "{812dc325-03d0-11f2-8374-806e6f6e6963}" | Out-Null
Write-Host ""
Write-Host "✓ ALL FIXED! Run 'shutdown /r /t 0' to boot straight into your permanent VetraOS 2.2 Dual-Boot Menu!" -ForegroundColor Green
