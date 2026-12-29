param([switch]$Apple)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
function Assert-ToolExit([string]$Name) {
    if ($LASTEXITCODE -ne 0) {throw "$Name failed ($LASTEXITCODE)"}
}
try {
    if (Test-Path -LiteralPath .cargo-data) { $env:CARGO_HOME = Join-Path $PWD '.cargo-data' }
    cargo fmt --all -- --check
    Assert-ToolExit 'rustfmt'
    rustfmt --edition 2024 --check windows/src/app.rs
    Assert-ToolExit 'Win32 format'
    cargo clippy --workspace --locked --offline --all-targets -- -D warnings
    Assert-ToolExit 'clippy'
    cargo test --workspace --release --locked --offline
    Assert-ToolExit 'tests'
    cargo build --release --offline --locked --workspace
    Assert-ToolExit 'build'
    cargo run --release --locked --offline -p irism-core --example a_grade
    Assert-ToolExit 'A-grade'
    $start=Get-Date
    $smoke=Start-Process -FilePath "$PWD/target/release/Irism.exe" -WorkingDirectory "$PWD" -WindowStyle Hidden -ArgumentList '--smoke-test' -PassThru
    if (!$smoke.WaitForExit(30000) -or $smoke.ExitCode -ne 0) {throw 'Win32 smoke test failed'}
    foreach ($name in 'ok.txt','session.irsp','frame.bmp','pen-test.png') {
        $file=Get-Item -LiteralPath "target/smoke/$name"
        if($file.Length -lt 1 -or $file.LastWriteTime -lt $start.AddSeconds(-1)) {throw "Output missing or stale: $name"}
    }
    Get-Content 'target/smoke/ok.txt'
    & .\tools\test-bridge.cmd
    Assert-ToolExit 'C bridge'
    if ($Apple) {
        # Cross-check Rust drawing and document code without compiling bundled C
        # libraries for Apple on a Windows host. Native builds use ipad/build.sh.
        cargo build --release --offline --locked -p irism-core --no-default-features --target aarch64-apple-ios --target aarch64-apple-ios-sim
        Assert-ToolExit 'Apple Rust builds'
        node tools/check-apple.mjs
        Assert-ToolExit 'Mach-O and C symbols'
    }
} finally {Pop-Location}
