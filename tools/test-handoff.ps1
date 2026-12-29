# Run after cargo build --locked --offline --release --workspace.
# Each run creates a separate copy so the artist's trial card is never reused.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
function Assert-HandoffStep([string]$Name) {
    if ($LASTEXITCODE -ne 0) { throw "$Name failed ($LASTEXITCODE)" }
}
Push-Location -LiteralPath $root
try {
    if (Test-Path -LiteralPath '.cargo-data') { $env:CARGO_HOME = Join-Path $root '.cargo-data' }
    cargo build --offline --locked -p irism-core --example pen_card
    Assert-HandoffStep 'Build card example'
    & .\tools\test-bridge.cmd
    Assert-HandoffStep 'C bridge'
    $card = (Resolve-Path -LiteralPath 'target/debug/examples/pen_card.exe').Path
    $bridge = (Resolve-Path -LiteralPath 'target/smoke/test_bridge.exe').Path
    $run = Join-Path $root ('target/handoff-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path (Join-Path $run 'target') -Force | Out-Null
    Push-Location -LiteralPath $run
    try {
        & $card
        Assert-HandoffStep 'Desktop creates original'
        & $bridge --pen-card
        Assert-HandoffStep 'C host edits trial layer'
        & $card check
        Assert-HandoffStep 'Desktop reopens, checks previous layers and adds one layer'
        & $bridge --pen-return
        Assert-HandoffStep 'C host verifies both revisions'
        Write-Output (Join-Path $run 'target/pen-check')
    } finally { Pop-Location }
} finally { Pop-Location }
