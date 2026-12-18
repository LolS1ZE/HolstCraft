param([string]$Executable)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
if (-not $Executable) { $Executable = [IO.File]::ReadAllText((Join-Path $projectRoot '.local/holstcraft-current.txt')).Trim() }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$distribution = Join-Path $projectRoot 'dist'
$packageName = "HolstCraft-Windows-x64-test-$stamp"
$stage = Join-Path $distribution $packageName
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Copy-Item -LiteralPath $Executable -Destination (Join-Path $stage 'HolstCraft.exe')
# Keep the tested code, but launch the distributed GUI without a debug console window.
$packagedExe = Join-Path $stage 'HolstCraft.exe'
$peBytes = [IO.File]::ReadAllBytes($packagedExe)
$peStart = [BitConverter]::ToInt32($peBytes, 60)
if ([BitConverter]::ToUInt16($peBytes, $peStart + 4) -ne 0x8664) { throw 'Expected Windows x64 executable' }
[BitConverter]::GetBytes([uint16]2).CopyTo($peBytes, $peStart + 24 + 68)
[BitConverter]::GetBytes([uint32]0).CopyTo($peBytes, $peStart + 24 + 64)
[IO.File]::WriteAllBytes($packagedExe, $peBytes)
$runtime = 'C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools/VC/Redist/MSVC/14.44.35112/x64/Microsoft.VC143.CRT/vcruntime140.dll'
if (-not (Test-Path -LiteralPath $runtime)) { throw 'VC runtime redistributable not found' }
Copy-Item -LiteralPath $runtime -Destination $stage
[IO.File]::WriteAllText((Join-Path $stage 'portable'), '')
[IO.File]::WriteAllText((Join-Path $stage 'portable.txt'), '')
$launcher = @'
@echo off
setlocal
cd /d "%~dp0"
set "HOLSTCRAFT_CONFIG_DIR=%~dp0config"
set "FIGCRAFT_CONFIG_DIR=%~dp0config"
set "FIGCRAFT_CONTROL_PORT="
set "FIGDRAW_TEST_HIDDEN="
if not exist "%~dp0config" mkdir "%~dp0config"
start "" "%~dp0HolstCraft.exe" %*
'@
[IO.File]::WriteAllText((Join-Path $stage 'Start HolstCraft.cmd'), $launcher, [Text.Encoding]::ASCII)
$readme = @'
HolstCraft — тестовая сборка для Windows x64

1. Распакуйте ВЕСЬ архив в обычную папку, например Documents/HolstCraft.
2. Запустите Start HolstCraft.cmd. Rust и папка исходников не нужны.
3. Настройки и аварийные копии появятся в подпапке config рядом с программой.
   Для передачи другим людям используйте исходный ZIP: в config могут быть ваши работы.

Рекомендуется Windows 10/11 x64 с актуальным видеодрайвером.
Это сборка для тестирования: сохраняйте важные работы отдельными копиями.
Исполняемый файл большой, поскольку это текущая отладочная сборка.

Проверка:
- Создать холст растягиванием, открыть «Рисование», кистью нарисовать штрих.
- Вернуться в «Дизайн», проверить слои и изображение, снова открыть «Рисование».
- Палитра приложения: главное меню → «Цветовая гамма приложения…».
- Для планшета выбрать Windows Ink или WinTab в настройках и перезапустить приложение.

Основа: FigCraft и PhotoCraft, ArtCraft Team и участники проектов.
Это изменённая экспериментальная сборка HolstCraft, не официальный релиз этих проектов.
Лицензии и уведомления об исходных компонентах находятся в licenses.
vcruntime140.dll: Microsoft Visual C++ Runtime, распространяемый компонент Microsoft.
'@
[IO.File]::WriteAllText((Join-Path $stage 'README.txt'), $readme, [Text.UTF8Encoding]::new($true))
foreach ($component in @('figcraft','photocraft')) {
    $source = Join-Path $projectRoot "vendor/$component"
    $notices = Join-Path $stage "licenses/$component"
    New-Item -ItemType Directory -Path $notices -Force | Out-Null
    foreach ($name in @('LICENSE-MIT','LICENSE-APACHE','NOTICE','ATTRIBUTION.md')) {
        if (Test-Path -LiteralPath (Join-Path $source $name)) { Copy-Item -LiteralPath (Join-Path $source $name) -Destination $notices }
    }
    foreach ($asset in (Get-ChildItem -LiteralPath (Join-Path $source 'assets') -File -Recurse | Where-Object { $_.Name -match '^(LICENSE|OFL)' })) {
        $relative = $asset.FullName.Substring($source.Length).TrimStart('\')
        $destination = Join-Path $notices $relative
        New-Item -ItemType Directory -Path (Split-Path $destination -Parent) -Force | Out-Null
        Copy-Item -LiteralPath $asset.FullName -Destination $destination
    }
}
$eguiFonts = Join-Path $env:USERPROFILE '.cargo/git/checkouts/egui-057e9a0485eda407/c455004/crates/epaint_default_fonts/fonts'
$fontNotices = Join-Path $stage 'licenses/egui-fonts'
New-Item -ItemType Directory -Path $fontNotices -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $eguiFonts 'OFL.txt'),(Join-Path $eguiFonts 'emoji-icon-font-mit-license.txt') -Destination $fontNotices
$faceNotice = Join-Path $projectRoot 'vendor/photocraft/crates/algo/data/LICENSE-libfacedetection.txt'
if (Test-Path -LiteralPath $faceNotice) { Copy-Item -LiteralPath $faceNotice -Destination (Join-Path $stage 'licenses/photocraft') }
$zip = Join-Path $distribution "$packageName.zip"
Compress-Archive -LiteralPath $stage -DestinationPath $zip -CompressionLevel Optimal
$hash = Get-FileHash -LiteralPath $zip -Algorithm SHA256
[IO.File]::WriteAllText("$zip.sha256", "$($hash.Hash)  $packageName.zip`r`n")
Get-Item -LiteralPath $zip | Select-Object FullName,Length
