//! Application startup and window configuration.
//!
//! On Android, an Activity owns the native surface and GPUI runs on the host
//! render thread. The `android-host` feature exposes GPUI-CE's Activity
//! lifecycle bridge as `app::android_host`. A custom host can also provide
//! its own platform with `Application::with_platform`.

/// GPUI-CE's Android Activity and surface lifecycle bridge.
///
/// The Java Activity still supplies the surface, input and lifecycle
/// callbacks described by this module. Register `on_open_window` before
/// delivering the first surface; call [`initialize`] in the launch callback
/// and [`open_window_with`] in `on_open_window`.
#[cfg(all(target_os = "android", feature = "android-host"))]
pub use gpui_mobile::android::host as android_host;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use gpui_kit::Application;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Entity, Pixels, Render, SharedString, Size, Window, WindowBounds,
    WindowKind, WindowOptions, point, px, size,
};

#[cfg(feature = "component")]
mod declarative;
#[cfg(feature = "component")]
pub use declarative::{UiApp, app};

/// Which color appearance the application should start in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorMode {
    /// Always use the light theme.
    Light,
    /// Always use the dark theme.
    Dark,
    /// Use the operating system / desktop preference at startup.
    #[default]
    System,
}

/// Configuration for the desktop single-window runner.
///
/// The defaults open a 1280x800 window titled `Glide`, centered on the
/// primary display, following the system appearance.
#[derive(Clone, Debug)]
pub struct LaunchOptions {
    /// The initial window title.
    pub title: SharedString,
    /// The initial window size (and the size used to center it).
    pub size: Size<Pixels>,
    /// An optional minimum size for user resizing.
    pub min_size: Option<Size<Pixels>>,
    /// The requested color appearance.
    pub color_mode: ColorMode,
    /// The Linux desktop application id, used for window grouping and the
    /// application menu.
    pub app_id: Option<String>,
    /// Request a transparent, compositor-blurred Linux window background.
    /// Other platforms currently ignore this option. Backdrop filters on
    /// [`crate::Glass`] sample content inside the window, not the desktop.
    pub transparent_window: bool,
    /// Backend and adapter request applied before the GPU context starts.
    pub renderer: Option<crate::renderer::RendererConfig>,
    /// Arguments used by [`App::restart`]. Empty by default.
    pub restart_arguments: Vec<std::ffi::OsString>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            title: "Glide".into(),
            size: size(px(1280.), px(800.)),
            min_size: Some(size(px(640.), px(420.))),
            color_mode: ColorMode::System,
            app_id: None,
            transparent_window: false,
            renderer: None,
            restart_arguments: Vec::new(),
        }
    }
}

impl LaunchOptions {
    /// Create options with a title and the default 1280x800 size.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Set the initial window size.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = size(px(width), px(height));
        self
    }

    /// Set the minimum allowed window size.
    pub fn min_size(mut self, width: f32, height: f32) -> Self {
        self.min_size = Some(size(px(width), px(height)));
        self
    }

    /// Remove the minimum window size.
    pub fn no_min_size(mut self) -> Self {
        self.min_size = None;
        self
    }

    /// Set the initial color appearance.
    pub fn color_mode(mut self, mode: ColorMode) -> Self {
        self.color_mode = mode;
        self
    }

    /// Use the dark theme.
    pub fn dark(self) -> Self {
        self.color_mode(ColorMode::Dark)
    }

    /// Use the light theme.
    pub fn light(self) -> Self {
        self.color_mode(ColorMode::Light)
    }

    /// Set the Linux application id.
    pub fn app_id(mut self, app_id: impl Into<String>) -> Self {
        self.app_id = Some(app_id.into());
        self
    }

    /// Request a transparent window background.
    pub fn transparent(mut self, transparent: bool) -> Self {
        self.transparent_window = transparent;
        self
    }

    /// Select the graphics backend and GPU.
    ///
    /// This is applied before the first GPU context is created. An explicit
    /// unsupported backend fails startup instead of selecting another API.
    pub fn renderer(mut self, renderer: crate::renderer::RendererConfig) -> Self {
        self.renderer = Some(renderer);
        self
    }

    /// Preserve arguments across [`App::restart`].
    pub fn restart_arguments(
        mut self,
        arguments: impl IntoIterator<Item = impl Into<std::ffi::OsString>>,
    ) -> Self {
        self.restart_arguments = arguments.into_iter().map(Into::into).collect();
        self
    }

    /// Build the corresponding GPUI window options.
    ///
    /// This does not initialize GPUI or apply a theme. Customize the result and
    /// pass it to [`open_window_with`] when managing your own application lifecycle.
    pub fn window_options(&self, cx: &App) -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None, self.size, cx,
            ))),
            window_min_size: self.min_size,
            kind: WindowKind::Normal,
            app_id: self.app_id.clone(),
            titlebar: Some(gpui_kit::TitlebarOptions {
                title: Some(self.title.clone()),
                ..Default::default()
            }),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            linux_window_background: if self.transparent_window {
                gpui_kit::LinuxWindowBackground::Blurred
            } else {
                gpui_kit::LinuxWindowBackground::Opaque
            },
            ..Default::default()
        }
    }
}

