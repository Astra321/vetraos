# KodaOS 1.0 — Safe USB-Less Live Boot Setup for Windows 11 UEFI (ASUS TUF A15)
# Creates a 10 GB exFAT KODA_LIVE partition (NEVER touches Partition 5 or Windows Boot Manager),
# copies KodaOS live files, installs \EFI\kodaos\grubx64.efi (~4 MB), and adds a UEFI boot entry.
param(
    [string]$DriveLetter = "K",
    [switch]$UseExistingPartition
)
$ErrorActionPreference = "Stop"

# 1. Require Administrator
$Principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $Principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Host "ERROR: Please run this script in an Administrator PowerShell window." -ForegroundColor Red
    Write-Host "Tip: Right-click Start -> Terminal (Admin), then run:" -ForegroundColor Yellow
    Write-Host "  powershell -ExecutionPolicy Bypass -File `"$PSCommandPath`"" -ForegroundColor Cyan
    exit 1
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$UsblessDir = Join-Path $RepoRoot "build\usbless"
$GrubEfi = Join-Path $UsblessDir "grubx64.efi"
$GrubCfg = Join-Path $UsblessDir "grub.cfg"
$Vmlinuz = Join-Path $UsblessDir "vmlinuz"
$Initrd = Join-Path $UsblessDir "initrd"
$Splash = Join-Path $UsblessDir "boot-splash.png"

foreach ($f in @($GrubEfi, $GrubCfg, $Vmlinuz, $Initrd)) {
    if (-not (Test-Path $f)) {
        Write-Error "Missing required boot file: $f. Run os/build-usbless-efi.sh first."
        exit 1
    }
}

$TargetRoot = "${DriveLetter}:\"

# 2. Prepare 10 GB exFAT KODA_LIVE partition safely
if ($UseExistingPartition) {
    if (-not (Test-Path $TargetRoot)) {
        Write-Error "Drive $TargetRoot does not exist."
        exit 1
    }
    Write-Host "Using existing partition $TargetRoot..." -ForegroundColor Cyan
} else {
    $Existing = Get-Volume -FileSystemLabel "KODA_LIVE" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($Existing -and $Existing.DriveLetter) {
        $DriveLetter = $Existing.DriveLetter
        $TargetRoot = "${DriveLetter}:\"
        Write-Host "Found existing KODA_LIVE partition on $TargetRoot (reusing it)." -ForegroundColor Green
    } else {
        $CPart = Get-Partition -DriveLetter C
        $Limits = Get-PartitionSupportedSize -DriveLetter C
        $ShrinkBytes = 10GB
        $NewSize = $CPart.Size - $ShrinkBytes
        if ($NewSize -lt $Limits.SizeMin) {
            $MaxShrinkGB = [math]::Round(($CPart.Size - $Limits.SizeMin) / 1GB, 1)
            Write-Error "Windows reports C: can only be shrunk by $MaxShrinkGB GB right now (need 10 GB). Free space or shrink C: in Disk Management first."
            exit 1
        }

        Write-Host ""
        Write-Host "READY TO CREATE USB-LESS KODAOS LIVE PARTITION:" -ForegroundColor Cyan
        Write-Host "  - Shrink C: by 10.0 GB (leaving Windows & Partition 5 completely untouched)"
        Write-Host "  - Create 10.0 GB exFAT partition labeled KODA_LIVE on drive ${DriveLetter}:"
        Write-Host "  - Copy ~7.8 GB KodaOS 1.0 Live files onto ${DriveLetter}:\live\"
        Write-Host "  - Install ~4 MB \EFI\kodaos\grubx64.efi alongside Windows Boot Manager"
        Write-Host ""
        $Confirm = Read-Host "Type YES to proceed"
        if ($Confirm -ne "YES") {
            Write-Host "Cancelled. Zero changes were made." -ForegroundColor Yellow
            exit 0
        }

        Write-Host "[1/5] Shrinking C: by 10 GB..." -ForegroundColor Cyan
        Resize-Partition -DriveLetter C -Size $NewSize

        Write-Host "[2/5] Creating 10 GB exFAT partition KODA_LIVE (${DriveLetter}:)..." -ForegroundColor Cyan
        $NewPart = New-Partition -DiskNumber $CPart.DiskNumber -UseMaximumSize -DriveLetter $DriveLetter
        Format-Volume -Partition $NewPart -FileSystem exFAT -NewFileSystemLabel "KODA_LIVE" -Confirm:$false | Out-Null
    }
}

# 3. Copy kernel, initrd, boot splash, and filesystem.squashfs onto KODA_LIVE
Write-Host "[3/5] Copying KodaOS kernel, initrd & UEFI boot splash onto $TargetRoot..." -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path "${TargetRoot}live", "${TargetRoot}boot\grub" | Out-Null
Copy-Item -Force $Vmlinuz "${TargetRoot}live\vmlinuz"
Copy-Item -Force $Initrd "${TargetRoot}live\initrd"
if (Test-Path $Splash) {
    Copy-Item -Force $Splash "${TargetRoot}boot\grub\boot-splash.png"
}

$SquashTarget = "${TargetRoot}live\filesystem.squashfs"
$IsoPath = Join-Path $RepoRoot "build\kodaos-tuf-a15-amd64.iso"
if (-not (Test-Path $SquashTarget) -or ((Get-Item $SquashTarget).Length -lt 1GB)) {
    if (Test-Path $IsoPath) {
        Write-Host "[4/5] Copying filesystem.squashfs (7.6 GB) at native NVMe speed from kodaos-tuf-a15-amd64.iso..." -ForegroundColor Cyan
        $MountedIso = Mount-DiskImage -ImagePath $IsoPath -PassThru
        try {
            Start-Sleep -Seconds 1
            $IsoDrive = ($MountedIso | Get-Volume).DriveLetter
            Copy-Item -Force "${IsoDrive}:\live\filesystem.squashfs" $SquashTarget
        } finally {
            Dismount-DiskImage -ImagePath $IsoPath | Out-Null
        }
    } else {
        Write-Host "[4/5] Copying filesystem.squashfs (7.6 GB) from Docker cache to $SquashTarget..." -ForegroundColor Cyan
        docker run --rm `
            -v "vibeos-out-cache:/src:ro" `
            -v "${TargetRoot}live:/dst" `
            vibeos-builder:latest bash -lc "cp -v /src/filesystem.squashfs /dst/filesystem.squashfs && ls -lh /dst/filesystem.squashfs"
        if ($LASTEXITCODE -ne 0) {
            Write-Error "Failed to copy filesystem.squashfs."
            exit 1
        }
    }
} else {
    Write-Host "[4/5] Reusing existing $SquashTarget" -ForegroundColor Green
}

