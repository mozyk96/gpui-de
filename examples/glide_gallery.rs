#[cfg(not(any(target_os = "android", target_os = "ios", target_family = "wasm")))]
mod desktop {
    use glide_ui::{
        effects::LiquidGlassStyle,
        gld::{Document, State, Value, View},
        gpui::{
            Animation, AnimationExt, AnyElement, ParentElement, SharedString, linear_color_stop,
            linear_gradient,
        },
        prelude::*,
        renderer::{self, Backend, Gpu, RendererConfig, RendererInfo},
        widgets::{WindowExt, button::Button},
    };
    use std::{
        collections::VecDeque,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };

    const SOURCES: &[(&str, &str)] = &[
        ("gallery.gld", include_str!("gallery/gallery.gld")),
        ("components.gld", include_str!("gallery/components.gld")),
    ];

    pub fn run() -> glide_ui::gpui::Result<()> {
        if std::env::args_os().any(|argument| argument == "--help" || argument == "-h") {
            println!(
                "glide_gallery [--watch [entry.gld]] [--renderer auto|vulkan|opengl] [--gpu auto|high|low|name:TEXT|id:NUMBER] [--reset-renderer]"
            );
            return Ok(());
        }
        let config_path = renderer_path();
        let (watch, mut renderer_config) = parse_arguments(&config_path)?;
        let mut restart_arguments = Vec::<std::ffi::OsString>::new();
        if let Some(path) = &watch {
            restart_arguments.push("--watch".into());
            restart_arguments.push(path.clone().into_os_string());
        }

        let entry = watch.clone();
        let document = match &entry {
            Some(path) => Document::load(path)?,
            None => Document::embedded("gallery.gld", SOURCES)?,
        };

        let available = renderer::available().unwrap_or_else(|error| {
            eprintln!("GPU probe failed: {error}");
            Vec::new()
        });
        let meter = FrameMeter::default();
        let renderer_error = Arc::new(Mutex::new(None::<String>));

        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let effect_path = std::env::var_os("GLIDE_GALLERY_SHADER")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/gallery/aurora.wgsl")
            });
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let aurora = match glide_ui::effects::SceneEffect::open(&effect_path) {
            Ok(effect) => effect,
            Err(error) => {
                eprintln!("Aurora effect unavailable: {error}");
                glide_ui::effects::SceneEffect::new(include_str!("gallery/aurora.wgsl"))?
            }
        };
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let shader_status = format!("Source: {}", effect_path.display());
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let shader_status = "Custom scene effects require Linux or FreeBSD.";

        let frosted = LiquidGlassStyle::frosted();
        let view = View::new(document)
            .with_theme("Midnight")
            .with_state("name", "Glide")
            .with_state("progress", 40.)
            .with_state("glass-opacity", 1.)
            .with_state("glass-blur", f64::from(frosted.blur))
            .with_state("glass-refraction", f64::from(frosted.refraction))
            .with_state("glass-preset", "frosted")
            .with_state("glass-dark-label", false)
            .with_state("shader-status", shader_status)
            .with_state(
                "scene-effects",
                cfg!(any(target_os = "linux", target_os = "freebsd")),
            )
            .with_state("show-name", true)
            .with_state(
                "sections",
                Value::List(vec!["Features".into(), "Matrix".into()]),
            )
            .with_state("section", 0.)
            .with_state(
                "headings",
                Value::List(vec!["Feature".into(), "API".into()]),
            )
            .with_state(
                "rows",
                Value::List(vec![
                    Value::List(vec!["Layout".into(), ".gld and Rust".into()]),
                    Value::List(vec!["State and actions".into(), "Rust".into()]),
                    Value::List(vec!["Custom canvas".into(), "Rust".into()]),
                ]),
            )
            .with_state("optics-description", OPTICS_DESCRIPTION)
            .with_state(
                "features",
                Value::List(vec![
                    feature(
                        "syntax",
                        "Layout",
                        "The same document can be loaded from disk or embedded.",
                    ),
                    feature(
                        "state",
                        "State",
                        "Rust handlers update controls and bindings.",
                    ),
                    feature(
                        "style",
                        "Appearance",
                        "Shared styles and named themes provide presentation.",
                    ),
                ]),
            )
            .on("section", |event, state, _, _| {
                if let Some(Value::Number(index)) = event.value {
                    state.insert("section".into(), Value::Number(index));
                }
            })
            .on("glass-preset", |event, state, _, _| {
                if let Some(Value::Text(preset)) = event.value {
                    let style = match preset.as_str() {
                        "clear" => LiquidGlassStyle::clear(),
                        "frosted" => LiquidGlassStyle::frosted(),
                        "thick" => LiquidGlassStyle::thick(),
                        "smoked" => LiquidGlassStyle::smoked(),
                        "readable" => LiquidGlassStyle::readable(),
                        _ => LiquidGlassStyle::default(),
                    };
                    state.insert("glass-dark-label".into(), (preset == "readable").into());
                    state.insert("glass-preset".into(), Value::Text(preset));
                    state.insert("glass-blur".into(), f64::from(style.blur).into());
                    state.insert(
                        "glass-refraction".into(),
                        f64::from(style.refraction).into(),
                    );
                }
            })
            .on("reverse", |_, state, _, _| {
                if let Some(Value::List(features)) = state.get_mut("features") {
                    features.reverse();
                }
            })
            .on("dialog", |_, _, window, cx| {
                window.open_dialog(cx, |dialog, _, _| {
                    dialog
                        .title("The dialog is native")
                        .child("The button dispatches a Rust action that opens this modal.")
                });
            })
            .on("adjust-opacity", |event, state, _, _| {
                if let Value::Number(opacity) = state["glass-opacity"] {
                    let next = match event.value {
                        Some(Value::Number(delta)) => (opacity + delta).clamp(0.25, 1.),
                        _ if opacity > 0.75 => 0.45,
                        _ => 1.,
                    };
                    state.insert("glass-opacity".into(), next.into());
                }
            })
            .on("notification", |_, _, window, cx| {
                window.push_notification("Glide Gallery notification", cx);
            })
            .component("RendererPanel", {
                let available = available.clone();
                let config_path = config_path.clone();
                let meter = meter.clone();
                let renderer_error = renderer_error.clone();
                move |_, _, window, cx| {
                    renderer_panel(
                        &available,
                        &config_path,
                        &meter,
                        &renderer_error,
                        window,
                        cx,
                    )
                }
            });
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let view = view.effect("aurora", aurora.clone()).effect(
            "focus",
            glide_ui::effects::SceneEffect::new(include_str!("gallery/focus.wgsl"))?,
        );
        let mut view = optics(view);

        let mut options = LaunchOptions::new("Glide Gallery").dark().size(940., 820.);
        if let Some(config) = renderer_config.take() {
            options = options.renderer(config);
        }
        if !restart_arguments.is_empty() {
            options = options.restart_arguments(restart_arguments);
        }

        glide_ui::try_run(options, move |_window, app| {
            if let Some(info) = RendererInfo::for_window(_window) {
                eprintln!(
                    "Glide Gallery: {} · {}",
                    info.backend.name(),
                    info.gpu.label()
                );
            }
            app.new(|cx| {
                if let Some(path) = entry {
                    view.hot_reload(path, cx, |error| eprintln!("{error}"))
                        .expect("start Gallery Hot Reload");
                }
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                start_shader_watch(cx, _window.window_handle(), effect_path, aurora);
                start_frame_ticker(cx, meter);
                view
            })
        })
    }

    fn renderer_path() -> PathBuf {
        std::env::var_os("GLIDE_GALLERY_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let state = std::env::var_os("XDG_STATE_HOME")
                    .or_else(|| std::env::var_os("LOCALAPPDATA"))
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::var_os("HOME")
                            .map(|home| PathBuf::from(home).join(".local/state"))
                    })
                    .unwrap_or_else(std::env::temp_dir);
                state.join("glide-gallery/renderer.json")
            })
    }

    fn parse_arguments(
        config_path: &Path,
    ) -> glide_ui::gpui::Result<(Option<PathBuf>, Option<RendererConfig>)> {
        let mut watch = None;
        let mut config = if std::env::args_os().any(|argument| argument == "--reset-renderer") {
            None
        } else {
            renderer::load(config_path)?
        };
        let mut arguments = std::env::args_os().skip(1).peekable();
        while let Some(argument) = arguments.next() {
            let Some(flag) = argument.to_str() else {
                return Err(std::io::Error::other("arguments must be valid UTF-8").into());
            };
            match flag {
                "--watch" => {
                    let optional = arguments
                        .peek()
                        .and_then(|next| next.to_str())
                        .is_some_and(|next| !next.starts_with("--"));
                    watch = Some(if optional {
                        PathBuf::from(arguments.next().expect("peeked argument"))
                    } else {
                        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/gallery/gallery.gld")
                    });
                }
                "--renderer" => {
                    let value = arguments
                        .next()
                        .and_then(|value| value.into_string().ok())
                        .unwrap_or_default();
                    config.get_or_insert_with(RendererConfig::auto).backend =
                        Backend::parse(&value)
                            .map_err(|error| std::io::Error::other(error.to_string()))?;
                }
                "--gpu" => {
                    let value = arguments
                        .next()
                        .and_then(|value| value.into_string().ok())
                        .unwrap_or_default();
                    config.get_or_insert_with(RendererConfig::auto).gpu = Gpu::parse(&value)
                        .map_err(|error| std::io::Error::other(error.to_string()))?;
                }
                "--reset-renderer" => {
                    config = None;
                    let _ = std::fs::remove_file(config_path);
                }
                other => {
                    return Err(std::io::Error::other(format!("unknown argument '{other}'")).into());
                }
            }
        }
        Ok((watch, config))
    }

    fn feature(id: &str, title: &str, description: &str) -> Value {
        Value::Record(State::from([
            ("id".into(), id.into()),
            ("title".into(), title.into()),
            ("description".into(), description.into()),
        ]))
    }

    #[derive(Clone, Default)]
    struct FrameMeter(Arc<Mutex<FrameState>>);

    #[derive(Default)]
    struct FrameState {
        last: Option<Instant>,
        intervals: VecDeque<f32>,
    }

    impl FrameMeter {
        fn tick(&self) {
            let now = Instant::now();
            let mut state = self.0.lock().expect("frame meter poisoned");
            if let Some(last) = state.last {
                let seconds = now.duration_since(last).as_secs_f32();
                if seconds > 0. {
                    state.intervals.push_back(seconds);
                    while state.intervals.len() > 120 {
                        state.intervals.pop_front();
                    }
                }
            }
            state.last = Some(now);
        }

        fn frame_ms(&self) -> f32 {
            let state = self.0.lock().expect("frame meter poisoned");
            if state.intervals.is_empty() {
                return 0.;
            }
            let total: f32 = state.intervals.iter().sum();
            total / state.intervals.len() as f32 * 1000.
        }

        fn fps(&self) -> f32 {
            let milliseconds = self.frame_ms();
            if milliseconds > 0. {
                1000. / milliseconds
            } else {
                0.
            }
        }
    }

    fn start_frame_ticker(cx: &mut Context<View>, meter: FrameMeter) {
        let task = cx.spawn(async move |view, cx| {
            let _meter = meter;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                if view.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        // The Gallery lives for the process lifetime. The task holds only a weak
        // entity handle and stops when the view is released.
        task.detach();
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn start_shader_watch(
        cx: &mut Context<View>,
        window: glide_ui::gpui::AnyWindowHandle,
        path: PathBuf,
        mut effect: glide_ui::effects::SceneEffect,
    ) {
        use glide_ui::gpui::AppContext as _;
        let (send, receive) = async_channel::bounded(1);
        let watcher = match glide_ui::file_watch::FileWatch::new(&path, move |_| {
            let _ = send.try_send(());
        }) {
            Ok(watcher) => watcher,
            Err(error) => {
                eprintln!("shader watcher unavailable: {error}");
                return;
            }
        };
        let task = cx.spawn(async move |view, cx| {
            let _watcher = watcher;
            while receive.recv().await.is_ok() {
                let mut candidate = effect.clone();
                let update = if candidate.path().is_some() {
                    candidate.reload().map(|_| candidate)
                } else {
                    glide_ui::effects::SceneEffect::open(&path)
                };
                let update = match update {
                    Ok(candidate) => {
                        match cx.update_window(window, |_, window, _| candidate.prepare(window)) {
                            Ok(result) => result.map(|()| candidate),
                            Err(_) => break,
                        }
                    }
                    Err(error) => Err(error),
                };
                let updated = match update {
                    Ok(candidate) => {
                        effect = candidate.clone();
                        let status = format!("Reloaded {}.", path.display());
                        view.update(cx, |view, cx| {
                            view.set_effect("aurora", candidate, cx);
                            view.update_state(cx, |state| {
                                state.insert("shader-status".into(), status.into());
                            });
                        })
                    }
                    Err(error) => {
                        let status =
                            format!("Shader error, keeping the last valid effect: {error}");
                        eprintln!("{status}");
                        view.update(cx, |view, cx| {
                            view.update_state(cx, |state| {
                                state.insert("shader-status".into(), status.clone().into());
                            });
                        })
                    }
                };
                if updated.is_err() {
                    break;
                }
            }
        });
        task.detach();
    }

    fn renderer_panel(
        available: &[renderer::RendererCandidate],
        config_path: &Path,
        meter: &FrameMeter,
        error: &Arc<Mutex<Option<String>>>,
        window: &mut Window,
        _cx: &mut Context<View>,
    ) -> AnyElement {
        let info = RendererInfo::for_window(window);
        let requested = renderer::selected();
        let viewport = window.viewport_size();
        let scale = window.scale_factor();
        let mut panel = div().flex().flex_col().gap(px(8.));
        panel = panel.child(div().text_size(px(14.)).child(match &info {
            Some(info) => format!(
                "Active: {} · {} · device {:#06x}",
                info.backend.name(),
                info.gpu.name,
                info.gpu.device
            ),
            None => "Active renderer: unavailable for this window.".into(),
        }));
        panel = panel.child(div().text_size(px(12.)).child(format!(
            "Requested: backend {} · GPU {:?} · {}×{} @ {scale:.2}× · {:.0} FPS ({:.1} ms)",
            requested.backend.name(),
            requested.gpu,
            viewport.width,
            viewport.height,
            meter.fps(),
            meter.frame_ms()
        )));
        let mut buttons = div().flex().flex_row().gap(px(8.)).flex_wrap();
        buttons = buttons.child(Button::new("renderer-auto").label("Auto").on_click({
            let path = config_path.to_owned();
            let error = error.clone();
            move |_, _, cx| apply_renderer(RendererConfig::auto(), &path, &error, cx)
        }));
        // Headless GL enumeration can use a different EGL display than the
        // live window. Let the window's display choose its compatible adapter.
        if available
            .iter()
            .any(|candidate| candidate.backend == Backend::OpenGl)
        {
            buttons = buttons.child(
                Button::new("renderer-gl")
                    .label("OpenGL · display adapter")
                    .on_click({
                        let path = config_path.to_owned();
                        let error = error.clone();
                        move |_, _, cx| apply_renderer(RendererConfig::opengl(), &path, &error, cx)
                    }),
            );
        }
        for (index, candidate) in available
            .iter()
            .filter(|candidate| candidate.backend != Backend::OpenGl)
            .enumerate()
        {
            let config = RendererConfig {
                backend: candidate.backend,
                gpu: Gpu::Name(candidate.gpu.name.clone()),
            };
            buttons = buttons.child(
                Button::new(SharedString::from(format!("renderer-{index}")))
                    .label(format!(
                        "{} · {}",
                        candidate.backend.name(),
                        candidate.gpu.label()
                    ))
                    .on_click({
                        let path = config_path.to_owned();
                        let error = error.clone();
                        move |_, _, cx| apply_renderer(config.clone(), &path, &error, cx)
                    }),
            );
        }
        panel = panel.child(buttons);
        if let Ok(error) = error.lock()
            && let Some(error) = error.as_ref()
        {
            panel = panel.child(div().text_size(px(12.)).child(error.clone()));
        }
        panel
            .child(div().w(px(1.)).h(px(1.)).opacity(0.).with_animation(
                "gallery-frame-meter",
                Animation::new(Duration::from_millis(16)).repeat(),
                {
                    let meter = meter.clone();
                    move |this, _| {
                        meter.tick();
                        this
                    }
                },
            ))
            .into_any_element()
    }

    fn apply_renderer(
        config: RendererConfig,
        path: &Path,
        error: &Arc<Mutex<Option<String>>>,
        cx: &mut App,
    ) {
        let result = (|| -> glide_ui::gpui::Result<()> {
            if let Some(parent) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)?;
            }
            renderer::save(path, &config)?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                if let Ok(executable) = std::env::current_exe() {
                    cx.set_restart_path(executable);
                }
                cx.restart();
            }
            Err(failure) => {
                *error.lock().expect("renderer error poisoned") = Some(failure.to_string());
                cx.refresh_windows();
            }
        }
    }

    fn optics_surface() -> Div {
        div()
            .relative()
            .h(px(236.))
            .rounded_lg()
            .overflow_hidden()
            .bg(linear_gradient(
                120.,
                linear_color_stop(rgb(0x252d68), 0.),
                linear_color_stop(rgb(0x2c756e), 1.),
            ))
            .children((0..48).map(|i| {
                div()
                    .absolute()
                    .top(px(0.))
                    .left(px(20. * i as f32))
                    .w(px(if i % 4 == 0 { 2. } else { 1. }))
                    .h_full()
                    .bg(rgba(0xc5e6ff58))
            }))
            .children((0..12).map(|i| {
                div()
                    .absolute()
                    .top(px(20. * i as f32))
                    .left(px(0.))
                    .h(px(1.))
                    .w_full()
                    .bg(rgba(0xc5e6ff50))
            }))
            .child(
                div()
                    .absolute()
                    .left(px(34.))
                    .top(px(12.))
                    .size(px(88.))
                    .rounded_full()
                    .bg(rgb(0x98dce4)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(244.))
                    .top(px(94.))
                    .size(px(96.))
                    .rounded_full()
                    .bg(rgb(0xfea074))
                    .with_animation(
                        "optics-backdrop",
                        Animation::new(Duration::from_secs(7)).repeat(),
                        |circle, phase| {
                            circle.left(px(244. + 185. * (phase * std::f32::consts::TAU).sin()))
                        },
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(472.))
                    .top(px(84.))
                    .size(px(96.))
                    .rounded_full()
                    .bg(rgb(0xd078ff)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(20.))
                    .bottom(px(6.))
                    .text_color(rgb(0xd7e8ff))
                    .child("20 px grid · moving backdrop"),
            )
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    const OPTICS_DESCRIPTION: &str = "Choose a preset, then tune blur and refraction. The small Rust lens has a moving key light.";

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn optics(view: View) -> View {
        use glide_ui::{effects::SceneLiquidGlass, gpui::canvas};
        let started = Instant::now();
        view.component("Optics", move |_, children, _, _| {
            optics_surface()
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let angle = started.elapsed().as_secs_f32();
                            let mut style = LiquidGlassStyle::clear();
                            style.radius = 24.;
                            style.light = [angle.sin(), -0.8];
                            let _ = SceneLiquidGlass::new().paint(
                                window,
                                bounds,
                                style.scaled(window.scale_factor()),
                            );
                        },
                    )
                    .absolute()
                    .left(px(34.))
                    .top(px(36.))
                    .w(px(116.))
                    .h(px(50.)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(64.))
                        .top(px(48.))
                        .child("Rust lens"),
                )
                .child(optics_foreground(children))
                .into_any_element()
        })
    }

    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    const OPTICS_DESCRIPTION: &str =
        "Scene refraction and custom effects are demonstrated on the Linux and FreeBSD backend.";

    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    fn optics(view: View) -> View {
        view.component("Optics", |_, children, _, _| {
            optics_surface()
                .child(optics_foreground(children))
                .into_any_element()
        })
    }

    fn optics_foreground(children: Vec<AnyElement>) -> Div {
        div()
            .absolute()
            .top(px(91.))
            .left(px(16.))
            .right(px(16.))
            .flex()
            .justify_center()
            .children(children)
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_family = "wasm")))]
fn main() -> glide_ui::gpui::Result<()> {
    desktop::run()
}

#[cfg(any(target_os = "android", target_os = "ios", target_family = "wasm"))]
fn main() {
    eprintln!(
        "The Gallery uses the desktop window runner; see the Android host example for Activity integration."
    );
}
