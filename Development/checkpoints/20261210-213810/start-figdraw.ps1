$ErrorActionPreference = 'Stop'
$appExe = Join-Path $PSScriptRoot 'vendor\photocraft\target\debug\figdraw.exe'
if (-not (Test-Path -LiteralPath $appExe)) { throw 'Run build-figdraw.ps1 first.' }
$env:FIGCRAFT_CONFIG_DIR = Join-Path $PSScriptRoot '.local\figdraw-config'
Start-Process -FilePath $appExe -WorkingDirectory $PSScriptRoot -WindowStyle Normal
