# Незалежний передрелізний аудит Glide 1.0.0 (`glide-ui`)

**Дата аудиту:** 2026-12-05

**Коміт:** `ab13502` (`master`)

**Версія пакета:** `glide-ui 1.0.0` (edition 2024, MSRV `1.95`, перевірено на `rustc 1.100.1`)

**Обсяг:** повний незалежний аудит вихідного коду (`src/`, `examples/`, `benches/`, `vendor/gpui-ce/`, `docs/`, `validation/`, `Cargo.toml`), збірки, тестів, Clippy, бенчмарків, документації, пакування та візуальної перевірки `glide_gallery` на Linux x86_64 (KDE Wayland).

**Режим:** лише аудит (без змін вихідного коду, без публікації чи змін у релізах).

---

## 1. Резюме та вердикт готовності до релізу

### Загальний вердикт: **Умовно готовий для Linux x86_64 (Wayland) / НЕ готовий до мультиплатформного релізу 1.0.0 без виправлення документації та застережень**

Glide 1.0.0 демонструє якісну інженерну базу: модульна архітектура чітко розділяє парсер і резолвер `.gld`, рендерер GPUI/WGPU, валідацію WGSL (Naga), ефекти Liquid Glass, систему анімацій та нативні інтеграції Linux/Wayland. На Linux x86_64 (Wayland + Vulkan) фреймворк компілюється, проходить усі базові, док- і GPU-тести, а `glide_gallery` реально відображає вікно з коректною рефракцією та розмиттям Liquid Glass (підтверджено візуально на RADV RENOIR).

Водночас незалежний аудит виявив **відсутність критичних блокерів на Linux Wayland**, але зафіксував **низько- та середньо-пріоритетні дефекти**, **непослідовність у релізній документації** (`CHANGELOG.md`, `README.md`) та **неперевіреність усіх не-Linux платформ у runtime** (Windows, FreeBSD, Android, macOS, iOS, WebAssembly).

**Підсумок підтверджених проблем:**
- **Critical:** 0
- **High:** 2 (`AUD-01`, `AUD-02`)
- **Medium:** 6 (`AUD-03` – `AUD-08`)
- **Low:** 4 (`AUD-09` – `AUD-12`)

---

## 2. Підтверджені дефекти

