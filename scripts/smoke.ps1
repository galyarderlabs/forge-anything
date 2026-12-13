# Forge Anything smoke test (Windows). Mirrors scripts/smoke.sh:
# structural integrity, manifest parity, marketplace manifest.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Definition)
Set-Location $root
Write-Host "Starting Forge Smoke Test..."
$isSource = (Test-Path package.json) -and (Test-Path agents) -and (Test-Path skills) -and (Test-Path commands)
if ($isSource) {
    foreach ($dir in @("agents", "skills", "commands")) {
        if (-not (Test-Path $dir)) { Write-Host "Error: '$dir' missing"; exit 1 }
    }
    if (-not (Test-Path AGENTS.md)) { Write-Host "Error: AGENTS.md missing"; exit 1 }
    $version = (Get-Content package.json -Raw | ConvertFrom-Json).version
    foreach ($rel in @(".claude-plugin/plugin.json", ".codex-plugin/plugin.json", ".antigravity-plugin/plugin.json")) {
        $v = (Get-Content $rel -Raw | ConvertFrom-Json).version
        if ($v -ne $version) { Write-Host "Error: $rel version $v != package.json $version"; exit 1 }
    }
    $market = Get-Content .claude-plugin/marketplace.json -Raw | ConvertFrom-Json
    if ($market.plugins.Count -ne 1) { Write-Host "Error: marketplace must expose one plugin"; exit 1 }
    if (Test-Path CONVENTIONS.md) { Write-Host "Error: CONVENTIONS.md must not exist"; exit 1 }
}
Write-Host "---"
Write-Host "SMOKE TEST PASSED: Environment is operational."
