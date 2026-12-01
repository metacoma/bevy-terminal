# bevy_terminal: миграция 0.18 → 0.19 и опора для 0.20.1

## 1. Статус работы

- Локальный репозиторий: `/home/sriabin/spaces/bevy-terminal`
- Источник: `https://github.com/clankercode/bevy-terminal`
- Исходная ревизия: `0534d11` (`update demo`)
- Рабочая ветка: `bevy-0.19`
- Коммит миграции: `5ca66e0` — `Port bevy_terminal to Bevy 0.19`
- Форк: `https://github.com/metacoma/bevy-terminal`
- Ветка в форке: `https://github.com/metacoma/bevy-terminal/tree/bevy-0.19`
- Локальный remote `fork` указывает на форк; ветка `bevy-0.19` отслеживает `fork/bevy-0.19`.

## 2. Окружение проверки

- `rustc 1.99.1`
- `cargo 1.99.1`
- `bevy 0.19.1`
- `alacritty_terminal 0.25.1`
- `cosmic-text 0.18`
- Linux/Wayland, GNOME; терминальный GUI проверялся через `computer_use_linux` + `ydotool`.

## 3. Что было сделано для Bevy 0.19

### 3.1. Зависимости

`Cargo.toml` (workspace):

```toml
bevy = "0.19"
```

`Cargo.lock` пересобран; в lockfile зафиксирован `bevy 0.19.1`.

### 3.2. `ShaderStorageBuffer` → `ShaderBuffer`

В Bevy 0.19 `ShaderStorageBuffer` переименован в `ShaderBuffer`
(`GpuShaderStorageBuffer` → `GpuShaderBuffer`).

Затронуты:

- `crates/bevy_terminal/src/render/material.rs`
- `crates/bevy_terminal/src/render/material3d.rs`
- `crates/bevy_terminal/src/render/systems.rs`
- `crates/bevy_terminal/src/resize.rs`
- `crates/bevy_terminal/src/render/cell_buffer.rs` (комментарий)
- `crates/bevy_terminal/src/lib.rs` (документация)

### 3.3. `Assets::get_mut` и `AssetMut`

В 0.19 `Assets::get_mut` возвращает `AssetMut<'_, A>` вместо `&mut A`.
Поэтому в `atlas.rs`, `systems.rs` и `resize.rs` добавлены явные `mut`-биндинги
и передача через `&mut image`.

Основные места:

- `crates/bevy_terminal/src/render/atlas.rs`
  - `let Some(mut image) = images.get_mut(...)`
  - `atlas.rasterize_glyph(key, font_size, &mut image)`
  - заимствование `images` ограничено блоком, чтобы после него можно было
    снова вызвать `grow_atlas(images)`.
- `crates/bevy_terminal/src/render/systems.rs`
  - `if let Some(mut ssbo) = ssbo_assets.get_mut(...)`
  - `if let Some(mut mat) = materials.get_mut(...)`
- `crates/bevy_terminal/src/resize.rs`
  - `if let Some(mut ssbo) = ...`
  - `if let Some(mut mat) = ...`
  - `if let Some(mut mesh) = ...`

### 3.4. Синхронизация флагов выделения

Найден и исправлен баг: при частичном damage терминала
обновлялись только повреждённые строки, поэтому `FLAG_SELECTED` оставался
только на одной/нескольких ячейках, а не на всём диапазоне выделения.

В `crates/bevy_terminal/src/pty/bridge.rs`:

- если `lines` не пуст, сначала перепаковываются повреждённые строки;
- затем, если есть selection или ранее были выставлены `FLAG_SELECTED`,
  флаги выделения синхронизируются по всей сетке.

Это критично для визуального selection-overlay при drag.

### 3.5. Атлас глифов и артефакты

В `crates/bevy_terminal/src/render/atlas.rs` атлас переведён на
`ImageSampler::nearest()`:

```rust
image.sampler = ImageSampler::nearest();
```

Причина: ячейки атласа плотно упакованы, и линейная фильтрация давала
«подчёркивания»/полосы на границах ячеек. С nearest-фильтрацией текст стал
чистым.

Альтернатива для следующего рефакторинга: оставить linear, но добавить
padding между ячейками атласа и корректировать UV.

### 3.6. API демки, изменившиеся в 0.19

- `DirectionalLight`/`PointLight`: `shadows_enabled` → `shadow_maps_enabled`
  в `mode_3d.rs` и `mode_command_deck.rs`.
- `TextFont::font_size` теперь `FontSize`:
  - `font_size: 13.0.into()` в `main.rs`
  - `font_size: 14.0.into()` в `mode_command_deck.rs`

### 3.7. Документация и пример

