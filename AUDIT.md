# Незалежний передрелізний аудит GPUI-DE 1.0.0

Дата аудиту: 2026-12-02  
Цільова версія: `1.0.0` (базовий коміт `d478a23`)  
Обсяг: `src/`, `vendor/gpui-ce/`, `examples/`, `Cargo.toml`, `ROADMAP.md`, `validation/`

---

## 1. Валідація після виправлень

Усі перевірки нижче запущено на Linux-хості після внесення змін. Вихідний код
бібліотеки не переписувався поза межами, описаними в розділі 2.

| Перевірка | Команда | Результат |
|---|---|---|
| Юніт- та інтеграційні тести | `cargo test --all-features --all-targets` | **Пройдено**: 134 passed, 0 failed, 10 ignored |
| Ігноровані GPU, Wayland і трей-тести | `cargo test --all-features --lib -- --ignored` | **Пройдено**: 10 passed, 0 failed |
| Доктести | `cargo test --doc --all-features` | **Пройдено**: 22 passed, 0 failed |
| Clippy | `cargo clippy --all-targets --all-features` | **Пройдено**: 0 попереджень |
| Rustdoc (з забороною попереджень) | `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | **Пройдено**: без попереджень |
| Мінімальні набори фіч | `cargo check --no-default-features` та `--features component` | **Пройдено** |
| Ізольована сесія `kwin_wayland --virtual` (1200×900) | `live_validation` з `examples/gradient.wgsl` | **Пройдено**: `LAYER wallpaper v5` (1200×900), `LAYER panel v5` (1200×32), `WINDOW_READY`, `BACKDROP_PIXELS outside=[52, 32, 175, 255] inside=[94, 132, 86, 255] foreground=[216, 224, 228, 255] format=Bgra8Unorm` |
| Успадкований сокет Wayland | тимчасовий приклад із `WAYLAND_SOCKET=3` і недоступним `WAYLAND_DISPLAY` у тій самій вкладеній сесії | **Пройдено**: layer-поверхню відкрито (`SOCKET_LAYER_OK`) без другого з'єднання |
| Пакування | `cargo package --locked --offline --allow-dirty` | **Пройдено**: 104 files, 1.5 MiB (343.6 KiB compressed) |

### Невиконані на цьому хості перевірки (`ROADMAP.md`)
- Нативна збірка Windows MSVC + перевірка DXBC (`validation/windows.ps1`) та
  збірка/запуск Android APK на пристрої або емуляторі
  (`validation/android/build-apk.sh`) — недоступні на цьому Linux-хості.
- Фізичні тести порталу Global Shortcuts із живим діалогом згоди, дії
  трей-іконок та дії `ext-workspace-v1` на сумісному композиторі.

---

## 2. Стан підтверджених проблем

| № | Пріоритет | Проблема | Стан |
|---|---|---|---|
| 2.1 | High | Перестворення GPU-буфера й `BindGroup` на кожну зміну параметрів у `SceneLiquidGlass` | **Виправлено** |
| 2.2 | High | `open_layer_window` не працює через `WAYLAND_SOCKET` і створює зайве з'єднання | **Виправлено** |
| 2.3 | Medium | Нібито спільне D-Bus з'єднання в `GlobalShortcutSession` | **Не підтверджено** (хибне спрацювання) |
| 2.4 | Medium | `TrayHost` не звільняє D-Bus ім'я хоста | **Виправлено** |
| 2.5 | Medium | Повне вендорування бекендів паралельно з crates.io-версіями | **Відкладено до upstream** (задокументовано) |
| 2.6 | Low-Medium | Повноекранне копіювання цільової текстури на кожен `SceneBackdropPass` | **Виправлено** |
| 2.7.1 | Low | Прозорий фон приховує `tint` і підсвічування Liquid Glass | **Виправлено** |
| 2.7.2 | Low | Блокуючий readback в `async fn` `PreviewRenderer::snapshot` | **Виправлено** |
| 2.7.3 | Low | Дублювання створення лінійного `Sampler` | **Виправлено** |

### 2.1. GPU-ресурси `SceneLiquidGlass` — виправлено

`Pipeline` більше не створює буфер і `BindGroup` на кожен кадр. Рендерер
передає монотонний `frame_index`, а `bind_backdrop` приймає `&wgpu::Queue`
і тримає вектор слотів `LensBinding`:

- у межах одного кадру кожен виклик займає власний слот, тому кілька лінз
  в одному кадрі не перезаписують параметри одна одної;
- на наступному кадрі слоти перевикористовуються: якщо `backdrop`
  `TextureView` той самий, оновлюється лише вміст `UNIFORM | COPY_DST`
  буфера через `queue.write_buffer`;
- новий `BindGroup` створюється тільки коли змінився `backdrop`;
- публічна сигнатура `paint_scene_backdrop` не змінилася, бо рендерер
  передає чергу через внутрішній `paint_scene_backdrop_with_queue`.

Додано ігнорований GPU-тест
`effects::scene_backdrop::tests::reuses_the_bind_group_when_only_lens_parameters_change`.

### 2.2. Wayland Layer Shell — виправлено

`vendor/gpui-ce/linux/linux/wayland/client.rs` фіксує advertised-версію
`zwlr_layer_shell_v1` під час `WaylandConnection::attach` у
`ACTIVE_LAYER_SHELL_VERSION`. `open_layer_window` читає її через
`crate::native::platform::active_layer_shell_version()` і не викликає
`Connection::connect_to_env()`. Тому версія береться з того з'єднання, яке
платформа вже відкрила, зокрема з успадкованого `WAYLAND_SOCKET`, навіть якщо
`WAYLAND_DISPLAY` у середовищі вказує на недоступний сокет.

Перевірено окремим тимчасовим прикладом у вкладеній сесії `kwin_wayland`:
процес отримав робочий `WAYLAND_SOCKET` (fd 3) і неіснуючий `WAYLAND_DISPLAY`;
`open_layer_window` відкрив layer-поверхню (`SOCKET_LAYER_OK`). Старий код
упав би на `Connection::connect_to_env()`.

Публічний `layer_shell_version()` залишено як окремий зонд до старту `App`.
Якщо застосунок використовує upstream-платформу, для якої кеш не ініціалізовано,
`open_layer_window` зберігає попередню поведінку й звертається до зонда.

### 2.3. D-Bus з'єднання `GlobalShortcutSession` — не підтверджено

У зафіксованому `Cargo.lock` використовується `ashpd 0.13.13` з `zbus 5.19.0`.
У цій версії `Connection::session()` реалізовано як
`Builder::session()?.build().await`, тобто кожен виклик відкриває нове
з'єднання, а не повертає процесний singleton. Твердження аудиту про спільне
з'єднання хибне; документація `GlobalShortcutSession` відповідає поведінці.
Документацію лише уточнено, щоб явно назвати створення окремого з'єднання.

### 2.4. `TrayHost::close` — виправлено

`TrayHost` зберігає зареєстроване ім'я в полі `name`. Новий метод
`async fn close(self)` викликає `Connection::release_name` і звільняє
`org.kde.StatusNotifierHost-<pid>-<id>` до закриття з'єднання. Для хоста,
створеного через `observe()`, метод нічого не робить. Документацію
`register` оновлено: явне закриття особливо важливе, коли `TrayItem`
переживають `TrayHost` і тримають спільне з'єднання відкритим.

### 2.5. Вендорування бекендів — відкладено до upstream

Це не runtime-дефект, а архітектурний компроміс. `gpui_ce_platform`
безумовно залежить від `gpui_ce_linux` на Linux/FreeBSD, а `gpui_ce_linux`
залежить від `gpui_ce_wgpu`; тому registry-копії компілюються незалежно від
локального snapshot. Локальний `[patch.crates-io]` не є коректним рішенням:
Cargo ігнорує `[patch]` у опублікованій залежності, тож споживачі крейта
однаково отримали б дві копії. Єдине повноцінне виправлення — прийнятий
upstream-хук `SceneBackdropPass` у `gpui_ce_wgpu`/`gpui_ce_linux`.

Це зафіксовано в `ROADMAP.md` як наступний крок для мінорного релізу. Для
1.0.0 локальний snapshot залишається підтримуваним шляхом і не змінює
публічний API.

### 2.6. Часткове копіювання backdrop — виправлено

`backdrop_copy_region` обчислює перетин `surface.bounds` із
`content_mask.bounds`, додає padding і обмежує прямокутник розмірами
текстури. `frame.rs` копіює лише цю область у snapshot. Для
`SceneLiquidGlass` padding виводиться з `blur + |refraction| + 4`; для
довільних pass-ів використовується консервативний margin 64 device pixels.
Порожня або некоректна область пропускає копіювання, але не змінює порядок
виклику pass-а.

Додано тест `copies_only_the_clipped_bounds_and_padding`.

### 2.7.1. Прозорий Liquid Glass — виправлено

`liquid_glass.wgsl` тепер трактує `tint` і rim highlight як окремий
напівпрозорий шар. Вихідна альфа враховує `tint.a` та інтенсивність
підсвічування, а колір композититься у premultiplied або straight-alpha
просторі залежно від entry point. Над повністю прозорим backdrop лінза
більше не зникає; на непрозорих ділянках результат збігається з попереднім.

### 2.7.2. Блокуючий readback — виправлено

`PreviewRenderer::snapshot` виконує `device.poll(PollType::Wait)` у
`spawn_blocking`-воркері. Воркер також копіює mapped range в `RgbaImage` і
розмаплює буфер; майбутнє прокидає результат через `std::future::poll_fn`
без блокування екзекутора. Якщо операційна система не дає створити потік,
операція виконується на виклику і майбутнє одразу готове, тож бібліотека не
панікує. Публічна сигнатура `snapshot` не змінилася.

### 2.7.3. Дублювання sampler — виправлено

Створення лінійного `wgpu::Sampler` винесено в
`effects::liquid_glass::lens_sampler`, який використовують і `LiquidGlass`,
і `SceneLiquidGlass`. Спільний `SHADER` і `UNIFORM_SIZE` уже були єдиними
для обох реалізацій.

---

## 3. Розмежування: навмисні платформо-специфічні реалізації vs зайве дублювання

Наступні розгалуження є **навмисними та коректними** і не повинні вважатися
зайвим дублюванням:

- **Вибір платформи в `src/app.rs:168-178` та `14-15`:** Linux/FreeBSD
  обирають `crate::native::platform::current_platform(false)` для підтримки
  `SceneBackdropPass`, тоді як Windows/macOS використовують
  `gpui_kit::application()`, а Android — `app::android_host`.
- **`WindowPreview` та `Arc<wgpu::Texture>` у `src/shaders/preview.rs:233-240,
  422-429` і `src/shaders/preview/window.rs`:** Обмеження
  `#[cfg(any(target_os = "linux", target_os = "freebsd"))]` відповідає
  реальній підтримці `SurfaceSource::Texture` з `wgpu::Texture` без CPU
  readback лише на Linux/FreeBSD.
- **Linux desktop-модулі (`src/desktop.rs:7-12`):** `global_shortcuts`, `tray`,
  `wayland` обмежені `#[cfg(target_os = "linux")]`, оскільки базуються на
  Linux D-Bus/Wayland протоколах.

---

## 4. Висновок щодо готовності до релізу 1.0.0

Після виправлень кодова база проходить 134 базові тести, 10 ігнорованих
GPU/Wayland/трей-тестів, 22 доктести, `clippy`, `rustdoc` із забороненими
попередженнями, мінімальні набори фіч та ізольовану сесію `kwin_wayland` з
`live_validation`. Часткове копіювання backdrop і новий шейдерний композит
перевірені тим самим живим сценарієм із незмінними очікуваними пікселями.

Відкритими залишаються лише платформові гейти з `ROADMAP.md`:
нативна Windows DXBC-збірка, Android APK на пристрої/емуляторі та живі дії
порталу, трея й `ext-workspace-v1`. Пункт 2.5 потребує upstream-хука і не
блокує публікацію 1.0.0.

Версія `1.0.0` готова до публікації після закриття цих зовнішніх гейтів і
фінального тегу; тег, push і публікацію виконувати окремо, після явного
підтвердження.
