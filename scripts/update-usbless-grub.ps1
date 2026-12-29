# Fast 3-second update of \EFI\kodaos\grubx64.efi + one-shot UEFI reboot into KodaOS 1.0
$ErrorActionPreference = "Stop"

$Principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $Principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Error "Run this in Terminal (Admin)."
    exit 1
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$UsblessDir = Join-Path $RepoRoot "build\usbless"
$GrubEfi = Join-Path $UsblessDir "grubx64.efi"
$GrubCfg = Join-Path $UsblessDir "grub.cfg"
$GuidFile = Join-Path $UsblessDir "bcd-guid.txt"

$EfiMounted = $false
try {
    & mountvol S: /S
    if ($LASTEXITCODE -ne 0) { throw "mountvol S: /S failed" }
    $EfiMounted = $true
    New-Item -ItemType Directory -Force -Path "S:\EFI\kodaos" | Out-Null
    Copy-Item -Force $GrubEfi "S:\EFI\kodaos\grubx64.efi"
    Copy-Item -Force $GrubCfg "S:\EFI\kodaos\grub.cfg"
    Write-Host "✓ Updated S:\EFI\kodaos\grubx64.efi" -ForegroundColor Green
} finally {
    if ($EfiMounted) { & mountvol S: /D | Out-Null }
}

if (Test-Path $GuidFile) {
    $Guid = (Get-Content $GuidFile -Raw).Trim()
    if ($Guid) {
        & bcdedit /set "{fwbootmgr}" bootsequence $Guid | Out-Null
        Write-Host "✓ Armed next reboot to boot straight into KodaOS 1.0 ($Guid)" -ForegroundColor Green
    }
}
Write-Host "Now Restart Windows to boot straight into KodaOS 1.0!" -ForegroundColor Cyan