- `README.md`: таблица совместимости обновлена на Bevy 0.19.
- `CHANGELOG.md`: добавлен раздел о миграции на 0.19.
- Добавлен `crates/bevy_terminal/examples/single_terminal.rs` — минимальное
  приложение с одним терминалом для проверки.

## 4. Проверка

Выполнено:

```bash
cd /home/sriabin/spaces/bevy-terminal
cargo build --workspace --all-targets
cargo test --workspace
```

Результат:

- сборка: успешно;
- тесты: успешно (76 unit-тестов, 3 integration-теста, 1 doctest);
- `cargo clippy --workspace --all-targets`: проходит без ошибок;
  остаются только старые предупреждения демки/крейта.

Запуск:

```bash
cargo run -p bevy_terminal --example single_terminal
```

Проверено в реальном окне:

- приложение запускается;
- PTY-терминал стартует;
- ввод букв работает;
- `Enter` даёт вывод:

```text
$ echo final check
final check
```

- выделение мышью проверено: синтетический drag через
  `MouseButtonInput` + `Window::set_cursor_position` создаёт диапазон,
  `selection_to_string()` возвращает выделенный текст, а shader рисует
  selection-overlay. В тесте было `SELECTED CELLS 60`.

Примечание: инструмент автоматизации `drag` в текущем окружении не
прокидывал нажатие кнопки в приложение, поэтому проверка выделения
делалась через инъекцию тех же сообщений, которые получает
`mouse_selection_system`. Сама логика drag в библиотеке при этом
используется штатная.

## 5. Известные ограничения / что не трогали

- 2D-режим `bevy_terminal_demo` с четырьмя терминалами конфликтует с
  глобальной `terminal_resize_system`: каждый терминал растягивается под
  размер окна, из-за чего панели перекрываются. Это не ошибка миграции
  0.18→0.19, а ограничение демки. Для чистой проверки используйте
  `single_terminal`.
- Не запускайте `cargo fmt --all` на этом репозитории без необходимости:
  rustfmt 1.99 переформатирует много старых файлов и создаёт большой
  посторонний diff. Форматируйте только изменяемые файлы.
- `Cargo.lock` в ветке обновлён под 0.19.1; при переходе на 0.20.1 его
  нужно пересобрать.

## 6. План миграции на Bevy 0.20.1

### Шаг 0. Ветка

```bash
cd /home/sriabin/spaces/bevy-terminal
git checkout bevy-0.19
git checkout -b bevy-0.20.1
```

### Шаг 1. Зависимость

В `Cargo.toml`:

```toml
bevy = "0.20.1"
```

Затем:

```bash
cargo update
cargo build --workspace --all-targets
```

Ожидаемые ошибки — прежде всего вокруг `ShaderBuffer` и WESL-шейдеров.

### Шаг 2. WESL-шейдеры

Bevy 0.20 полностью перешёл на WESL; naga_oil больше нет.
Наши шейдеры используют naga_oil-импорты, поэтому их нужно перевести.

Файлы:

- `assets/shaders/terminal.wgsl` → `assets/shaders/terminal.wesl`
- `assets/shaders/terminal_3d.wgsl` → `assets/shaders/terminal_3d.wesl`

Импорты:

```wgsl
// 0.19
#import bevy_sprite::mesh2d_vertex_output::VertexOutput
```

```wgsl
// 0.20
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
```

```wgsl
// 0.19
#import bevy_pbr::forward_io::VertexOutput
```

```wgsl
// 0.20
import bevy_pbr::render::forward_io::VertexOutput;
```

Замена `MATERIAL_BIND_GROUP`:

```wgsl
// 0.19
@group(#{MATERIAL_BIND_GROUP}) @binding(0)
```

```wgsl
// 0.20
@group(constants::MATERIAL_BIND_GROUP) @binding(0)
```

В `render/material.rs` и `render/material3d.rs` обновить пути:

```rust
"shaders/terminal.wesl".into()
"shaders/terminal_3d.wesl".into()
```

Проверить, что в 0.20 остаются доступными:
- `bevy::sprite_render::Material2dPlugin`
- `bevy::pbr::MaterialPlugin`
- `bevy::pbr::MeshMaterial3d`
- `bevy::prelude::Mesh2d` / `MeshMaterial2d`

Если путь импорта изменился, заменить на актуальный re-export.

### Шаг 3. `ShaderBuffer` API

В 0.20 `ShaderBuffer` хранит типизированные данные в `AlignedVec`, а
`set_data()` удалён.

Наши текущие вызовы:

```rust
// render/systems.rs:172, 297
ssbo.set_data(words);

// resize.rs:121
ssbo.set_data(words);
```

В 0.20 нужно заменить на очистку + добавление:

```rust
ssbo.clear();
ssbo.extend(words);
```

