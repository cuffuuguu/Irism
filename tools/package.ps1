param([ValidatePattern('^M[0-9]+(?:\.[0-9]+)*$')][string] $Version='M3')
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    if (Test-Path -LiteralPath .cargo-data) { $env:CARGO_HOME = Join-Path $PWD '.cargo-data' }
    $bin = Get-Item -LiteralPath 'target/release/Irism.exe'
    $out = Join-Path $PWD "dist/Irism-$Version"
    $notices = Join-Path $out 'notices'
    New-Item -ItemType Directory -Force -Path $notices | Out-Null
    Copy-Item -LiteralPath $bin.FullName -Destination $out
    Copy-Item -LiteralPath 'tools/Import-CSP.cmd','README.md','README.zh-CN.md','README.ja.md','README.ko.md','README.en.md','LICENSE.md' -Destination $out
    $atlas = Join-Path $PWD 'target/m3/knowledge-v2'
    $verifier=Join-Path $PWD 'target/release/examples/build_relight.exe'
    if (!(Test-Path -LiteralPath $verifier)) {throw 'Build build_relight first'}
    $parts=@(Get-ChildItem -LiteralPath $atlas -File | Where-Object { $_.Name -match '^(pose-\d\d\.irsa|light-\d\d\.irsl)$' })
    if ($parts.Count -ne 26) { throw 'Expected 13 pose and 13 light pages' }
    $knowledge=Join-Path $out 'knowledge'
    New-Item -ItemType Directory -Force -Path $knowledge|Out-Null
    foreach($part in $parts) {
        $dest=Join-Path $knowledge $part.Name
        if(!(Test-Path -LiteralPath $dest) -or (Get-FileHash -LiteralPath $dest).Hash -ne (Get-FileHash -LiteralPath $part.FullName).Hash){
            Copy-Item -LiteralPath $part.FullName -Destination $dest
        }
    }
    & $verifier $knowledge --verify
    if($LASTEXITCODE) {throw 'Packaged atlas verification failed'}
    $metadata = cargo metadata --locked --offline --filter-platform x86_64-pc-windows-msvc --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "Cargo metadata failed" }
    Copy-Item -LiteralPath 'core/resources/PROFILES.md' -Destination $notices
    $list = foreach ($dep in $metadata.packages | Where-Object source | Sort-Object name, version) {
        $folder = Split-Path -Parent $dep.manifest_path
        $name = "$($dep.name)-$($dep.version)"
        $files = @(Get-ChildItem -File -LiteralPath $folder | Where-Object Name -Match '^(licen[sc]e|copying|copyright|notice)')
        if (!$files -and $dep.name -eq 'brushkit-abr') { $files = @(Get-Item -LiteralPath 'tools/licenses/brushkit/LICENSE') }
        if (!$files -and $dep.name -match '^rust-motion-(psd|color|cms)$' -and $dep.license -match 'Apache-2.0') {
            $files = @(Get-Item -LiteralPath 'tools/licenses/apache/LICENSE-APACHE')
        }
        if (!$files) { throw "No license for $name" }
        $dir = Join-Path $notices $name
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        foreach($file in $files){Copy-Item -LiteralPath $file.FullName -Destination $dir}
        "$name   $($dep.license)   https://crates.io/crates/$($dep.name)/$($dep.version)"
    }
    $list | Set-Content -Path "$notices/dependencies.txt" -Encoding UTF8
    $rustdocs = Join-Path (rustc --print sysroot) 'share/doc/rust'
    if (Test-Path -LiteralPath "$rustdocs/COPYRIGHT-library.html") {
        Copy-Item -LiteralPath "$rustdocs/COPYRIGHT-library.html" -Destination $notices
        Copy-Item -LiteralPath "$rustdocs/licenses" -Destination $notices -Recurse -Force
    }
    Get-FileHash -LiteralPath "$out/Irism.exe" | ForEach-Object { "$($_.Hash)  Irism.exe" } | Set-Content "$out/SHA256.txt" -Encoding ASCII
    if ($Version -eq "M3") { & "$PSScriptRoot/pose_lab/bundle.ps1" -Destination (Join-Path $out "pose") }
    # Keep each section streamable. Validate the package separately before sharing.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive=Join-Path $PWD "dist/Irism-$Version-win-x64.zip"
    $staging=$archive+'.'+[guid]::NewGuid().ToString('N')+'.partial'
    $zip=[IO.Compression.ZipFile]::Open($staging,[IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($f in Get-ChildItem -LiteralPath $out -Recurse -File | Sort-Object FullName) {
            $key=$f.FullName.Substring($out.Length+1).Replace('\','/')
            $level=if ($f.Extension -eq '.irsl') { [IO.Compression.CompressionLevel]::NoCompression } else { [IO.Compression.CompressionLevel]::Fastest }
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$f.FullName,$key,$level) | Out-Null
        }
    } finally { $zip.Dispose() }
    if(Test-Path -LiteralPath $archive){
        Move-Item -LiteralPath $staging -Destination $archive -Force
    } else {
        [IO.File]::Move($staging,$archive)
    }
    Get-Item -LiteralPath "$out/Irism.exe","dist/Irism-$Version-win-x64.zip" | Format-Table Name,Length
} finally {Pop-Location}
