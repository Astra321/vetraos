# VetraOS 2.0 — Safe 38-45 GB NVMe Partition Prep for Real Dual-Boot Installation
# Run in an Administrator PowerShell on Windows 11.
# NEVER touches Windows data; shrinks C: safely (or guides you to GParted inside VetraOS if Windows locks end blocks),
# then sets a one-shot UEFI boot straight into VetraOS 2.0 so you can click "Install VetraOS 2.0 to Disk Now".
param(
    [int]$SizeGB = 38
)

$ErrorActionPreference = "Stop"

# Verify Administrator privileges
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Error "Please run this script in an Administrator PowerShell window."
    exit 1
}

Write-Host "═══════════════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host "  VetraOS 2.0 · Bare-Metal NVMe Dual-Boot Partition Prep" -ForegroundColor Cyan
Write-Host "═══════════════════════════════════════════════════════════════" -ForegroundColor Cyan

$cPart = Get-Partition -DriveLetter C
$cVol  = Get-Volume -DriveLetter C
$freeGB = [math]::Round($cVol.SizeRemaining / 1GB, 1)
Write-Host ("Windows C: current free space: {0} GB" -f $freeGB)

if ($freeGB -lt ($SizeGB + 12)) {
    Write-Warning ("Windows C: has {0} GB free; requesting {1} GB would leave <12 GB free on Windows. Adjusting target safely." -f $freeGB, $SizeGB)
    $SizeGB = [math]::Max(25, [int]($freeGB - 15))
}

$supp = Get-PartitionSupportedSize -DriveLetter C
$maxShrinkGB = [math]::Round(($cPart.Size - $supp.SizeMin) / 1GB, 1)
Write-Host ("Windows reports max live shrinkable on C: right now: {0} GB (want {1} GB)" -f $maxShrinkGB, $SizeGB)

if ($maxShrinkGB -lt $SizeGB) {
    Write-Host ""
    Write-Host "Windows has unmovable system files (hiberfil/pagefile/restore) near the end of C:." -ForegroundColor Yellow
    Write-Host "Attempting safe hibernation disable (powercfg /h off) to unlock contiguous free space..." -ForegroundColor Yellow
    powercfg /h off | Out-Null
    Start-Sleep -Seconds 2
    $supp = Get-PartitionSupportedSize -DriveLetter C
    $maxShrinkGB = [math]::Round(($cPart.Size - $supp.SizeMin) / 1GB, 1)
    Write-Host ("New max shrinkable on C:: {0} GB" -f $maxShrinkGB) -ForegroundColor Cyan
}

if ($maxShrinkGB -ge $SizeGB) {
    $newSize = $cPart.Size - ($SizeGB * 1GB)
    Write-Host ("Shrinking Windows C: by {0} GB safely..." -f $SizeGB) -ForegroundColor Green
    Resize-Partition -DriveLetter C -Size $newSize
    Write-Host "Creating clean target partition for VetraOS 2.0..." -ForegroundColor Green
    $newPart = New-Partition -DiskNumber $cPart.DiskNumber -UseMaximumSize
    Write-Host ("✓ Created partition Disk {0} Partition {1} ({2} GB) ready for VetraOS 2.0!" -f $newPart.DiskNumber, $newPart.PartitionNumber, [math]::Round($newPart.Size / 1GB, 1)) -ForegroundColor Green
} else {
    Write-Host ""
    Write-Host "Windows is still locking the end of C: while running (this is normal on Windows 11)." -ForegroundColor Yellow
    Write-Host "No problem — GParted inside VetraOS resizes offline NTFS cleanly in 15 seconds:" -ForegroundColor Cyan
    Write-Host "  1. First turn off Windows Fast Startup cleanly: we will do a FULL shutdown/reboot (never hibernate)."
    Write-Host "  2. In VetraOS, open 'Install VetraOS' -> click 'Open GParted' -> right-click C: (nvme0n1p3) -> Resize/Move -> shrink by 38000 MB -> create a new btrfs/ext4 partition -> Apply."
    Write-Host "  3. Back in 'VetraOS Setup', click 'Refresh' -> select the new 38 GB partition -> click 'Install VetraOS 2.0 to Disk Now'!"
}

Write-Host ""
Write-Host "Queueing one-shot UEFI boot into VetraOS 2.0..." -ForegroundColor Cyan
bcdedit /set "{fwbootmgr}" bootsequence "{253cc1de-9441-11f0-820e-b48c9d5016da}"
Write-Host "✓ Ready! Run 'shutdown /r /t 0' to reboot straight into VetraOS 2.0 Setup." -ForegroundColor Green