# 4. Install tiny standalone GRUB (~4 MB) into \EFI\kodaos\ without touching Windows Boot Manager
Write-Host "[5/5] Installing \EFI\kodaos\grubx64.efi & registering UEFI Firmware Boot Entry..." -ForegroundColor Cyan
$EfiMounted = $false
try {
    & mountvol S: /S
    if ($LASTEXITCODE -ne 0) { throw "mountvol S: /S failed" }
    $EfiMounted = $true

    New-Item -ItemType Directory -Force -Path "S:\EFI\kodaos" | Out-Null
    Copy-Item -Force $GrubEfi "S:\EFI\kodaos\grubx64.efi"
    Copy-Item -Force $GrubCfg "S:\EFI\kodaos\grub.cfg"
} finally {
    if ($EfiMounted) {
        & mountvol S: /D | Out-Null
    }
}

# Register clean UEFI boot entry (Windows stays untouched!)
$GuidFile = Join-Path $UsblessDir "bcd-guid.txt"
$ExistingGuid = if (Test-Path $GuidFile) { (Get-Content $GuidFile -Raw).Trim() } else { "" }

if ($ExistingGuid) {
    & bcdedit /set $ExistingGuid path "\EFI\kodaos\grubx64.efi" | Out-Null
    Write-Host "Updated existing UEFI entry $ExistingGuid" -ForegroundColor Green
} else {
    $CopyOut = (& bcdedit /copy "{bootmgr}" /d "KodaOS 1.0 (Obsidian)") -join "`n"
    if ($CopyOut -match '\{[0-9a-fA-F-]+\}') {
        $NewGuid = $Matches[0]
        & bcdedit /set $NewGuid path "\EFI\kodaos\grubx64.efi" | Out-Null
        & bcdedit /set "{fwbootmgr}" displayorder $NewGuid /addlast | Out-Null
        Set-Content -Path $GuidFile -Value $NewGuid
        Write-Host "Registered UEFI Firmware Boot Entry: $NewGuid (KodaOS 1.0)" -ForegroundColor Green
    } else {
        Write-Warning "Could not parse bcdedit GUID automatically. Output was: $CopyOut"
    }
}

Write-Host ""
Write-Host "═══════════════════════════════════════════════════════════════" -ForegroundColor Green
Write-Host "  ✓ KodaOS 1.0 USB-Less Live Boot is READY!" -ForegroundColor Green
Write-Host "═══════════════════════════════════════════════════════════════" -ForegroundColor Green
Write-Host "Next steps:"
Write-Host "  1. Do a FULL Windows Restart (NOT Shutdown, so MediaTek MT7921 Wi-Fi/BT wakes cleanly)."
Write-Host "  2. Tap F2 at ASUS logo -> make sure Secure Boot is DISABLED -> Save & Exit."
Write-Host "  3. Tap ESC at ASUS logo -> select 'KodaOS 1.0 (Obsidian)' -> boots straight into KodaOS Live!"
Write-Host "  4. To remove it anytime, run: .\scripts\remove-usbless-liveboot.ps1 (Admin)"
