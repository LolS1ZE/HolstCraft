$ErrorActionPreference = 'Stop'
$pointerFile = Join-Path $PSScriptRoot '.local\holstcraft-current.txt'
if (-not (Test-Path -LiteralPath $pointerFile)) { throw 'Run build-holstcraft.ps1 first.' }
$appExe = [System.IO.File]::ReadAllText($pointerFile).Trim()
if (-not (Test-Path -LiteralPath $appExe -PathType Leaf)) { throw 'HolstCraft executable is missing. Run build-holstcraft.ps1.' }
$settingsRoot = Join-Path $PSScriptRoot '.local\holstcraft-config'
$settingsPointer = Join-Path $PSScriptRoot '.local\holstcraft-config-current.txt'
if (Test-Path -LiteralPath $settingsPointer) {
    $settingsRoot = [System.IO.File]::ReadAllText($settingsPointer).Trim()
}
$previousRoot = Join-Path $PSScriptRoot '.local\figdraw-modular-config'
if (-not (Test-Path -LiteralPath $settingsRoot)) {
    New-Item -ItemType Directory -Path $settingsRoot -Force | Out-Null
    if (Test-Path -LiteralPath $previousRoot) {
        foreach ($file in (Get-ChildItem -LiteralPath $previousRoot -Recurse -File | Where-Object { $_.Name -notlike '*.lock' -and $_.Name -notlike '*.tmp' })) {
            $relative = $file.FullName.Substring($previousRoot.Length).TrimStart('\')
            $destination = Join-Path $settingsRoot $relative
            New-Item -ItemType Directory -Path (Split-Path $destination -Parent) -Force | Out-Null
            Copy-Item -LiteralPath $file.FullName -Destination $destination
        }
    }
}
$env:HOLSTCRAFT_CONFIG_DIR = $settingsRoot
$env:FIGCRAFT_CONFIG_DIR = $settingsRoot
Remove-Item Env:FIGDRAW_TEST_HIDDEN -ErrorAction SilentlyContinue
Start-Process -FilePath $appExe -WorkingDirectory $PSScriptRoot -WindowStyle Normal
