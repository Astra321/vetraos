# VetraOS 2.2 — Native Windows C: Shrink (Unlocks \pagefile.sys cleanly & restores it after shrinking!)
# Run in an Administrator PowerShell:
#   Pass 1: If max shrinkable < 38 GB, temporarily disables pagefile.sys and asks for 1 Windows reboot.
#   Pass 2 (after reboot): Shrinks C: natively by 38 GB, creates the clean VetraOS partition,
#           re-enables Windows Automatic Pagefile, and queues boot straight into VetraOS 2.2 Setup!
param(
    [int]$SizeGB = 38
)

$ErrorActionPreference = "Stop"

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Error "Please run this script in an Administrator PowerShell window."
    exit 1
}

$cPart = Get-Partition -DriveLetter C
$supp  = Get-PartitionSupportedSize -DriveLetter C
$maxShrinkGB = [math]::Round(($cPart.Size - $supp.SizeMin) / 1GB, 1)

Write-Host "═══════════════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host "  VetraOS 2.2 · Native Windows C: Shrink (Pagefile Unlocker)" -ForegroundColor Cyan
Write-Host "═══════════════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host ("Current max shrinkable on C:: {0} GB (target: {1} GB)" -f $maxShrinkGB, $SizeGB)

if ($maxShrinkGB -lt $SizeGB) {
    Write-Host ""
    Write-Host "Step 1/2: Temporarily disabling Windows \pagefile.sys & hibernation so Windows unlocks ~50 GB..." -ForegroundColor Yellow
    powercfg /h off | Out-Null
    $cs = Get-CimInstance -ClassName Win32_ComputerSystem
    if ($cs.AutomaticManagedPagefile) {
        Set-CimInstance -InputObject $cs -Property @{ AutomaticManagedPagefile = $false }
    }
    Get-CimInstance -ClassName Win32_PageFileSetting | Remove-CimInstance -ErrorAction SilentlyContinue
    Write-Host "✓ Pagefile disabled for next Windows boot (will be automatically re-enabled right after shrink!)." -ForegroundColor Green
    Write-Host ""
    Write-Host "NEXT: Reboot into Windows once (run: shutdown /r /t 0), then run this EXACT same command again!" -ForegroundColor Cyan
    exit 0
}

Write-Host ""
Write-Host ("Step 2/2: Shrinking C: natively by {0} GB using Windows Resize-Partition..." -f $SizeGB) -ForegroundColor Green
$newSize = $cPart.Size - ($SizeGB * 1GB)
Resize-Partition -DriveLetter C -Size $newSize

Write-Host "Creating clean 38 GB NVMe partition for VetraOS 2.2..." -ForegroundColor Green
$newPart = New-Partition -DiskNumber $cPart.DiskNumber -UseMaximumSize
$newGB = [math]::Round($newPart.Size / 1GB, 1)
Write-Host ("✓ Created Disk {0} Partition {1} ({2} GB) ready for VetraOS 2.2!" -f $newPart.DiskNumber, $newPart.PartitionNumber, $newGB) -ForegroundColor Green

Write-Host "Restoring Windows Automatic Managed Pagefile..." -ForegroundColor Cyan
$cs = Get-CimInstance -ClassName Win32_ComputerSystem
Set-CimInstance -InputObject $cs -Property @{ AutomaticManagedPagefile = $true }
Write-Host "✓ Windows Automatic Pagefile restored!" -ForegroundColor Green

Write-Host ""
Write-Host "Queueing one-shot boot straight into VetraOS 2.2 Setup..." -ForegroundColor Cyan
bcdedit /set "{fwbootmgr}" bootsequence "{253cc1de-9441-11f0-820e-b48c9d5016da}"
Write-Host "✓ ALL DONE! Run 'shutdown /r /t 0' -> open 'Install VetraOS' -> your new 38 GB partition is ALREADY waiting!" -ForegroundColor Green
