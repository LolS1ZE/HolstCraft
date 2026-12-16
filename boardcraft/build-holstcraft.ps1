$ErrorActionPreference = 'Stop'
$cargoExe = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
$buildTarget = Join-Path $PSScriptRoot 'vendor\photocraft\target'
$env:CARGO_TARGET_DIR = $buildTarget
Push-Location (Join-Path $PSScriptRoot 'vendor\figcraft')
try {
    & $cargoExe +stable build --locked -p figcraft -j 4
    if ($LASTEXITCODE -ne 0) { throw 'HolstCraft build failed.' }
    $buildName = 'HolstCraft-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.exe'
    $buildFile = Join-Path $buildTarget ('debug\' + $buildName)
    Copy-Item -LiteralPath (Join-Path $buildTarget 'debug\figcraft.exe') -Destination $buildFile
    New-Item -ItemType Directory -Path (Join-Path $PSScriptRoot '.local') -Force | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $PSScriptRoot '.local\holstcraft-current.txt'),$buildFile)
} finally { Pop-Location }
