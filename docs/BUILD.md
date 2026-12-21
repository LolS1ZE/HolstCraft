# Сборка HolstCraft

[Готовые приложения и инструкция](../README.md#скачать) · [Устройство холста](../boardcraft/DRAWMOD.md)

Общий исходный код находится в `boardcraft/vendor`. Пакет Cargo называется `figcraft`, а приложение открывается под именем HolstCraft. Редактор PhotoCraft подключён из соседней папки. Первый запуск Cargo загружает зависимости из GitHub и crates.io.

Выполняйте команды из корня репозитория. Для обеих платформ нужны Git и Rust stable, установленный через [rustup](https://rustup.rs/). В сборке Fedora 45 использовался Rust 1.100.1.

## Fedora 45 x86_64

Установите инструменты сборки, если их ещё нет.

```bash
sudo dnf install git gcc gcc-c++ make cmake pkgconf-pkg-config
```

Соберите и запустите приложение.

```bash
bash boardcraft/tools/build-holstcraft-linux.sh
./boardcraft/dist/HolstCraft-Linux-x86_64/HolstCraft
```

Скрипт собирает версию для разработки с оптимизацией растеризации, геометрии, интерфейса и передачи пикселей. Для машин с 8 ГБ ОЗУ по умолчанию используется одно задание Cargo. Число заданий можно изменить через `CARGO_BUILD_JOBS`.

По умолчанию настройки и восстановление находятся в `~/.config/HolstCraft/`. Если задан `XDG_CONFIG_HOME`, приложение использует каталог `HolstCraft` внутри него.

## Windows x64

Установите Rust stable для MSVC x64 и Visual Studio Build Tools с компонентами C++ и Windows SDK. Запустите в PowerShell.

```powershell
.\boardcraft\build-holstcraft.ps1
.\boardcraft\start-holstcraft.ps1
```

Скрипт сборки создаёт версионный EXE в `boardcraft\vendor\photocraft\target\debug`. Скрипт запуска читает его путь из `boardcraft\.local\holstcraft-current.txt`. Для сборки из исходников настройки по умолчанию лежат в `boardcraft\.local\holstcraft-config`, для готового ZIP — в папке `config` рядом с приложением.

Для проверки хранения слоёв и переключения режимов выполните в PowerShell.

```powershell
$env:CARGO_TARGET_DIR = "$PWD\boardcraft\vendor\photocraft\target"
cargo +stable build --locked --manifest-path boardcraft/vendor/figcraft/Cargo.toml -p figcraft --example drawmod_storage_check -j 4
& .\boardcraft\vendor\photocraft\target\debug\examples\drawmod_storage_check.exe
```

Скрипт `boardcraft/tools/package-holstcraft.ps1` предназначен для переносного Windows ZIP. Перед упаковкой проверьте пути к VC Runtime и лицензиям шрифтов.

## Где продолжить разработку

- [Состояние интеграции](../boardcraft/CHECKPOINT.md) и [базовые версии](../boardcraft/upstream.json).
- [Связь фреймов и слоёв в FigCraft](../boardcraft/vendor/figcraft/crates/ui-egui/src/drawmod.rs) и [встроенный редактор PhotoCraft](../boardcraft/vendor/photocraft/crates/ui-egui/src/embedded.rs).
- Папка [Development](../Development) содержит исторические снимки и патчи. Изменения HolstCraft уже включены в рабочие исходники. Старые абсолютные пути в заметках относятся к исходному компьютеру.
