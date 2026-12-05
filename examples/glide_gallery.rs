#[cfg(not(any(target_os = "android", target_os = "ios", target_family = "wasm")))]
mod desktop {
    use glide_ui::{
        gld::{Document, State, Value, View},
        gpui::{AnyElement, ParentElement, linear_color_stop, linear_gradient},
        prelude::*,
        widgets::WindowExt,
    };

    const SOURCES: &[(&str, &str)] = &[
        ("gallery.gld", include_str!("gallery/gallery.gld")),
        ("components.gld", include_str!("gallery/components.gld")),
    ];

    pub fn run() -> glide_ui::gpui::Result<()> {
        let entry = match std::env::args_os().skip(1).collect::<Vec<_>>().as_slice() {
            [] => None,
            [flag] if flag == "--watch" => Some(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("examples/gallery/gallery.gld"),
            ),
            [flag, path] if flag == "--watch" => Some(path.into()),
            _ => Err(std::io::Error::other(
                "usage: glide_gallery [--watch [entry.gld]]",
            ))?,
        };
        let document = match &entry {
            Some(path) => Document::load(path)?,
            None => Document::embedded("gallery.gld", SOURCES)?,
        };
        let mut view = View::new(document)
            .with_theme("Midnight")
            .with_state("name", "Glide")
            .with_state("progress", 40.)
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
            .on("name", |event, state, _, _| {
                if let Some(Value::Text(name)) = event.value {
                    state.insert("name".into(), Value::Text(name));
                }
            })
            .on("progress", |event, state, _, _| {
                if let Some(Value::Number(progress)) = event.value {
                    state.insert("progress".into(), Value::Number(progress));
                }
            })
            .on("section", |event, state, _, _| {
                if let Some(Value::Number(index)) = event.value {
                    state.insert("section".into(), Value::Number(index));
                }
            })
            .on("show-name", |event, state, _, _| {
                if let Some(Value::Bool(show)) = event.value {
                    state.insert("show-name".into(), Value::Bool(show));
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
            .on("notification", |_, _, window, cx| {
                window.push_notification("Glide Gallery notification", cx);
            });
        view = optics(view);

        glide_ui::run(
            LaunchOptions::new("Glide Gallery").dark().size(900., 760.),
            |_, app| {
                app.new(|cx| {
                    if let Some(path) = entry {
                        view.hot_reload(path, cx, |error| eprintln!("{error}"))
                            .expect("start Gallery Hot Reload");
                    }
                    view
                })
            },
        );
        Ok(())
    }

    fn feature(id: &str, title: &str, description: &str) -> Value {
        Value::Record(State::from([
            ("id".into(), id.into()),
            ("title".into(), title.into()),
            ("description".into(), description.into()),
        ]))
    }

    fn optics_surface(children: Vec<AnyElement>) -> Div {
        div()
            .relative()
            .h(px(154.))
            .rounded_lg()
            .bg(linear_gradient(
                120.,
                linear_color_stop(rgb(0x4b3275), 0.),
                linear_color_stop(rgb(0x24706b), 1.),
            ))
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
                    .left(px(106.))
                    .top(px(58.))
                    .size(px(80.))
                    .rounded_full()
                    .bg(rgb(0xfea074)),
            )
            .child(
                div()
                    .absolute()
                    .right(px(12.))
                    .bottom(px(12.))
                    .children(children),
            )
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    const OPTICS_DESCRIPTION: &str =
        "A custom GPUI canvas applies Liquid Glass refraction to the scene.";

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn optics(view: View) -> View {
        use glide_ui::{
            effects::{LiquidGlassStyle, SceneLiquidGlass},
            gpui::canvas,
        };
        let lens = SceneLiquidGlass::new();
        view.component("Optics", move |_, children, _, _| {
            let lens = lens.clone();
            // Draw the lens after the background bars and before the label.
            optics_surface(Vec::new())
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            lens.paint(window, bounds, LiquidGlassStyle::default())
                                .expect("the Gallery uses Glide's scene backend");
                        },
                    )
                    .absolute()
                    .left(px(60.))
                    .top(px(22.))
                    .w(px(166.))
                    .h(px(104.)),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(12.))
                        .bottom(px(12.))
                        .children(children),
                )
                .into_any_element()
        })
    }

    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    const OPTICS_DESCRIPTION: &str =
        "Scene refraction is demonstrated on the Linux and FreeBSD backend.";

    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    fn optics(view: View) -> View {
        view.component("Optics", |_, children, _, _| {
            optics_surface(children).into_any_element()
        })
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
