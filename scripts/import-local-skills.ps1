# Imports all of your current local Agent Skills (~/.agents/skills, ~/.gemini/config/skills,
# and migrated plugin skills) into the VibeOS ISO rootfs vault before building.
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$DestRoot = Join-Path $RepoRoot "os\mkosi.extra\usr\share\vibeos\skills\local"
New-Item -ItemType Directory -Force -Path $DestRoot | Out-Null

$Sources = @(
    "$env:USERPROFILE\.agents\skills",
    "$env:USERPROFILE\.gemini\config\skills",
    "$env:USERPROFILE\.gemini\config\plugins\migrated-settings\skills"
)

$Copied = 0
$Seen = @{}

foreach ($Src in $Sources) {
    if (-not (Test-Path $Src)) { continue }
    Write-Host "Scanning $Src..." -ForegroundColor Cyan
    Get-ChildItem -Directory $Src | ForEach-Object {
        $SkillDir = $_.FullName
        $SkillName = $_.Name
        $SkillMd = Join-Path $SkillDir "SKILL.md"
        if ((Test-Path $SkillMd) -and (-not $Seen.ContainsKey($SkillName))) {
            $Seen[$SkillName] = $true
            $Target = Join-Path $DestRoot $SkillName
            if (Test-Path $Target) { Remove-Item -Recurse -Force $Target }
            Copy-Item -Recurse -Force $SkillDir $Target
            $Copied++
        }
    }
}

Write-Host "✓ Imported $Copied local skills into $DestRoot" -ForegroundColor Green
