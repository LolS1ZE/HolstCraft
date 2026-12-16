# DrawMod — HolstCraft

Актуальная инструкция пользователя находится в README.md. Основа приложения — FigCraft; PhotoCraft встроен через `crates/ui-egui/src/embedded.rs` с родными меню, инструментами и модульным докингом. В DrawMod фиксированная правая панель FigCraft скрывается.

Интеграция доски: `vendor/figcraft/crates/ui-egui/src/drawmod.rs`. Слои хранятся в `drawmod.master.pcraft` внутри pluginData фрейма; `drawmod.state.v1` содержит исходное разрешение, размеры и историю; отдельный дочерний узел содержит PNG-превью. Масштабирование фрейма не переписывает мастер. PluginData использует Shared/Arc с копированием при записи для быстрых снимков доски.

Встраивание отключает standalone-фильтрацию движения указателя PhotoCraft. Поверх доски растровый холст имеет прозрачную подложку, чтобы показывать заливку фрейма. В Design остаётся штатное взаимодействие FigCraft.

Цветовая гамма и native-настройки панелей сохраняются в Prefs.raster_workspace. Настройки HolstCraft содержат шаблоны, произвольные цвета и сброс. Панель параметров получает естественную высоту вместо жёстких 38 точек.

Сборка и проверка: см. README.md. Ограничения: неповёрнутые фреймы, новые документы до 64 Мп и стороны 16384; совместимость PSD зависит от PhotoCraft. UI ещё требует проверки всех инструментов.

2026-12-11: добавлены отдельные растровые узлы с ключом holstcraft.layer.v1; Stored.links связывает node/layer/protected, Stored.background хранит id нативного Background. Ключи добавлены с serde(default), существующие проекты читаются. Простые слои показываются непосредственно; защищённые узлы не рисуют независимые пиксели, вместо них показывается сводный preview. Design-изображения импортируются через рендер в системе координат исходного мастера. Нативные операции выполняются через Session.edit и команды PhotoCraft, без нового растрового движка.

Обрезка исправляется на уровне viewport PhotoCraft: видимый clip заменяет прямоугольник Canvas, центр камеры вычисляется из его положения относительно полного фрейма. Это важно: clip_rect внешнего egui Ui недостаточен для нативных paint slots. Регрессия проверяет реальные выходные ClippedShape без открытия окон.

Brush recovery: Editor.import uses photocraft_format::load_from_bytes (preserve_ids), while import_named remains an external import. Native IDs in Stored.links/background must survive frame switching and editor recreation. The regression explicitly discards the editor mid-run, reloads it and then paints using regular multi-frame pointer events. Native command forwarding is exposed through State.command for engine-backed integration checks.

Performance: host synchronization and board preview cache use Weak<Document> identity, so view-only ds.revision changes do not invalidate them. Source document mutations via Arc::make_mut detach the weak identity and invalidate correctly. Full source base64 is only cloned on a real flush. Resize-only flush retains MASTER bytes and existing preview assets. Stored.background_fill is serde(default) for old boards.
