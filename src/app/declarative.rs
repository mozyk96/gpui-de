use super::LaunchOptions;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use crate::effects::SceneEffect;
use crate::{
    Backend, ColorMode, Gpu, RendererConfig,
    gld::{Action, Diagnostic, Document, State, StateAccess, Value, View},
    gpui::SharedString,
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::{gld::Viewport, gpui::AppContext};
use std::{path::PathBuf, rc::Rc};

/// Start configuring a declarative Glide application.
///
/// ```no_run
/// use glide_ui::app;
///
/// # #[cfg(not(any(target_os = "android", target_os = "ios")))]
/// fn main() -> glide_ui::gpui::Result<()> {
///     app("My App").load("ui/main.gld").run()
/// }
/// # #[cfg(any(target_os = "android", target_os = "ios"))] fn main() {}
/// ```
pub fn app(title: impl Into<SharedString>) -> UiApp {
    UiApp {
        options: LaunchOptions::new(title),
        source: None,
        state: State::new(),
        handlers: Vec::new(),
        theme: None,
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        effects: Vec::new(),
        #[cfg(not(any(target_family = "wasm", target_os = "android", target_os = "ios")))]
        watch: false,
    }
}

enum Source {
    File(PathBuf),
    Document(Document),
}

type Handler = Rc<dyn Fn(Action, &mut State)>;

/// Window, document, and Rust bindings for a declarative application.
#[must_use]
pub struct UiApp {
    options: LaunchOptions,
    source: Option<Source>,
    state: State,
    handlers: Vec<(String, Handler)>,
    theme: Option<String>,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    effects: Vec<(String, SceneEffect)>,
    #[cfg(not(any(target_family = "wasm", target_os = "android", target_os = "ios")))]
    watch: bool,
}

impl UiApp {
    /// Load this entry point and its imports when the application starts.
    pub fn load(mut self, path: impl Into<PathBuf>) -> Self {
        self.source = Some(Source::File(path.into()));
        self
    }

    /// Use an already loaded document, including documents embedded in the executable.
    pub fn document(mut self, document: Document) -> Self {
        self.source = Some(Source::Document(document));
        self
    }

    /// Set the initial value of a Rust state binding.
    pub fn state(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.state.set(name, value);
        self
    }

    /// Register an action taking only mutable application state.
    pub fn on(self, name: impl Into<String>, handler: impl Fn(&mut State) + 'static) -> Self {
        self.on_value(name, move |_, state| handler(state))
    }

    /// Register an action that also reads the event payload.
    pub fn on_value(
        mut self,
        name: impl Into<String>,
        handler: impl Fn(Action, &mut State) + 'static,
    ) -> Self {
        self.handlers.push((name.into(), Rc::new(handler)));
        self
    }

    /// Select a named `.gld` theme.
    pub fn theme(mut self, name: impl Into<String>) -> Self {
        self.theme = Some(name.into());
        self
    }

    /// Register a WGSL scene effect for use by name in the document.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub fn effect(mut self, name: impl Into<String>, effect: SceneEffect) -> Self {
        self.effects.push((name.into(), effect));
        self
    }

    /// Set the initial window dimensions in logical pixels.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.options = self.options.size(width, height);
        self
    }

    /// Set the minimum window dimensions in logical pixels.
    pub fn min_size(mut self, width: f32, height: f32) -> Self {
        self.options = self.options.min_size(width, height);
        self
    }

    /// Set the appearance of native controls.
    pub fn color_mode(mut self, mode: ColorMode) -> Self {
        self.options = self.options.color_mode(mode);
        self
    }

    /// Replace the native launch options.
    pub fn window(mut self, options: LaunchOptions) -> Self {
        self.options = options;
        self
    }

    /// Select a backend, retaining the configured GPU policy.
    pub fn renderer(mut self, backend: Backend) -> Self {
        self.options
            .renderer
            .get_or_insert_with(RendererConfig::auto)
            .backend = backend;
        self
    }

    /// Select an adapter or power preference, retaining the configured backend.
    pub fn gpu(mut self, gpu: Gpu) -> Self {
        self.options
            .renderer
            .get_or_insert_with(RendererConfig::auto)
            .gpu = gpu;
        self
    }

    /// Watch a disk entry point and its imports during desktop startup.
    ///
    /// Native hosts using [`Self::into_view`] manage their own file watches.
    #[cfg(not(any(target_family = "wasm", target_os = "android", target_os = "ios")))]
    pub fn hot_reload(mut self, enabled: bool) -> Self {
        self.watch = enabled;
        self
    }

    /// Build a view for a native GPUI application or mobile host.
    pub fn into_view(self) -> Result<View, Diagnostic> {
        let mut view = match self.source {
            Some(Source::File(path)) => View::load(path)?,
            Some(Source::Document(document)) => View::new(document),
            None => {
                return Err(Diagnostic::new(
                    "<app>",
                    1,
                    1,
                    "no UI; call load or document",
                ));
            }
        };
        for (name, value) in self.state {
            view = view.with_state(name, value);
        }
        if let Some(theme) = self.theme {
            view = view.with_theme(theme);
        }
        for (name, handler) in self.handlers {
            view = view.on(name, move |action, state, _, _| handler(action, state));
        }
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        for (name, effect) in self.effects {
            view = view.effect(name, effect);
        }
        Ok(view)
    }

    /// Open the application and run until its window closes.
    ///
    /// Returns load, binding, renderer, or window startup errors. `glide run`
    /// can override renderer/GPU selection and enable watching for disk UI.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn run(self) -> crate::gpui::Result<()> {
        let mut options = self.options.clone();
        let valid_size = |size: crate::gpui::Size<crate::gpui::Pixels>| {
            [f32::from(size.width), f32::from(size.height)]
                .into_iter()
                .all(|axis| axis.is_finite() && axis > 0.)
        };
        if !valid_size(options.size) || options.min_size.is_some_and(|size| !valid_size(size)) {
            return Err(Diagnostic::new(
                "<window>",
                1,
                1,
                "window dimensions must be finite and positive",
            )
            .into());
        }
        let backend = environment("GLIDE_RENDERER")?;
        let gpu = environment("GLIDE_GPU")?;
        if backend.is_some() || gpu.is_some() {
            let renderer = options
                .renderer
                .get_or_insert_with(crate::renderer::selected);
            if let Some(backend) = backend {
                renderer.backend = Backend::parse(&backend)?;
            }
            if let Some(gpu) = gpu {
                renderer.gpu = Gpu::parse(&gpu)?;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        let watch = {
            let enabled = match environment("GLIDE_HOT_RELOAD")?.as_deref() {
                Some("1") => true,
                Some("0") => false,
                Some(value) => {
                    return Err(Diagnostic::new(
                        "<environment>",
                        1,
                        1,
                        format!("invalid GLIDE_HOT_RELOAD '{value}'; use 0 or 1"),
                    )
                    .into());
                }
                None => self.watch,
            };
            match &self.source {
                Some(Source::File(path)) if enabled => Some(path.clone()),
                _ => None,
            }
        };
        let view = self.into_view()?;
        super::try_run_with(
            options,
            move |_, cx| cx.new(|_| view),
            move |handle, view, cx| {
                handle.update(cx, |_, window, cx| {
                    view.update(cx, |view, cx| {
                        let size = window.viewport_size();
                        view.validate_at(Viewport::new(
                            f32::from(size.width).into(),
                            f32::from(size.height).into(),
                        ))?;
                        #[cfg(not(target_family = "wasm"))]
                        if let Some(path) = watch {
                            view.hot_reload(path, cx, |error| eprintln!("{error}"))?;
                        }
                        let _ = cx;
                        Ok::<_, Diagnostic>(())
                    })
                })??;
                Ok(())
            },
        )
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn environment(name: &str) -> crate::gpui::Result<Option<String>> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => {
            Err(Diagnostic::new("<environment>", 1, 1, format!("{name}: {error}")).into())
        }
    }
}
