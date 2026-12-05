# Фінальний незалежний передрелізний аудит Glide 1.0.0 (`glide-ui` та `glide-cli`)

**Дата аудиту:** 2026-12-05  
**Репозиторій:** `/home/useeer/Documents/Default Project`  
**Перевірений коміт:** `be748aa` (`master`, робоче дерево на старті чисте)  
**Версії пакетів:** `glide-ui 1.0.0`, `glide-cli 1.0.0` (Rust edition `2024`, MSRV `1.95`, перевірено на `rustc 1.100.1`)  
**Режим:** лише аудит (жодні файли реалізації не змінювалися, публікація не виконувалася).

---

## 1. Резюме та фінальний вердикт

### Фінальний вердикт: **GO** (готово до релізу 1.0.0 у межах задекларованої платформної політики)

Незалежний фінальний аудит підтвердив, що реліз-кандидат `be748aa` повністю усунув усі 12 попередніх зауважень (`AUD-01` – `AUD-12`) без внесення регресій чи архітектурних дефектів. Декларативний рушій `.gld`, спрощене API `app(...).load(...).run()`, нативна інтеграція GPUI, рендеринг Liquid Glass і кастомних WGSL-ефектів на Linux Wayland (Vulkan та OpenGL), утиліта `glide-cli` (усі 7 команд і 3 шаблони), тримовна документація (EN/UK/RU) та архіви пакування обох крейтів пройшли незалежну перевірку.

**Підсумок дефектів:**
- **Critical:** 0
- **High:** 0
- **Medium:** 0
- **Low:** 0
- **Невирішені попередні зауваження:** 0

---

## 2. Незалежна перевірка 12 попередніх зауважень (`AUDIT.md`)

