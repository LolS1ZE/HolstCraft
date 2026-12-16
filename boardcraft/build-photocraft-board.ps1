$ErrorActionPreference = 'Stop'
$cargoExe = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path -LiteralPath $cargoExe)) { throw 'Rust/Cargo not found. Install Rust with rustup.' }
Push-Location (Join-Path $PSScriptRoot 'vendor\photocraft')
try {
    & $cargoExe +stable build --locked -p photocraft -j 4
    if ($LASTEXITCODE -ne 0) { throw 'Build failed. See Cargo output above.' }
    Copy-Item -LiteralPath 'target\debug\photocraft.exe' -Destination 'target\debug\boardcraft.exe'
} finally {
    Pop-Location
}
