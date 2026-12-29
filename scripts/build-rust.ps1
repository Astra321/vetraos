# Compiles all VibeOS Rust crates inside the Docker builder and stages binaries into the ISO overlay.
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ImageName = "vibeos-builder:latest"

Write-Host "[1/3] Building Docker toolchain image ($ImageName)..." -ForegroundColor Cyan
docker build -t $ImageName -f (Join-Path $RepoRoot "docker\Dockerfile.builder") $RepoRoot
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[2/3] Compiling VibeOS Rust workspace (release mode)..." -ForegroundColor Cyan
$BinOut = "/workspace/os/mkosi.extra/usr/local/bin"
$BuildCmd = "set -e; cargo build --release --workspace && mkdir -p $BinOut && cp target/release/vibe-shell target/release/koda-bar target/release/koda-panel target/release/vibe-exe target/release/vibe-skills target/release/vibe-session target/release/vibe-wizard target/release/vibe-box target/release/vibe-stack target/release/koda-rewind $BinOut/ && ls -lh $BinOut/vibe-* $BinOut/koda-*"

docker run --rm `
    -v "${RepoRoot}:/workspace" `
    -v "vibeos-cargo-cache:/usr/local/cargo/registry" `
    -v "vibeos-target-cache:/workspace/target" `
    $ImageName bash -lc $BuildCmd
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[3/3] ✓ All Rust OS binaries built and staged in os\mkosi.extra\usr\local\bin\" -ForegroundColor Green
