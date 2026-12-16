HolstCraft • Windows x64 • 16.12.2026
Распакуйте архив целиком в короткий путь, например C:\HC. Сохраните скрытые папки .git.

Запуск готовой версии от 14 декабря 2026
В HolstCraft-Windows-x64-test-20261214-180148 запустите Start HolstCraft.cmd.
Приложение хранит настройки в своей папке config. Rust для запуска не требуется.

Продолжение разработки
Рабочая папка boardcraft содержит оба проекта с текущими изменениями. Сначала прочитайте CHECKPOINT.md, включая последнюю строку об отдельных слоях. Более ранние README.md и DRAWMOD.md описывают предыдущие этапы. Старые абсолютные пути в заметках относятся к исходному компьютеру.
Основные файлы интеграции находятся в vendor/figcraft/crates/ui-egui/src/drawmod.rs и vendor/photocraft/crates/ui-egui/src/embedded.rs.
В обоих репозиториях сохранён исходный неглубокий клон. Правки HolstCraft лежат в рабочих деревьях, включая новые файлы вне индекса. До обновления upstream сохраните текущую версию отдельным коммитом в каждом репозитории. Не применяйте патчи поверх этой копии.
Development содержит снимки этапов и патчи. Сведения о базовых версиях находятся в boardcraft/upstream.json.

Сборка из PowerShell в папке HolstCraft
Нужны Git, Rust stable x64 MSVC, Visual Studio Build Tools с C++ и Windows SDK. Первый запуск Cargo загружает зависимости через интернет.
$env:CARGO_TARGET_DIR = "$PWD\boardcraft\vendor\photocraft\target"
cargo +stable build --locked --manifest-path boardcraft/vendor/figcraft/Cargo.toml -p figcraft --bin figcraft --example drawmod_storage_check -j 4
& .\boardcraft\vendor\photocraft\target\debug\examples\drawmod_storage_check.exe
& .\boardcraft\vendor\photocraft\target\debug\figcraft.exe

Упаковка через boardcraft/tools/package-holstcraft.ps1 с параметром -Executable требует проверки локальных путей к VC Runtime и лицензиям шрифтов. Готовая версия уже содержит эти файлы.
Личные проекты, профили, ключи управления, журналы запуска, старые бинарные сборки и кэш компиляции исключены.
