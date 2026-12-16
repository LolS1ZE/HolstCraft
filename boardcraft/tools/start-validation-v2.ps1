$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$env:HOLSTCRAFT_CONFIG_DIR = Join-Path $root '.local\holstcraft-validation-v2-config'
$env:FIGCRAFT_CONFIG_DIR = $env:HOLSTCRAFT_CONFIG_DIR
$env:FIGCRAFT_CONTROL_DIR = Join-Path $root '.local\figdraw-control'
$env:FIGDRAW_TEST_HIDDEN = '1'
$exe = Join-Path $root 'vendor\photocraft\target\debug\HolstCraft-validation-v2.exe'
Copy-Item -LiteralPath (Join-Path $root 'vendor\photocraft\target\debug\figcraft.exe') -Destination $exe
Start-Process -FilePath $exe -ArgumentList '--control','8795' -WorkingDirectory $root -WindowStyle Hidden -RedirectStandardError (Join-Path $root '.local\holstcraft-validation-v2-stderr.log') -PassThru | Select-Object Id