### [AUD-01] Втрата робочого GPU-конвеєра під час `SceneEffect::reload()` при помилці компіляції на GPU
- **Серйозність:** High
- **Файли та рядки:** [src/effects/effect.rs](file:///home/useeer/Documents/Default%20Project/src/effects/effect.rs#L297-L310), [src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L635-L637)
- **Першопричина:** `SceneEffect::reload()` виконує лише CPU-валідацію WGSL (`ShaderSource::parse`) і перевірку контракту прив’язок (`from_source`), після чого **перезаписує `self.pipelines = reloaded.pipelines`** (новим порожнім `Arc<Mutex<Vec<CachedPipeline>>>`), не чекаючи перевірки компіляції конвеєра у `wgpu` (`prepare()`). На відміну від `PreviewProgram::reload()`, де заміна відбувається лише після успішної компіляції GPU-конвеєра, у `SceneEffect::reload()` шийдер, який пройшов Naga, але не скомпілювався драйвером GPU, знищує попередній робочий конвеєр. Крім того, у `gld/view.rs` виклик `let _ = effect.paint(...)` мовчки ігнорує помилку.
- **Докази:** Код у `src/effects/effect.rs#L305-L309`:
  ```rust
  let source = ShaderSource::parse(&text).map_err(SceneEffectError::Shader)?;
  let reloaded = Self::from_source(source, Some(path))?.with_entry(self.entry.as_ref())?;
  self.source = reloaded.source;
  self.pipelines = reloaded.pipelines;
  ```
- **Відтворення:**
  1. Відкрити `SceneEffect` і відмалювати його у вікні.
  2. Зберегти WGSL, що синтаксично валідний у Naga, але відхиляється бекендом (наприклад, перевищення лімітів ресурсів або непідтримувана операція на цільовому форматі).
  3. Викликати `effect.reload()`. Поверне `Ok(true)`, але при наступному `paint()` ефект зникне замість збереження попередньої робочої версії.
- **Рекомендоване рішення:** Повернути стару `pipelines` (або компілювати/перевіряти конвеєр до підміни `self.source` та `self.pipelines`), а в `View` логувати/показувати помилку `effect.paint()` хоча б через `log::warn!` або статус.

---

### [AUD-02] Повністю застарілий `CHANGELOG.md` і неактуальні показники тестів у `README.md`
- **Серйозність:** High (релізна документація / відповідність 1.0.0)
- **Файли та рядки:** [CHANGELOG.md](file:///home/useeer/Documents/Default%20Project/CHANGELOG.md#L1-L73), [README.md](file:///home/useeer/Documents/Default%20Project/README.md#L60)
- **Першопричина:** Після 2 грудня 2026 (дати у `CHANGELOG.md`) у репозиторій було додано всю декларативну підсистему `.gld` (`gld::Document`, `gld::View`, Hot Reload), конфігурацію рендерера (`RendererConfig`, `RendererInfo`), `SceneEffect`, `LiquidGlassStyle` та приклад `glide_gallery` (коміти `a34ff9a`..`ab13502`), але `CHANGELOG.md` узагалі не містить згадок про `.gld`, `SceneEffect` чи `RendererConfig`. Водночас у таблиці підтримки в `README.md#L60` зазначені старі лічильники тестів GPUI-DE (`134 tests, 10 ignored, 22 doctests`), тоді як фактична кількість тестів у Glide 1.0.0 становить `153 lib tests + 13 ignored` (з `--all-features`) та `31 doctests` (перевірено запуском).
- **Докази:** Пряме читання `CHANGELOG.md#L1-L73` та `README.md#L60`, порівняння з виводом `cargo test --all-features --lib` (153 passed, 13 ignored) і `cargo test --doc --all-features` (31 passed).
- **Відтворення:** Відкрити `CHANGELOG.md` та `README.md` і порівняти з `git log -n 6 --oneline` та виводом `cargo test`.
- **Рекомендоване рішення:** Оновити `CHANGELOG.md` для версії `1.0.0` (включити `.gld`, `RendererConfig`, `SceneEffect`, `glide_gallery`, локалізовану книгу) та актуалізувати лічильники тестів і статус перевірки в `README.md`.

---

### [AUD-03] Жорстко закодовані ідентифікатори GPUI-елементів (`"control"`, `"tabs"`, `"menu"`) і локальний `node.key()` для `.gld`-елементів
- **Серйозність:** Medium
- **Файли та рядки:** [src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L404-L415), [src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L526-L560), [src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L646), [src/gld/view/catalog.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view/catalog.rs#L37), [src/gld/view/catalog.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view/catalog.rs#L57)
- **Першопричина:** У `View::render_node` обчислюється унікальний шлях у дереві `path` (рядок 404), який використовується для `Input`/`Slider`, `spring` та `fade_in_with_opacity`. Проте для `Button`, `Checkbox` і `Progress` передається фіксований ID `"control"` (`Button::new("control")`), для `Tabs` — `"tabs"`, для `Menu` — `"menu"`, а зовнішній `div().id(id)` на рядку 646 використовує локальний `node.key()` (наприклад `/0`, `/1`), а не `path`. Хоча зовнішній `div().id(...)` частково ізолює стек `ElementId` у GPUI для окремих елементів, використання однакових ID всередині (`"control"`, `"tabs"`, `"menu"`) унеможливлює точну адресацію елементів у тестах (`TestWindowExt::click("control", ...)` клікає лише перший знайдений) та створює ризик колізій стану/фокусу, якщо в одному контейнері рендериться кілька однотипних елементів без індивідуального зовнішнього ID.
- **Докази:** `src/gld/view.rs#L526, L544, L558` та `src/gld/view/catalog.rs#L37, L57`.
- **Рекомендоване рішення:** Використовувати унікальний `path` (або похідний `SharedString`) як для `div().id(...)`, так і для `Button::new(...)`, `Checkbox::new(...)`, `Progress::new(...)`, `TabBar::new(...)` і `Button::new(...)` у `Menu`.

---

### [AUD-04] Тихе ігнорування помилок малювання `SceneLiquidGlass` та `SceneEffect` у `.gld` і `Glass::build_liquid()`
- **Серйозність:** Medium
- **Файли та рядки:** [src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L494-L496), [src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L635-L637), [src/effects.rs](file:///home/useeer/Documents/Default%20Project/src/effects.rs#L140)
- **Першопричина:** Усі три інтеграції (`Glass` у `.gld`, `effect` у `.gld`, `Glass::build_liquid()`) виконують `let _ = lens.paint(...)` та `let _ = effect.paint(...)`. Якщо вікно створене через `glide_ui::gpui::application()` (без вбудованого WGPU-рендерера) або сталася втрата GPU-пристрою (`DeviceLost`), ефект мовчки не малюється без жодної діагностики чи логування.
- **Докази:** `src/gld/view.rs#L494`, `#L636`; `src/effects.rs#L140`.
- **Рекомендоване рішення:** Логувати помилки через `log::warn!` / `log::error!` (з обмеженням частоти, щоб не спамити на кожному кадрі) або відображати фолбек-стиль у `Glass` при `UnsupportedBackend`.

---

### [AUD-05] Властивість `effect:` у `.gld` робить документ невалідним на Windows, macOS, Android і WebAssembly
- **Серйозність:** Medium
- **Файли та рядки:** [src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs#L304-L322)
- **Першопричина:** У `View::prepare()` обробка `"effect"` повертає `cfg!(any(target_os = "linux", target_os = "freebsd"))`. На інших платформах будь-який `.gld`-файл із властивістю `effect:` падає з неінформативною помилкою `"invalid value for 'effect' on ..."` (а не з повідомленням про непідтримувану платформу або ігноруванням), що змушує авторів `.gld` вручну дублювати логіку в `if $scene-effects { ... }` (як це зроблено в `examples/gallery/gallery.gld#L71`).
- **Докази:** `src/gld/view.rs#L317`: `cfg!(any(target_os = "linux", target_os = "freebsd"))`.
- **Рекомендоване рішення:** Документувати цю поведінку явно в розділі 6 Книги, або повертати змістовну діагностику про платформенне обмеження, або ігнорувати `effect`/`effect-params` з попередженням на платформах без scene backdrop.

---

### [AUD-06] Неефективність `LensBlur`: дві повноекранні проміжні текстури, `LoadOp::Load` і перестворення `BindGroup` щокадру
- **Серйозність:** Medium (продуктивність GPU/VRAM)
- **Файли та рядки:** [src/effects/liquid_glass/pipeline.rs](file:///home/useeer/Documents/Default%20Project/src/effects/liquid_glass/pipeline.rs#L148-L200)
- **Першопричина:**
  1. `LensBlur::prepare()` виділяє дві текстури розміром із весь екран (`texture.size()`), навіть якщо лінза займає невелику частину вікна.
  2. `LensBlur::draw()` на **кожному кадрі** створює два нові `wgpu::BindGroup` (`pipeline.bind(...)`) для горизонтального та вертикального проходів розмиття замість їх кешування (на відміну від фінального проходу `SceneLiquidGlass`, де `BindGroup` кешується).
  3. Проходи розмиття використовують `wgpu::LoadOp::Load` разом із `set_scissor_rect`, що на тайлових GPU (мобільні/Android або інтегровані архітектури) спричиняє зайве завантаження попереднього вмісту буфера в тайлову пам’ять.
- **Докази:** `src/effects/liquid_glass/pipeline.rs#L178-L179`.
- **Рекомендоване рішення:** Кешувати `BindGroup` у `LensBlur` аналогічно до `LensBinding` у `scene_backdrop.rs` (перестворювати лише при зміні `backdrop` або `targets`). Розглянути `LoadOp::DontCare` (або `Clear`) для проміжних текстур у майбутній оптимізації.

---

### [AUD-07] Очищення всього глобального кешу конвеєрів `SceneLiquidGlass` при перевищенні 4 записів
- **Серйозність:** Medium
- **Файли та рядки:** [src/effects/scene_backdrop.rs](file:///home/useeer/Documents/Default%20Project/src/effects/scene_backdrop.rs#L312-L316)
- **Першопричина:** У `with_pipeline()` кеш `PIPELINES` має жорстке обмеження `if pipelines.len() >= 4 { pipelines.clear(); }`. Якщо застосунок використовує більше 4 комбінацій `(device, format, inherited)` (наприклад, кілька вікон з різними форматами та групами прозорості), кеш повністю очищається, що спричиняє повторну компіляцію WGSL-шейдерів та виділення нових `LensBlur`-текстур на кожному кадрі.
- **Докази:** `src/effects/scene_backdrop.rs#L314-L316`.
- **Рекомендоване рішення:** Замість `pipelines.clear()` видаляти лише найстаріший запис (LRU або `remove(0)`) або збільшити поріг із витісненням за втратою пристрою (`device_lost`).

---

### [AUD-08] Попередження `cargo clippy` у тестах `src/effects/liquid_glass.rs`
- **Серйозність:** Medium (якість коду / CI)
- **Файли та рядки:** [src/effects/liquid_glass.rs](file:///home/useeer/Documents/Default%20Project/src/effects/liquid_glass.rs#L572), [L604-L605](file:///home/useeer/Documents/Default%20Project/src/effects/liquid_glass.rs#L604-L605), [L618](file:///home/useeer/Documents/Default%20Project/src/effects/liquid_glass.rs#L618), [L630](file:///home/useeer/Documents/Default%20Project/src/effects/liquid_glass.rs#L630)
- **Першопричина:** `cargo clippy --all-targets --all-features` генерує 5 попереджень (`clippy::type_complexity` на рядку 572 та `clippy::chunks_exact_to_as_chunks` на рядках 604, 605, 618, 630).
- **Докази:** Прямий запуск `cargo clippy --all-targets --all-features` (код виходу 0, 5 попереджень).
- **Рекомендоване рішення:** Винести тип `type StyleEdit = (&'static str, fn(&mut LiquidGlassStyle));` і замінити `chunks_exact(4)` на `as_chunks::<4>().0.iter()` (або дозволити лінт у модулі тестів).

---

### [AUD-09] Обмеження синтаксису `.gld`: відсутність `else if`, операторів порівняння крім `<`, і булевих ключів у `for`
- **Серйозність:** Low
- **Файли та рядки:** [src/gld/parser.rs](file:///home/useeer/Documents/Default%20Project/src/gld/parser.rs#L235-L241), [L288-L292](file:///home/useeer/Documents/Default%20Project/src/gld/parser.rs#L288-L292), [src/gld/resolve.rs](file:///home/useeer/Documents/Default%20Project/src/gld/resolve.rs#L304-L312)
- **Першопричина:** Парсер підтримує лише `else { ... }` (без `else if`), з операторів порівняння — лише `<` між числами, а `for ... key ...` приймає лише `Text` або скінченні `Number`. Хоча це переважно відповідає задокументованому мінімальному DSL у розділі 5 Книги, відсутність `else if` (який очікують користувачі) варто явно застерегти в довіднику.
- **Рекомендоване рішення:** Явно зазначити в `docs/{en,uk,ru}/book.md`, що `else if` потребує вкладеного блоку `else { if ... { ... } }`, або додати підтримку `else if` після релізу.

---

### [AUD-10] Безперервна 60 Hz перемальовка вікна у `glide_gallery` через `FrameMeter`
- **Серйозність:** Low (лише приклад `glide_gallery`)
- **Файли та рядки:** [examples/glide_gallery.rs](file:///home/useeer/Documents/Default%20Project/examples/glide_gallery.rs#L351-L366), [L517-L527](file:///home/useeer/Documents/Default%20Project/examples/glide_gallery.rs#L517-L527)
- **Першопричина:** `glide_gallery` має невидимий `1×1` елемент із нескінченною 16-мс анімацією `"gallery-frame-meter"`, а також рухому кульку `"optics-backdrop"` (7 с, repeat) і таймер на 250 мс (`start_frame_ticker`). Це змушує галерею постійно рендерити ~60 кадрів/с навіть у простої. Це доцільно для демонстрації живого FPS-лічильника та рухомого скла, але не відображає енергоспоживання статичних застосунків Glide у простої.
- **Рекомендоване рішення:** Залишити для демо-режиму або додати перемикач паузи анімації, щоб користувачі могли перевірити нульове навантаження в простої.

---

### [AUD-11] Відсутність власної іконки вікна в `glide_gallery` (стандартна іконка Wayland `W`)
- **Серйозність:** Low
- **Файли та рядки:** [examples/glide_gallery.rs](file:///home/useeer/Documents/Default%20Project/examples/glide_gallery.rs#L199)
- **Першопричина:** `LaunchOptions::new("Glide Gallery")` не задає `app_id`, тож у KWin/Wayland у заголовку вікна відображається стандартна піктограма Wayland `W` (зафіксовано на скріншоті `gallery_vulkan.png`).
- **Рекомендоване рішення:** Задати `app_id` у `glide_gallery` за наявності `.desktop`-файлу або документувати це як очікувану поведінку для прикладів.

---

### [AUD-12] `unsafe_code = "deny"` у `Cargo.toml` перевизначається для `vendor/gpui-ce`
- **Серйозність:** Low (інформаційне зауваження щодо безпеки)
- **Файли та рядки:** [Cargo.toml](file:///home/useeer/Documents/Default%20Project/Cargo.toml#L152-L153), [src/native.rs](file:///home/useeer/Documents/Default%20Project/src/native.rs#L3-L9)
- **Першопричина:** `Cargo.toml` містить `[lints.rust] unsafe_code = "deny"`, що коректно забороняє `unsafe` у всьому новому коді Glide (`src/`). Для вбудованих бекендів GPUI-CE (`vendor/gpui-ce/linux` і `vendor/gpui-ce/wgpu`) у `src/native.rs` використано `#[allow(unsafe_code, ...)]`. Це архітектурно обґрунтовано (FFI до Wayland, X11, `libc`, `wgpu::hal`), але означає, що крейт `glide-ui` загалом містить `unsafe`-блоки через вендорований код.
- **Рекомендоване рішення:** Задокументувати в архітектурному огляді, що `unsafe` ізольовано виключно у `vendor/gpui-ce/`.

---

## 3. Підозрювані проблеми та обмеження (непідтверджені як дефекти)

1. **Помилка `Device(Lost)` у headless OpenGL (`WGPU_BACKEND=gl`):** У `validation/GLIDE.md#L77` зафіксовано, що на цьому хості `WGPU_BACKEND=gl` не створює surfaceless-пристрій у тестах (`Device(Lost)`), хоча живе вікно Wayland на OpenGL (`radeonsi`) успішно запускається (підтверджено нашим запуском `glide_gallery --renderer opengl`). Ймовірна причина — особливості EGL/GBM surfaceless-ініціалізації на системі з гібридною графікою (AMD Renoir + NVIDIA GTX 1650).
2. **Обмежена інтерактивна перевірка доступності (Accessibility) та D-Bus сервісів:** Автоматичні тести перевіряють дерево AccessKit (`catalog_exposes_native_table_and_menu_accessibility`), але живий клієнт скрінрідера (Orca), живі дії `GlobalShortcuts` (портал) та кліки по меню `TrayHost` у цьому аудиті не тестувалися.
3. **Дробове DPI-масштабування (Fractional Scaling) на Wayland:** Код `LiquidGlassStyle::scaled(window.scale_factor())` та `SceneEffect::paint` масштабує координати та радіуси на `scale_factor`, однак візуальна перевірка виконувалася лише на поточному масштабі сеансу.
4. **Неперевірені платформи:** Поведінка компіляції та runtime на Windows (MSVC/DX12), FreeBSD, Android (APK на пристрої), macOS (Metal), iOS та WebAssembly не могла бути перевірена на цій Linux-машині.

---

## 4. Оцінка за ключовими напрямками аудиту

### 4.1. Архітектура, код і залежності
- **Декларативний рушій (`.gld`):** Чіткий конвеєр `parser.rs` → `gld.rs` (завантаження та імпорти з перевіркою циклів і глибини 128) → `resolve.rs` (оцінка виразів, стилів, тем, компонентів, `if`/`for` із перевіркою глибини 256 і стабільних ключів) → `view.rs` (відмальовка та збереження стану контролів у `controls.rs`).
- **Безпека пам’яті та конкурентність:** Новий код Glide (`src/`) не містить жодного `unsafe`-блоку. Блокування (`Mutex` у `scene_backdrop.rs`, `effect.rs`, `renderer.rs`) короткі й не тримаються через `.await`. `FileWatch` (`notify`) працює в окремому потоці та передає події через обмежені/необмежені канали `async_channel` до UI-завдання GPUI.
- **Залежності та ліцензії:** Ліцензія `Apache-2.0` ([LICENSE-APACHE](file:///home/useeer/Documents/Default%20Project/LICENSE-APACHE)), [NOTICE](file:///home/useeer/Documents/Default%20Project/NOTICE) коректно зазначає походження від GPUI-CE / Zed, Naga / wgpu (MIT/Apache-2.0), ashpd / zbus / wayland-rs (MIT), notify (CC0-1.0), а також явно розмежовує ліцензійну межу з Berrygram (GPL-2.0, використовувався лише як візуальний референс, код і ресурси не перенесені).

### 4.2. Документація (EN / UK / RU)
- Перевірено за допомогою `bash validation/docs.sh`:
  - Усі 3 мовні версії (`docs/en/book.md`, `docs/uk/book.md`, `docs/ru/book.md`) мають ідентичну структуру нумерованих розділів, рядків довідника та прикладів коду.
  - Усі 31 doctest (включно з прикладами у всіх трьох книгах) успішно компілюються та проходять.
  - Генерація HTML-сайту (`rustdoc`) завершилась без помилок.
- **Недолік:** Розбіжності у `CHANGELOG.md` та `README.md` (див. `AUD-02`).

### 4.3. Якість тестів і пакування
- Тести `src/gld/`, `src/effects/`, `src/shaders/`, `src/animation/`, `src/widgets.rs` перевіряють реальну поведінку, включно з піксельним readback Vulkan для кожного параметра `LiquidGlassStyle` (`every_material_parameter_changes_rendered_pixels`), відновленням після невалідного збереження `.gld` та `.wgsl`, доступністю `Table`/`Menu`/`Checkbox` і пересиланням `PinchEvent`.
- `cargo package --list --allow-dirty` включає 129 файлів (у т.ч. `vendor/gpui-ce/**/*`, `docs/`, `examples/`, `validation/`, `LICENSE-APACHE`, `NOTICE`), виключаючи службові `PLAN.md` і `AUDIT.md`.

---

## 5. Матриця перевірки платформ

| Платформа / Ціль | Заявлено в `README.md` / `GLIDE.md` | Підтверджено в цьому аудиті | Статус |
|---|---|---|---|
| **Linux x86_64 (Wayland + Vulkan)** | Runtime-verified | **Підтверджено:** усі тести, doctests, Vulkan effect/shader тести, бенчмарк, запуск і скріншот `glide_gallery` на RADV RENOIR | **Підтверджено** |
| **Linux x86_64 (Wayland + OpenGL)** | Перевірено у вікні Wayland | **Частково підтверджено:** `glide_gallery --renderer opengl` успішно запустився на `radeonsi`; headless `WGPU_BACKEND=gl` не перевірявся (відомий `Device(Lost)` у `GLIDE.md`) | **Запуск підтверджено** |
| **Linux x86_64 (X11)** | Лише unit-тести / XWayland | Не запускалося окремо в цьому аудиті | **Не перевірено** |
| **FreeBSD** | Не перевірено в runtime | Не перевірялося (немає хоста) | **Не перевірено** |
| **Windows x86_64** | Лише type-check (`gnu`) | Не перевірялося (немає Windows-хоста / MSVC) | **Не перевірено** |
| **Android aarch64** | Лише type-check (`android-host`) | Не перевірялося (немає NDK/пристрою) | **Не перевірено** |
| **macOS / iOS / WebAssembly** | Лише type-check (WASM потребує nightly) | Не перевірялося | **Не перевірено** |

---

## 6. Виконані перевірки та їх результати

| Перевірка | Команда | Результат |
|---|---|---|
| Усі тести (default features) | `cargo test --all-targets` | **OK:** 134 passed, 0 failed, 13 ignored (0.99s) |
| Бібліотечні тести (all features) | `cargo test --all-features --lib` | **OK:** 153 passed, 0 failed, 13 ignored (5.76s) |
| GPU-тести ефектів (Vulkan) | `WGPU_BACKEND=vulkan cargo test --all-features --lib effects:: -- --include-ignored` | **OK:** 17 passed, 0 failed (1.18s) |
| GPU-тести шейдерів (Vulkan) | `WGPU_BACKEND=vulkan cargo test --all-features --lib shaders:: -- --include-ignored` | **OK:** 6 passed, 0 failed (2.01s) |
| Зонд GPU-адаптерів | `cargo test --all-features --lib renderer::tests::probes_backends_and_adapters_without_a_window -- --include-ignored --nocapture` | **OK:** знайдено Vulkan (RADV RENOIR, NVIDIA GTX 1650) та OpenGL (GTX 1650) |
| Док-тести | `cargo test --doc --all-features` | **OK:** 31 passed, 0 failed (4.94s) |
| Статичний аналіз | `cargo clippy --all-targets --all-features` | **OK з попередженнями:** 0 помилок, 5 попереджень у тестах `src/effects/liquid_glass.rs` |
| Мінімальні фічі | `cargo check --no-default-features` і `--features component` | **OK:** 0 помилок |
| Документація та паритет книг | `bash validation/docs.sh` | **OK:** паритет EN/UK/RU підтверджено, 31 doctest, сайт згенеровано |
| Бенчмарки `.gld` (release) | `cargo bench --bench gld` | **OK:** парсинг малого документа — `1.97 µs`, резолв 1 000 рядків — `657.48 µs` |
| Список файлів пакета | `cargo package --list --allow-dirty` | **OK:** 129 файлів |
| Візуальна перевірка `glide_gallery` (Vulkan) | `target/debug/examples/glide_gallery --renderer vulkan` + `spectacle` | **OK:** вікно відкрито на RADV RENOIR (`0x1638`); на скріншоті видно чіткий рендер градієнтів, сітки, заломлення та розмиття Liquid Glass («Liquid Glass» і «Rust lens»), слайдери та кнопки |
| Перевірка запуску `glide_gallery` (OpenGL) | `target/debug/examples/glide_gallery --renderer opengl` | **OK:** вікно успішно ініціалізовано на `AMD Radeon Graphics (radeonsi, renoir)` |

---

## 7. Пріоритезований чеклист виправлень перед релізом

1. **[P0 / До публікації]** Оновити [CHANGELOG.md](file:///home/useeer/Documents/Default%20Project/CHANGELOG.md) (додати `.gld`, `RendererConfig`, `SceneEffect`, `glide_gallery`, локалізовані книги) та виправити статистику тестів у [README.md](file:///home/useeer/Documents/Default%20Project/README.md#L60) (`AUD-02`).
2. **[P1 / Високий]** У `SceneEffect::reload()` ([src/effects/effect.rs#L297](file:///home/useeer/Documents/Default%20Project/src/effects/effect.rs#L297)) зберігати попередній робочий конвеєр до підтвердження компіляції нового, або додати `reload_for_window()` (`AUD-01`).
3. **[P2 / Середній]** Замінити жорсткі ID `"control"`, `"tabs"`, `"menu"` і локальний `node.key()` у [src/gld/view.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view.rs) та [src/gld/view/catalog.rs](file:///home/useeer/Documents/Default%20Project/src/gld/view/catalog.rs) на унікальний `path` (`AUD-03`).
4. **[P2 / Середній]** Додати логування помилок малювання `SceneLiquidGlass`/`SceneEffect` замість `let _ = ...` (`AUD-04`) та покращити діагностику `effect:` на не-Linux платформах (`AUD-05`).
5. **[P2 / Середній]** Виправити 5 попереджень `cargo clippy` у [src/effects/liquid_glass.rs](file:///home/useeer/Documents/Default%20Project/src/effects/liquid_glass.rs) (`AUD-08`).
6. **[P3 / Післярелізні оптимізації]** Кешувати `BindGroup` у `LensBlur` (`AUD-06`), замінити `pipelines.clear()` у `scene_backdrop.rs` на LRU/обмежене витіснення (`AUD-07`), та виконати runtime-валідацію на Windows, FreeBSD і Android.

## 8. Release candidate dispositions

The original findings above apply to `ab13502`. The table records the independent
implementation review and the disposition for each finding in this candidate.
See [validation/GLIDE.md](validation/GLIDE.md) for execution results.

| Finding | Resolution and evidence |
|---|---|
| AUD-01 | Confirmed: CPU validation previously committed the new source before WGPU linked the stage interface. `SceneEffect::reload` now validates previously working, live device/format pairs before swapping; `reload_for_window` adds validation for a specific window. `reload_retains_the_working_pipeline_when_wgpu_rejects_an_edit` supplies a valid WGSL module with an incompatible fragment input, checks the old cache/source survive, and verifies a subsequent edit commits. Both live backends retained the effect after the same interface error. |
| AUD-02 | Confirmed: the old release notes and README reported the previous toolkit scope and test counts. The changelog, release notes, manifest metadata, and README now cover `.gld`, renderer support, effects, CLI and books; timed/count results live in the verification record. |
| AUD-03 | Confirmed duplicate IDs; collision of every individual widget was not demonstrated. `View::render_node` uses the length-prefixed tree path, and native controls derive their own ID from it. `renders_rust_components_and_preserves_state_on_failed_reload` clicks buttons at two different nested paths and verifies distinct state changes. |
| AUD-04 | Confirmed at all three framework paint call sites. The existing public paint methods still return errors; declarative and fluent paint callbacks report them with per-call-site throttling. Deferred effect encoding reports unexpected errors as well. `rejects_a_window_without_the_scene_renderer` covers the unsupported window path. |
| AUD-05 | Confirmed. Evaluated `effect:` returns a platform-specific, source-located diagnostic outside Linux/FreeBSD. All three books and `examples/materials/main.gld` show the capability guard. The portable Glass behavior remains available on these targets. |
| AUD-06 | Confirmed. Scene blur intermediates grow to cover the largest padded lens crop seen by the pipeline; the full-size scene snapshot remains shared. Blur bindings are reused per slot; intermediate passes clear rather than load contents. `cropped_blur_reuses_targets_and_pass_bind_groups`, the Vulkan material readbacks, and both Wayland screenshots cover the path. |
| AUD-07 | Confirmed wholesale eviction. The scene cache now evicts one least-recently-used entry at eight entries. `reuses_recent_lens_pipelines_across_format_and_group_combinations` exercises ten keys and checks that a frequently used entry survives. |
| AUD-08 | Confirmed the complex test type and the four chunking lints. Tests use `StyleEdit` and `as_chunks`; the workspace passes Clippy with warnings denied. |
| AUD-09 | Confirmed documented grammar limits: `<` is the only comparison, keys must be text or finite numbers, and a nested `else { if ... }` replaces `else if`. All three references describe these limits. |
| AUD-10 | Confirmed the Gallery's intentional animation and timer. After the final screenshots, the Gallery executable, frame ticker, and UI specific to it were removed. The focused material example does not start a continuous animation. |
| AUD-11 | Confirmed the default Wayland icon in the final Gallery captures. The Gallery was removed after verification as planned. Native applications continue to set `LaunchOptions::app_id` when matching a desktop entry. |
| AUD-12 | Confirmed the explicit exceptions in `src/native.rs` for the imported Linux and WGPU modules. All three architecture chapters document the boundary; `unsafe_code = "deny"` remains in both crate manifests. |
