$ErrorActionPreference = 'Stop'
$cargoExe = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
$buildTarget = Join-Path $PSScriptRoot 'vendor\photocraft\target'
$env:CARGO_TARGET_DIR = $buildTarget
Push-Location (Join-Path $PSScriptRoot 'vendor\figcraft')
try {
    & $cargoExe +stable build --locked -p figcraft -j 4
    if ($LASTEXITCODE -ne 0) { throw 'FigCraft + DrawMod build failed.' }
    Copy-Item -LiteralPath (Join-Path $buildTarget 'debug\figcraft.exe') -Destination (Join-Path $buildTarget 'debug\figdraw.exe')
} finally { Pop-Location }