или:

```rust
ssbo.clear();
ssbo.extend_from_slice(&words);
```

Важно: `extend` **добавляет** данные, а не заменяет их. Поэтому перед
`extend` обязателен `clear()`, иначе буфер будет расти каждый кадр.

Конструкторы:

```rust
// 0.19
let ssbo = ShaderBuffer::from(words);
```

```rust
// 0.20
let ssbo = ShaderBuffer::from(words); // Vec<u32>, работает через From<Vec<T>>
```

Дополнительно в 0.20:

- `ShaderBuffer::new` принимает `Vec<T>`, а не `&[u8]`;
- `ShaderBuffer::with_size` принимает `u64`;
- `ShaderBuffer::resize_in_place` удалён — использовать `resize_buffer`
  или `resize`;
- поля `data` и `buffer_description` изменились; для чтения CPU-данных
  использовать `cast_slice::<T>()` / `cast_slice_mut::<T>()`.

В нашем коде прямого доступа к `ShaderBuffer.data` нет, поэтому основной
патч — только `set_data` → `clear` + `extend`.

### Шаг 4. `Sprite` и материалы

В 0.20 `Sprite` переведён на `Mesh2d` + `SpriteMaterial`; у `Sprite`
появилось поле `alpha_mode` (по умолчанию `Blend`).

Наш border-спрайт:

```rust
Sprite::from_color(BORDER_COLOR_UNFOCUSED, size)
```

`Sprite::from_color` в 0.20 сохраняется. Нужно проверить:
- порядок отрисовки Sprite с одинаковым Z;
- что `Sprite` не требует дополнительного `SpriteMaterial` в нашем
  сценарии;
- что `Material2d`/`Material` для терминала не конфликтуют с новым
  sprite-backend.

### Шаг 5. Текст демки

В 0.20 `TextFont::default()` использует `FontSize::Rem(1.)`.
В демке размеры заданы явно:

```rust
font_size: 13.0.into()
font_size: 14.0.into()
```

Проверить, что `From<f32> for FontSize` остаётся, и что `TextFont` в 0.20
не требует других полей. Если `.into()` перестанет работать — заменить на
`bevy::text::FontSize::Px(13.0)` / `FontSize::Px(14.0)`.

### Шаг 6. Остальные проверки

По migration guide 0.19→0.20 для нашего кода потенциально релевантны:

- `ShaderBuffer` — главный пункт;
- WESL-шейдеры — главный пункт;
- `Sprite` backend — проверить border;
- `TextFont::default()` — проверить демку;
- `Extraction is now generic over worlds` — мы не пишем свои extraction
  systems, но проверить `Material2dPlugin`/`MaterialPlugin`;
- `Several built-in schedules order their system sets weakly` — проверить,
  что `TerminalSet`-порядок (`Lifecycle → ExtractState`, `Input`,
  `Resize → Render → Cleanup`) остаётся корректным;
- `Some Entity::PLACEHOLDER values replaced with Option<Entity>` — в нашем
  коде `Entity::PLACEHOLDER` не используется;
- `WorldQuery trait no longer contains default implementations` — наши
  запросы стандартные, кастомных `WorldQuery` нет.

### Шаг 7. Команды поиска для рефакторинга

Перед/после изменений полезно выполнить:

```bash
rg -n "ShaderStorageBuffer|ShaderBuffer|set_data|with_size|resize_in_place" crates
rg -n "#import|MATERIAL_BIND_GROUP|\\.wgsl" assets crates
rg -n "Sprite::from_color|SpriteMaterial|Material2dPlugin|MaterialPlugin" crates
rg -n "font_size|TextFont|shadows_enabled|shadow_maps_enabled" crates
```

### Шаг 8. Проверка после 0.20.1

```bash
cargo build --workspace --all-targets
cargo test --workspace
cargo run -p bevy_terminal --example single_terminal
```

Критерии приёмки:

1. Приложение запускается.
2. Терминал стартует и показывает prompt.
3. Ввод букв работает.
4. Enter обрабатывается, вывод команды появляется.
5. Выделение мышью создаёт диапазон и рисует overlay.
6. `selection_to_string()` возвращает выделенный текст.
7. `cargo test --workspace` проходит.

## 7. Полезные ссылки

- Bevy 0.18 → 0.19 migration guide:
  `https://bevy.org/learn/migration-guides/0-18-to-0-19/`
- Bevy 0.19 → 0.20 migration guide:
  `https://bevy.org/learn/migration-guides/0-19-to-0-20/`
- WESL imports:
  `https://wesl-lang.dev/spec/Imports`
- Upstream repo:
  `https://github.com/clankercode/bevy-terminal`
- Fork:
  `https://github.com/metacoma/bevy-terminal`