| ID | Попередня проблема | Статус у `be748aa` | Незалежні докази |
|---|---|---|---|
| `AUD-01` | Втрата робочого GPU-конвеєра при `SceneEffect::reload()` на помилці компіляції WGPU | **Вирішено** | У [effect.rs](file:///home/useeer/Documents/Default%20Project/src/effects/effect.rs#L298-L349) `reload_with` перевіряє `candidate.prepare_target(...)` для всіх живих пар `(device, format)` під блокуванням `previous` до підміни `self.source` і `self.pipelines`; додано `reload_for_window`. Тест `reload_retains_the_working_pipeline_when_wgpu_rejects_an_edit` пройшов на Vulkan. |
| `AUD-02` | Застарілий `CHANGELOG.md` і неактуальні лічильники тестів у `README.md` | **Вирішено** | [CHANGELOG.md](file:///home/useeer/Documents/Default%20Project/CHANGELOG.md#L1-L20), [README.md](file:///home/useeer/Documents/Default%20Project/README.md#L1-L98), [RELEASE_NOTES.md](file:///home/useeer/Documents/Default%20Project/RELEASE_NOTES.md#L1-L22) та [validation/GLIDE.md](file:///home/useeer/Documents/Default%20Project/validation/GLIDE.md#L1-L74) оновлені для `1.0.0` (`.gld`, `UiApp`, `glide-cli`, `RendererConfig`, `SceneEffect`, книги EN/UK/RU), застарілі цифри тестів із `README.md` прибрано. |
| `AUD-03` | Жорстко закодовані ID (`"control"`, `"tabs"`, `"menu"`) і локальний `node.key()` | **Вирішено** | У [view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L437-L440) формується префіксований за довжиною шлях `path = format!("{parent}{}:{}", node.key().len(), node.key())`, з якого виводяться `id` (`div().id(id)` на рядку `693`) і `control_id` (`{path}:control`) для `Button`, `Checkbox`, `Progress`, `Tabs`, `Menu`. |
| `AUD-04` | Тихе ігнорування помилок малювання `SceneLiquidGlass` / `SceneEffect` | **Вирішено** | [effects.rs](file:///home/useeer/Documents/Default%20Project/src/effects.rs#L162-L189) додає `report_paint_error` з 5-секундним тротлінгом і виводом через `log::warn!` (або `eprintln!`), підключений у `Glass::build_liquid()`, `.gld` `Glass` ([view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L531)) та `.gld` `effect` ([view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L679)). |
| `AUD-05` | Неінформативна помилка `effect:` у `.gld` поза Linux/FreeBSD | **Вирішено** | [view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L345-L350) повертає локалізовану за позицією діагностику про вимогу Linux/FreeBSD WGPU-рендерера та необхідність платформенного guard. |
| `AUD-06` | Повноекранні буфери `LensBlur`, `LoadOp::Load` і перестворення `BindGroup` щокадру | **Вирішено** | [pipeline.rs](file:///home/useeer/Documents/Default%20Project/src/effects/liquid_glass/pipeline.rs#L140-L207) виділяє проміжні текстури під максимальний обрізаний регіон лінзи (`backdrop_copy_region`), кешує `BlurBinding` (`targets` і `groups`) та використовує `wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)`. Тест `cropped_blur_reuses_targets_and_pass_bind_groups` пройшов на Vulkan. |
| `AUD-07` | Повне очищення кешу `PIPELINES` при 4 записах | **Вирішено** | [scene_backdrop.rs](file:///home/useeer/Documents/Default%20Project/src/effects/scene_backdrop.rs#L339-L345) витісняє лише найдавніший запис (`pipelines.remove(0)`) при досягненні 8 записів (LRU). Тест `reuses_recent_lens_pipelines_across_format_and_group_combinations` пройшов на Vulkan. |
| `AUD-08` | 5 попереджень `cargo clippy` у тестах `liquid_glass.rs` | **Вирішено** | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` завершився з кодом 0 без жодного попередження. |
| `AUD-09` | Обмеження граматики `.gld` (`else if`, порівняння, ключі `for`) | **Вирішено** | Обмеження (`<` як єдиний оператор порівняння, текстові/скінченні числові ключі, `else { if ... }` замість `else if`) задокументовані у всіх трьох книгах (`docs/{en,uk,ru}/book.md`). |
| `AUD-10` | Постійна 60 Hz перемальовка у `glide_gallery` | **Вирішено** | Pre-release приклад `glide_gallery` видалено у `be748aa` згідно з планом; приклад `examples/materials.rs` не запускає фоновий 60 Hz тікер. |
| `AUD-11` | Стандартна іконка Wayland `W` у `glide_gallery` | **Вирішено** | `glide_gallery` видалено; нативні застосунки мають `LaunchOptions::app_id` у [app.rs](file:///home/useeer/Documents/Default%20Project/src/app.rs#L127). |
| `AUD-12` | Перевизначення `unsafe_code = "deny"` для `vendor/gpui-ce` | **Вирішено** | `unsafe_code = "deny"` діє у [Cargo.toml](file:///home/useeer/Documents/Default%20Project/Cargo.toml#L157) та [glide-cli/Cargo.toml](file:///home/useeer/Documents/Default%20Project/glide-cli/Cargo.toml#L27); єдиний виняток ізольований у [src/native.rs](file:///home/useeer/Documents/Default%20Project/src/native.rs#L1-L9) для вендорованих модулів Linux і WGPU. |

---

## 3. Огляд ключових підсистем

### 3.1. Декларативний UI (`.gld`) та Rust API
- **Спрощений вхід:** `app("My App").load("ui/main.gld").run()` ([src/app/declarative.rs](file:///home/useeer/Documents/Default%20Project/src/app/declarative.rs#L24-L266)) коректно валідує розміри вікна, зчитує `GLIDE_RENDERER`, `GLIDE_GPU`, `GLIDE_HOT_RELOAD`, застосовує `Viewport` при старті та підключає `hot_reload`.
- **Стан, прив’язки та компоненти:** Двосторонній `bind` для `Input`, `Slider` і `Checkbox` ([src/gld/view/controls.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view/controls.rs#L26-L146)) зберігає внутрішній стан контролів між перемальовками. Кастомні Rust-компоненти через `View::component` ([src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L120-L128)) ізольовані від вбудованої валідації властивостей і отримують готові `children`.
- **Hot Reload:** `Watches` ([src/gld/reload.rs](file:///home/useeer/Documents/Default%20Project/src/gld/reload.rs#L75-L115)) перехоплює імпорти до прийняття документа й залишає попередній робочий UI та стан недоторканими при помилці.

### 3.2. Рендеринг, Liquid Glass та WGSL-шейдери
- **Бекенди та вибір GPU:** [src/renderer.rs](file:///home/useeer/Documents/Default%20Project/src/renderer.rs#L74-L291) не підміняє явно запитаний непідтримуваний бекенд (перевірено `glide doctor --renderer directx12` на Linux — явна відмова). На Windows `gpui_ce_platform` використовує `DirectXRenderer` (D3D11), а DX12 свідомо відкладено до `1.1.0`.
- **Liquid Glass:** [src/effects/liquid_glass.wgsl](file:///home/useeer/Documents/Default%20Project/src/effects/liquid_glass.wgsl#L1-L186) реалізує тонколінзову рефракцію, хроматичну дисперсію, адаптивний тінт, rim/specular/inner-shadow, зернистість і двопрохідне обрізане розмиття. GPU-тести підтверджують піксельні зміни для кожного параметра (`every_material_parameter_changes_rendered_pixels`) і точний readback.
- **Кастомні ефекти та шейдери:** Транзакційне гаряче перезавантаження перевірено і для `PreviewProgram`, і для `SceneEffect` (включно з помилками лінкування етапів у WGPU).

### 3.3. CLI (`glide-cli`)
Усі 7 команд (`new`, `init`, `run`, `build`, `check`, `fmt`, `doctor`) перевірені по коду ([glide-cli/src/main.rs](file:///home/useeer/Documents/Default%20Project/glide-cli/src/main.rs), [glide-cli/src/project.rs](file:///home/useeer/Documents/Default%20Project/glide-cli/src/project.rs)) та на практиці:
- `new` формує проєкт у тимчасовому каталозі та відмовляється перезаписувати існуючий шлях (`File exists`).
- `init` перевіряє наявність `[package]`, відхиляє віртуальні workspace, зберігає коментарі `Cargo.toml`, існуючі `.rs`-файли та існуючий `ui/main.gld` (`persist_noclobber`).
- Усі 3 шаблони (`minimal`, `desktop`, `mobile`) пройшли `fmt --check`, `check` та `build` (включно з `glide check --lib --target aarch64-linux-android` для `mobile`).
- `glide run --target aarch64-linux-android` коректно відхиляє запуск без Android Activity host.

### 3.4. Документація, ліцензії та пакування
- **Тримовні книги:** `bash validation/docs.sh` підтвердив структурний паритет `docs/en/book.md`, `docs/uk/book.md` і `docs/ru/book.md`, успішну компіляцію/виконання всіх 32 док-тестів і генерацію `rustdoc` з `RUSTDOCFLAGS='-D warnings'`.
- **Видалення Gallery:** Пошук по `src/`, `examples/`, `docs/`, `glide-cli/`, `Cargo.toml` підтвердив відсутність зламаних посилань на `glide_gallery` чи `examples/gallery`.
- **Пакування та ліцензії:** [LICENSE-APACHE](file:///home/useeer/Documents/Default%20Project/LICENSE-APACHE), [NOTICE](file:///home/useeer/Documents/Default%20Project/NOTICE), [glide-cli/LICENSE-APACHE](file:///home/useeer/Documents/Default%20Project/glide-cli/LICENSE-APACHE) і [glide-cli/NOTICE](file:///home/useeer/Documents/Default%20Project/glide-cli/NOTICE) коректні. `cargo package --locked --offline --workspace --allow-dirty` успішно запакував і скомпілював обидва архіви (`glide-ui`: 131 файл, `glide-cli`: 16 файлів).

---

## 4. Результати незалежних перевірок

| Перевірка | Команда | Результат |
|---|---|---|
| Тести workspace (`--all-features`) | `cargo test --locked --workspace --all-features --lib --bins` | **OK:** `glide-ui` 154 passed, 16 ignored; `glide-cli` 2 passed (0 failed) |
| Тести workspace (default + benches + examples) | `cargo test --locked --all-targets` | **OK:** 135 passed, 16 ignored, бенчмарк `benches/gld.rs` пройдено (`19.93 µs` / `2607.71 µs`) |
| GPU-тести ефектів (Vulkan) | `WGPU_BACKEND=vulkan cargo test --locked --all-features --lib effects:: -- --include-ignored` | **OK:** 20 passed, 0 failed |
| GPU-тести шейдерів (Vulkan) | `WGPU_BACKEND=vulkan cargo test --locked --all-features --lib shaders:: -- --include-ignored` | **OK:** 6 passed, 0 failed |
| Clippy і форматування | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings && cargo fmt --all -- --check` | **OK:** 0 попереджень, 0 помилок |
| Мінімальні фічі | `cargo check --locked --no-default-features` і `--features component` | **OK:** обидва пройшли |
| Документація і док-тести | `RUSTDOCFLAGS='-D warnings' bash validation/docs.sh` | **OK:** 32 doctests passed, паритет EN/UK/RU, HTML/rustdoc згенеровано |
| Релізна збірка | `cargo build --locked --release --workspace --examples` | **OK:** успішно |
| Пакування крейтів | `cargo package --locked --offline --workspace --allow-dirty` | **OK:** `glide-ui` (131 файл) і `glide-cli` (16 файлів) запаковані та перевірені збіркою |
| Крос-перевірка Windows GNU | `GPUI_RENDER_ALLOW_MISSING_DXBC=1 RC=llvm-windres cargo check --locked --workspace --target x86_64-pc-windows-gnu --lib --bins --examples` | **OK:** type-check пройшов |
| Крос-перевірка Android ARM64 | `cargo check --locked --target aarch64-linux-android --features android-host,component --example android_host --example android_apk` | **OK:** пройшла |
| `glide doctor` та негативні CLI-перевірки | `./target/debug/glide doctor`, `new` на існуючу теку, `--template unknown`, `doctor --renderer directx12`, `run --target aarch64-linux-android` | **OK:** виявлено RADV RENOIR, NVIDIA GTX 1650; усі негативні сценарії відхилені коректно |
| CLI-шаблони (`new`, `fmt`, `check`, `build`) | Генерація `minimal`, `desktop`, `mobile`, `fmt --check`, `check`, `build`, `check --lib --target aarch64-linux-android` | **OK:** усі пройшли |
| Офлайн-рендер шейдера | `cargo run --locked --example shader_preview -- examples/gradient.wgsl` | **OK:** валідний PPM (`P6 256 144 255`) |
| Живий графічний запуск (Wayland) | `GLIDE_RENDERER=vulkan ./target/release/examples/materials`, `GLIDE_RENDERER=opengl ./target/release/examples/materials`, `GLIDE_RENDERER=vulkan ./target/release/examples/minimal` | **OK:** усі три вікна успішно відкрилися на Wayland без панік чи помилок (завершені за `timeout 2`, код `124`) |

---

## 5. Матриця верифікації платформ

| Платформа | Реалізовано | Крос-перевірка | Перевірено в runtime | Статус у 1.0.0 |
|---|---|---|---|---|
| **Linux x86_64 (Wayland + Vulkan)** | Так | — | **Так** (усі тести, GPU readback, `materials`, `minimal`, `shader_preview`) | Підтримується і верифіковано |
| **Linux x86_64 (Wayland + OpenGL)** | Так | — | **Так** (живий запуск `materials` на Wayland; headless `WGPU_BACKEND=gl` має відомий `Device(Lost)` у `GLIDE.md`) | Підтримується (віконний запуск верифіковано) |
| **Linux X11 / FreeBSD** | Так | — | Ні (спільний WGPU-бекенд) | Заявлено з обмеженням runtime-перевірки |
| **Windows x86_64** | Так (D3D11 через GPUI-CE) | **Так** (`x86_64-pc-windows-gnu`, без DXBC) | Ні | Заявлено як cross-checked; DX12 відкладено до 1.1.0 |
| **Android aarch64** | Так (`android-host`, `mobile` шаблон) | **Так** (`android_host`, `android_apk`, `glide check --lib`) | Ні (APK на пристрої не запускався) | Заявлено з відкритою перевіркою APK/пристрою |
| **macOS / iOS / WebAssembly** | Частково (без WGPU-сцени) | Поза поточним прогоном | Ні | Свідомо відкладено |

---

## 6. Явні обмеження верифікації

1. Нативна збірка та runtime на **Windows** (зокрема генерація DXBC і D3D11 у вікні) на цьому Linux-хості не виконувалися.
2. Пакування Android **APK** та виконання на реальному пристрої **Android** не виконувалися.
3. Runtime на **FreeBSD**, **macOS**, **iOS**, **WebAssembly**, окремий **X11**-сеанс, дробове DPI-масштабування, живий скрінрідер (Orca) та живі D-Bus-портали/трей у цьому аудиті не запускалися.
4. `cargo package` виконувався з прапорцем `--offline`, оскільки пісочниця не має мережевого доступу до `index.crates.io`.
