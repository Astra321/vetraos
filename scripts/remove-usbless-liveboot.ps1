# Cleanly removes the KodaOS 1.0 USB-Less UEFI boot entry & \EFI\kodaos\ folder.
$ErrorActionPreference = "Stop"

$Principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $Principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Error "Please run in an Administrator PowerShell window."
    exit 1
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$GuidFile = Join-Path $RepoRoot "build\usbless\bcd-guid.txt"

if (Test-Path $GuidFile) {
    $Guid = (Get-Content $GuidFile -Raw).Trim()
    if ($Guid) {
        Write-Host "Removing UEFI Firmware Boot Entry $Guid..." -ForegroundColor Cyan
        & bcdedit /delete $Guid /f | Out-Null
    }
    Remove-Item -Force $GuidFile -ErrorAction SilentlyContinue
}

$EfiMounted = $false
try {
    & mountvol S: /S
    if ($LASTEXITCODE -eq 0) {
        $EfiMounted = $true
        if (Test-Path "S:\EFI\kodaos") {
            Write-Host "Removing S:\EFI\kodaos..." -ForegroundColor Cyan
            Remove-Item -Recurse -Force "S:\EFI\kodaos"
        }
    }
} finally {
    if ($EfiMounted) { & mountvol S: /D | Out-Null }
}

Write-Host "✓ Removed KodaOS UEFI entry & \EFI\kodaos\ (Windows Boot Manager untouched)." -ForegroundColor Green
Write-Host "You can now delete the 10 GB KODA_LIVE partition in Disk Management and extend C: back." -ForegroundColor Yellow
