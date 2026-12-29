# Builds the bootable VibeOS ISO (build/vibeos-tuf-a15-amd64.iso) inside Docker.
param(
    [switch]$RefreshSkills,
    [switch]$RebuildRust
)
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ImageName = "vibeos-builder:latest"
$BuildDir = Join-Path $RepoRoot "build"
New-Item -ItemType Directory -Force -Path $BuildDir | Out-Null

$LocalSkillsDir = Join-Path $RepoRoot "os\mkosi.extra\usr\share\vibeos\skills\local"
$CuratedSkillsDir = Join-Path $RepoRoot "os\mkosi.extra\usr\share\vibeos\skills\curated"
$ShellBin = Join-Path $RepoRoot "os\mkosi.extra\usr\local\bin\vibe-shell"

if ($RefreshSkills -or -not (Test-Path $LocalSkillsDir)) {
    & (Join-Path $PSScriptRoot "import-local-skills.ps1")
}
if ($RefreshSkills -or -not (Test-Path $CuratedSkillsDir)) {
    & (Join-Path $PSScriptRoot "pull-curated-skills.ps1")
}

# Ensure Docker builder image has GRUB rescue tools (cached layers make this fast)
docker build -t $ImageName -f (Join-Path $RepoRoot "docker\Dockerfile.builder") $RepoRoot
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ($RebuildRust -or -not (Test-Path $ShellBin)) {
    & (Join-Path $PSScriptRoot "build-rust.ps1")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "Packing os/ recipe + skills into single stage tarball (native Windows NTFS)..." -ForegroundColor Cyan
$StageTar = Join-Path $BuildDir "os-stage.tar"
if (Test-Path $StageTar) { Remove-Item -Force $StageTar }
python (Join-Path $PSScriptRoot "pack-stage.py") (Join-Path $RepoRoot "os") $StageTar
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Building bootable VibeOS Live ISO (ASUS TUF A15 curated, incremental cache enabled)..." -ForegroundColor Cyan
docker run --rm --privileged `
    -v "${RepoRoot}:/workspace" `
    -v "vibeos-mkosi-cache:/var/cache/mkosi" `
    -v "vibeos-inc-cache:/var/cache/mkosi-inc" `
    -v "vibeos-out-cache:/var/tmp/vibeos-out" `
    $ImageName bash -lc "sed -i 's/\r$//' /workspace/os/make-iso.sh && chmod +x /workspace/os/make-iso.sh && /workspace/os/make-iso.sh"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Remove-Item -Force $StageTar -ErrorAction SilentlyContinue

Write-Host "✓ Bootable ISO ready in $BuildDir" -ForegroundColor Green
