# Builds the bootable VetraOS ISO (build/vetraos-<version>-universal-amd64.iso) inside Docker.
# Your own AI skills from this PC are left out unless you pass -IncludeMySkills: an ISO is easily shared.
param(
    [switch]$RefreshSkills,
    [switch]$RebuildRust,
    [switch]$IncludeMySkills
)
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ImageName = "vibeos-builder:latest"
$BuildDir = Join-Path $RepoRoot "build"
New-Item -ItemType Directory -Force -Path $BuildDir | Out-Null

$LocalSkillsDir = Join-Path $RepoRoot "os\mkosi.extra\usr\share\vibeos\skills\local"
$CuratedSkillsDir = Join-Path $RepoRoot "os\mkosi.extra\usr\share\vibeos\skills\curated"
$BinDir = Join-Path $RepoRoot "os\mkosi.extra\usr\local\bin"
$Bins = @("koda-bar", "koda-panel", "vetra-ai-studio", "vetra-jarvis-hud", "vetra-files", "vetra-install-gui", "vibe-shell", "vibe-session", "vibe-skills", "vibe-exe", "koda-rewind", "vibe-stack", "vibe-box", "vibe-wizard")
$MissingBins = @($Bins | Where-Object { -not (Test-Path (Join-Path $BinDir $_)) })

if ($IncludeMySkills -and ($RefreshSkills -or -not (Test-Path $LocalSkillsDir))) {
    & (Join-Path $PSScriptRoot "import-local-skills.ps1")
}
if ($RefreshSkills -or -not (Test-Path $CuratedSkillsDir)) {
    & (Join-Path $PSScriptRoot "pull-curated-skills.ps1")
}

# Ensure Docker builder image has GRUB rescue tools (cached layers make this fast)
docker build -t $ImageName -f (Join-Path $RepoRoot "docker\Dockerfile.builder") $RepoRoot
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# Programs older than the source code would end up in the image without anyone noticing
$Stale = $false
if ($MissingBins.Count -eq 0) {
    $OldestBin = ($Bins | ForEach-Object { (Get-Item (Join-Path $BinDir $_)).LastWriteTimeUtc } | Sort-Object | Select-Object -First 1)
    $Sources = @(Get-ChildItem (Join-Path $RepoRoot "crates") -Recurse -File) + @(Get-Item (Join-Path $RepoRoot "Cargo.toml"), (Join-Path $RepoRoot "Cargo.lock"))
    $Stale = @($Sources | Where-Object { $_.LastWriteTimeUtc -gt $OldestBin }).Count -gt 0
}
if ($RebuildRust -or $MissingBins.Count -gt 0 -or $Stale) {
    & (Join-Path $PSScriptRoot "build-rust.ps1")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "Packing os/ recipe + skills into single stage tarball (native Windows NTFS)..." -ForegroundColor Cyan
$StageTar = Join-Path $BuildDir "os-stage.tar"
if (Test-Path $StageTar) { Remove-Item -Force $StageTar }
$PackArgs = @((Join-Path $PSScriptRoot "pack-stage.py"), (Join-Path $RepoRoot "os"), $StageTar)
if ($IncludeMySkills) { $PackArgs += "--include-my-skills" }
python @PackArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Building the bootable VetraOS ISO..." -ForegroundColor Cyan
docker run --rm --privileged `
    -v "${RepoRoot}:/workspace" `
    -v "vibeos-mkosi-cache:/var/cache/mkosi" `
    -v "vibeos-inc-cache:/var/cache/mkosi-inc" `
    -v "vibeos-out-cache:/var/tmp/vibeos-out" `
    $ImageName bash -lc "sed -i 's/\r$//' /workspace/os/make-iso.sh && chmod +x /workspace/os/make-iso.sh && /workspace/os/make-iso.sh"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Remove-Item -Force $StageTar -ErrorAction SilentlyContinue

Write-Host "✓ Bootable ISO ready in $BuildDir" -ForegroundColor Green
