param(
    [ValidatePattern('^M[0-9]+(?:\.[0-9]+)*$')][string] $Version = 'M3',
    [switch] $PenTest
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression.FileSystem
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    $products = @('win-x64')
    if ($PenTest) { $products += 'pen-test' }
    foreach ($kind in $products) {
        $folder = "dist/Irism-$Version"
        if ($kind -eq 'pen-test') { $folder += '-pen-test' }
        $root = (Resolve-Path -LiteralPath $folder).Path
        $path = "dist/Irism-$Version-$kind.zip"
        $archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $path).Path)
        try {
            $map = @{}
            $total = 0L
            foreach ($file in Get-ChildItem -Recurse -File -LiteralPath $root) {
                $key = $file.FullName.Substring($root.Length + 1).Replace('\','/')
                $map[$key] = $file.FullName
                $total += $file.Length
            }
            if ($kind -eq 'win-x64' -and $Version -eq 'M3') {
                foreach($file in 'Irism.exe','Import-CSP.cmd','pose/runtime/python.exe','pose/runtime/THIRD-PARTY.txt','pose/model.safetensors','pose/tokenizer.json','pose/motion.safetensors','pose/language.safetensors','pose/predict.py','pose/MODEL-NOTICES.md','LICENSE.md','README.md','README.zh-CN.md','README.ja.md','README.ko.md','README.en.md'){
                    if(!$map.ContainsKey($file)){throw "Missing item $file"}
                }
                if(@($map.Keys | Where-Object { $_ -match '^knowledge/(?:pose-\d\d\.irsa|light-\d\d\.irsl)$'}).Count -ne 26){throw 'Atlas pages missing'}
            }
            $count = 0
            foreach ($entry in $archive.Entries) {
                if ([string]::IsNullOrEmpty($entry.Name)) { continue }
                $key = $entry.FullName.Replace('\','/')
                if (!$map.ContainsKey($key)) { throw "Unexpected item $key" }
                $stream = $entry.Open()
                try { $hash = (Get-FileHash -InputStream $stream).Hash } finally { $stream.Dispose() }
                $actual = (Get-FileHash -LiteralPath $map[$key]).Hash
                if ($hash -ne $actual) { throw "Archive mismatch $key" }
                $count++
                $map.Remove($key)
            }
            if ($map.Count -ne 0) { throw "Missing files $($map.Keys)" }
            Write-Output "Verified $count files ($total bytes) in $path"
        } finally { $archive.Dispose() }
        Write-Output "$((Get-FileHash -LiteralPath $path).Hash)  $path"
        if ($kind -eq 'win-x64') {
            $expected = (Get-Content -LiteralPath "$folder/SHA256.txt").Trim()
            $digest = (Get-FileHash -LiteralPath "$folder/Irism.exe").Hash
            if ($expected -ne "$digest  Irism.exe") { throw "Binary digest mismatch" }
            Write-Output "$digest  $folder/Irism.exe"
        }
    }
} finally { Pop-Location }
