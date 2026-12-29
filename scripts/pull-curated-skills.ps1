# Clones/updates all 10 top-starred GitHub Agent Skill Packs into the VibeOS ISO vault
$ErrorActionPreference = "Continue"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$DestRoot = Join-Path $RepoRoot "os\mkosi.extra\usr\share\vibeos\skills\curated"
New-Item -ItemType Directory -Force -Path $DestRoot | Out-Null

$Repos = @(
    @{ Id = "mattpocock-skills";  Url = "https://github.com/mattpocock/skills.git" },
    @{ Id = "superpowers";        Url = "https://github.com/obra/superpowers.git" },
    @{ Id = "ecc";                Url = "https://github.com/affaan-m/everything-claude-code.git" },
    @{ Id = "karpathy-skills";    Url = "https://github.com/multica-ai/andrej-karpathy-skills.git" },
    @{ Id = "ponytail";           Url = "https://github.com/DietrichGebert/ponytail.git" },
    @{ Id = "anthropics-skills";  Url = "https://github.com/anthropics/skills.git" },
    @{ Id = "ui-ux-pro-max";      Url = "https://github.com/nextlevelbuilder/ui-ux-pro-max-skill.git" },
    @{ Id = "gstack";             Url = "https://github.com/garrytan/gstack.git" },
    @{ Id = "caveman";            Url = "https://github.com/JuliusBrussee/caveman.git" },
    @{ Id = "addyosmani-skills";  Url = "https://github.com/addyosmani/agent-skills.git" }
)

$Ok = 0
$Failed = @()

foreach ($Item in $Repos) {
    $Target = Join-Path $DestRoot $Item.Id
    if (Test-Path (Join-Path $Target ".git")) {
        Write-Host "  Updating $($Item.Id)..." -ForegroundColor Cyan
        git -C $Target pull --ff-only 2>&1 | Out-Null
    } else {
        Write-Host "  Cloning $($Item.Id) ($($Item.Url))..." -ForegroundColor Cyan
        git clone --depth 1 $Item.Url $Target 2>&1 | Out-Null
    }
    if ($LASTEXITCODE -eq 0 -and (Test-Path $Target)) {
        $Ok++
    } else {
        $Failed += "$($Item.Id) ($($Item.Url))"
    }
}

Write-Host "✓ Cloned/updated $Ok / $($Repos.Count) curated top-starred skill packs into $DestRoot" -ForegroundColor Green
if ($Failed.Count -gt 0) {
    Write-Host "Skipped/unavailable repos:" -ForegroundColor Yellow
    $Failed | ForEach-Object { Write-Host "  - $_" -ForegroundColor Yellow }
}
