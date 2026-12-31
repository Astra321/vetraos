# Compiles all VibeOS Rust crates inside the Docker builder and stages binaries into the ISO overlay.
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ImageName = "vibeos-builder:latest"

Write-Host "[1/3] Building Docker toolchain image ($ImageName)..." -ForegroundColor Cyan
docker build -t $ImageName -f (Join-Path $RepoRoot "docker\Dockerfile.builder") $RepoRoot
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[2/3] Compiling VibeOS Rust workspace (release mode)..." -ForegroundColor Cyan
$BinOut = "/workspace/os/mkosi.extra/usr/local/bin"
# The same 14 programs as OS_BINS in os/mkosi.extra/usr/local/bin/vetra-update
$Bins = "koda-bar koda-panel vetra-ai-studio vetra-jarvis-hud vetra-files vetra-install-gui vibe-shell vibe-session vibe-skills vibe-exe koda-rewind vibe-stack vibe-box vibe-wizard"
$BuildCmd = "set -e; cargo build --release --locked --workspace; mkdir -p $BinOut; for b in $Bins; do install -m 0755 target/release/`$b $BinOut/`$b; done; ls -lh $BinOut/vibe-* $BinOut/koda-* $BinOut/vetra-*"

docker run --rm `
    -v "${RepoRoot}:/workspace" `
    -v "vibeos-cargo-cache:/usr/local/cargo/registry" `
    -v "vibeos-target-cache:/workspace/target" `
    $ImageName bash -lc $BuildCmd
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[3/3] ✓ All Rust OS binaries built and staged in os\mkosi.extra\usr\local\bin\" -ForegroundColor Green