/// Construct a GPUI application with the current platform backend.
///
/// This installs GPUI Kit's icon catalog when `assets` is enabled (the
/// default), or geometric control marks with `component` alone. The browser
/// asset catalog serves icons from `/assets/` on the app's origin. Replace
/// the source with `Application::with_assets` to supply your own assets.
/// Call [`initialize`] inside `Application::run`.
///
/// On Linux and FreeBSD this selects Glide's WGPU backend, which supports
/// in-scene backdrop effects. [`crate::gpui::application`] remains available
/// to applications that need the upstream platform.
///
/// On Android and iOS, construct the application with
/// `Application::with_platform` and the host's platform backend instead.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn application() -> Application {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    let app = Application::with_platform(crate::native::platform::current_platform(false));
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    let app = gpui_kit::application();
    #[cfg(all(feature = "assets", not(target_family = "wasm")))]
    let app = app.with_assets(gpui_kit::assets::Assets);
    #[cfg(all(feature = "assets", target_family = "wasm"))]
    let app = app.with_assets(gpui_kit::assets::Assets::default());
    #[cfg(all(feature = "component", not(feature = "assets")))]
    let app = app.with_assets(crate::widgets::widget_assets());
    app
}

/// Initialize the enabled GPUI Kit layers and apply the initial color mode.
///
/// Call once per application, before opening windows. Color mode has no
/// effect in builds without the `component` feature.
pub fn initialize(cx: &mut App, color_mode: ColorMode) {
    gpui_kit::init(cx);
    apply_color_mode(color_mode, cx);
}

/// Run a single-window Glide application.
///
/// This initializes the enabled GPUI Kit layers, applies the requested theme,
/// opens one centered window and activates it. The `build` closure receives
/// the window and app so it can construct your root view.
///
/// ```no_run
/// use glide_ui::prelude::*;
///
/// struct App;
///
/// impl Render for App {
///     fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
///         div().size_full().child("Hello")
///     }
/// }
///
/// fn main() {
///     glide_ui::run(LaunchOptions::new("My App").dark(), |_, cx| {
///         cx.new(|_| App)
///     });
/// }
/// ```
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn run<V>(
    options: LaunchOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) where
    V: Render + 'static,
{
    try_run(options, build).expect("failed to launch application");
}

/// Run the single-window application and return a renderer or window startup error.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn try_run<V>(
    options: LaunchOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> gpui_kit::Result<()>
