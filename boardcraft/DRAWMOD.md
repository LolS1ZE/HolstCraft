# DrawMod — HolstCraft

Актуальная инструкция пользователя находится в README.md. Основа приложения — FigCraft; PhotoCraft встроен через `crates/ui-egui/src/embedded.rs` с родными меню, инструментами и модульным докингом. В DrawMod фиксированная правая панель FigCraft скрывается.

Интеграция доски находится в `vendor/figcraft/crates/ui-egui/src/drawmod.rs`. Слои хранятся в `drawmod.master.pcraft` внутри pluginData фрейма. В `drawmod.state.v1` записаны размеры, история изменения размеров и связи между объектами доски и слоями. Масштабирование фрейма сохраняет исходное разрешение. Для быстрых снимков доски pluginData использует Shared/Arc с копированием при записи.

В режиме «Рисование» активный фрейм отображает только живой документ PhotoCraft. Заливка фрейма передаётся слою Background. Скрытие слоя убирает его с экрана в обоих режимах. Другие фреймы и референсы рисует доска.

## Синхронизация слоёв

Файл, перетащенный на фрейм, становится отдельным слоем. При вставке из буфера в выделенный фрейм изображение размещается по центру. Чтобы привязать старую картинку, которая лежит на странице поверх фрейма, выделите её и включите «Рисование». Если привязки нет, перетащите её внутрь фрейма в панели «Слои».

Открытый холст принимает правки из «Дизайна» после завершения действия. Другие холсты синхронизируются при открытии или экспорте. Удаление работает в обе стороны. Слой, перенесённый на другой холст, получает собственную связь в новом документе. Нативные группы сохраняют иерархию. Зависимые слои с масками и режимами наложения защищены в «Дизайне» и отображаются через сводное изображение. Исходные векторы редактируются в «Дизайне».

После мазка подготавливаются изменившиеся растровые слои и нативный документ в фоновом потоке. Сохранение и смена режима или холста дожидаются актуальной версии. Для проверки запустите `drawmod_storage_check.exe --artist` или всю проверку без параметров. Тест использует собственную доску, сгенерированные изображения и кнопки PhotoCraft.

Цветовая гамма и native-настройки панелей сохраняются в Prefs.raster_workspace. Настройки HolstCraft содержат шаблоны, произвольные цвета и сброс. Панель параметров получает естественную высоту вместо жёстких 38 точек.

Сборка описана в README.md. Поддерживаются повёрнутые фреймы. Предельный размер холста составляет 64 Мп и 16 384 пикселя по каждой стороне. Совместимость PSD зависит от PhotoCraft.

2026-12-11: добавлены отдельные растровые узлы с ключом holstcraft.layer.v1; Stored.links связывает node/layer/protected, Stored.background хранит id нативного Background. Ключи добавлены с serde(default), существующие проекты читаются. Простые слои показываются непосредственно; защищённые узлы не рисуют независимые пиксели, вместо них показывается сводный preview. Design-изображения импортируются через рендер в системе координат исходного мастера. Нативные операции выполняются через Session.edit и команды PhotoCraft, без нового растрового движка.

Обрезка исправляется на уровне viewport PhotoCraft: видимый clip заменяет прямоугольник Canvas, центр камеры вычисляется из его положения относительно полного фрейма. Это важно: clip_rect внешнего egui Ui недостаточен для нативных paint slots. Регрессия проверяет реальные выходные ClippedShape без открытия окон.

Brush recovery: Editor.import uses photocraft_format::load_from_bytes (preserve_ids), while import_named remains an external import. Native IDs in Stored.links/background must survive frame switching and editor recreation. The regression explicitly discards the editor mid-run, reloads it and then paints using regular multi-frame pointer events. Native command forwarding is exposed through State.command for engine-backed integration checks.

Performance: host synchronization and board preview cache use Weak<Document> identity, so view-only ds.revision changes do not invalidate them. Source document mutations via Arc::make_mut detach the weak identity and invalidate correctly. Full source base64 is only cloned on a real flush. Resize-only flush retains MASTER bytes and existing preview assets. Stored.background_fill is serde(default) for old boards.
