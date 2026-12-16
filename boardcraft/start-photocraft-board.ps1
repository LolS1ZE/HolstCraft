$ErrorActionPreference = 'Stop'
$appExe = Join-Path $PSScriptRoot 'vendor\photocraft\target\debug\boardcraft.exe'
if (-not (Test-Path -LiteralPath $appExe)) { throw 'Build first: run build.ps1.' }
$env:BOARDCRAFT_BOARD = '1'
$env:BOARDCRAFT_PROJECT = Join-Path $PSScriptRoot 'projects\my-board'
$env:PHOTOCRAFT_CONFIG_DIR = Join-Path $PSScriptRoot '.local\config'
Start-Process -FilePath $appExe -WorkingDirectory $PSScriptRoot -WindowStyle Normal -ArgumentList '--new-instance'