where
    V: Render + 'static,
{
    try_run_with(options, build, |_, _, _| Ok(()))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn try_run_with<V>(
    options: LaunchOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    setup: impl FnOnce(AnyWindowHandle, Entity<V>, &mut App) -> gpui_kit::Result<()> + 'static,
) -> gpui_kit::Result<()>
where
    V: Render + 'static,
{
    use std::{cell::RefCell, rc::Rc};

    if let Some(renderer) = &options.renderer {
        crate::renderer::select(renderer.clone())?;
    }
    let app = application();
    let restart_arguments = options.restart_arguments.clone();
    let app = if restart_arguments.is_empty() {
        app
    } else {
        app.with_restart_arguments(restart_arguments)
    };
    let startup_error = Rc::new(RefCell::new(None));
    let error_slot = startup_error.clone();
    app.run(move |cx| {
        initialize(cx, options.color_mode);
        let window = match open_window(&options, cx, build).and_then(|(window, view)| {
            setup(window, view, cx)?;
            Ok(window)
        }) {
            Ok(window) => window,
            Err(error) => {
                *error_slot.borrow_mut() = Some(error);
                // The launch callback can run before the platform event loop.
                // Request shutdown from its first scheduled task.
                cx.spawn(async |cx| cx.update(|app| app.quit())).detach();
                return;
            }
        };

        activate(window, cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
    });
    startup_error.take().map_or(Ok(()), Err)
}

/// Open a window using Glide's launch settings.
///
/// Call [`initialize`] first. The color mode in `options` is used by the
/// single-window runner; this function does not change the application theme.
pub fn open_window<V: Render>(
    options: &LaunchOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> gpui_kit::Result<(AnyWindowHandle, Entity<V>)> {
    open_window_with(options.window_options(cx), cx, build)
}

/// Open a GPUI Kit window with full native window options.
///
/// Call [`initialize`] first. The builder returns the content view; GPUI Kit
/// installs its window root for dialogs, menus and other overlays. The caller
/// receives both the window handle and content entity, and controls when the
/// application quits.
///
/// ```no_run
/// use glide_ui::prelude::*;
///
/// struct Content;
/// impl Render for Content {
///     fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
///         div().child("Fixed-size window")
///     }
/// }
///
/// # #[cfg(not(any(target_os = "android", target_os = "ios")))]
/// application().run(|cx| {
///     initialize(cx, ColorMode::System);
///     let mut options = LaunchOptions::new("Tools").window_options(cx);
///     options.is_resizable = false;
///     open_window_with(options, cx, |_, cx| cx.new(|_| Content))
///         .expect("open tools window");
/// });
/// ```
pub fn open_window_with<V: Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> gpui_kit::Result<(AnyWindowHandle, Entity<V>)> {
    gpui_kit::open_window(options, cx, build)
}

/// Run a single-window application with default options.
///
/// A shorter spelling of [`run`] for examples and small tools.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn run_simple<V>(
    title: impl Into<SharedString>,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) where
    V: Render + 'static,
{
    run(LaunchOptions::new(title), build);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn activate(window: AnyWindowHandle, cx: &mut App) {
    let _ = window.update(cx, |_, window, _| window.activate());
}

#[cfg(feature = "component")]
fn apply_color_mode(mode: ColorMode, cx: &mut App) {
    use crate::theme;

    match mode {
        ColorMode::Light => theme::set_light(cx),
        ColorMode::Dark => theme::set_dark(cx),
        ColorMode::System => theme::sync_system(None, cx),
    }
}

#[cfg(not(feature = "component"))]
fn apply_color_mode(_mode: ColorMode, _cx: &mut App) {}

/// A convenience alias for `point(px(x), px(y))`.
pub fn p(x: f32, y: f32) -> gpui_kit::Point<Pixels> {
    point(px(x), px(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_options_preserve_builder_settings() {
        let options = LaunchOptions::new("Example")
            .size(800., 600.)
            .no_min_size()
            .dark()
            .app_id("org.example.app");
        assert_eq!(options.title.as_ref(), "Example");
        assert_eq!(options.size, size(px(800.), px(600.)));
        assert!(options.min_size.is_none());
        assert_eq!(options.color_mode, ColorMode::Dark);
        assert_eq!(options.app_id.as_deref(), Some("org.example.app"));
    }
}
