# Fast repack of KodaOS 1.0 Live ISO from the cached Docker rootfs (vibeos-out-cache).
param(
    [switch]$SkipOverlay
)
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$BuildDir = Join-Path $RepoRoot "build"
$StageTar = Join-Path $BuildDir "os-stage.tar"
$SyncFlag = if ($SkipOverlay) { "0" } else { "1" }

if (-not $SkipOverlay) {
    Write-Host "Packing updated KodaOS binaries, brand assets & configs..." -ForegroundColor Cyan
    python (Join-Path $PSScriptRoot "pack-stage.py") (Join-Path $RepoRoot "os") $StageTar
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

docker run --rm --privileged `
    -e "SYNC_OVERLAY=$SyncFlag" `
    -v "${RepoRoot}:/workspace" `
    -v "vibeos-out-cache:/var/tmp/vibeos-out" `
    vibeos-builder:latest bash -lc "sed -i 's/\r$//' /workspace/os/repack-iso.sh && chmod +x /workspace/os/repack-iso.sh && /workspace/os/repack-iso.sh"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if (-not $SkipOverlay -and (Test-Path $StageTar)) {
    Remove-Item -Force $StageTar -ErrorAction SilentlyContinue
}
Write-Host "✓ KodaOS 1.0 ISO ready in $BuildDir" -ForegroundColor Green
