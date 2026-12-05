#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() -> glide_ui::gpui::Result<()> {
    use glide_ui::{ColorMode, app, gld::Document};

    let document = Document::embedded(
        "main.gld",
        &[
            ("main.gld", include_str!("materials/main.gld")),
            ("components.gld", include_str!("materials/components.gld")),
        ],
    )?;
    let app = app("Glide materials")
        .size(820., 530.)
        .theme("Midnight")
        .color_mode(ColorMode::Dark)
        .state(
            "scene-effects",
            cfg!(any(target_os = "linux", target_os = "freebsd")),
        )
        .document(document);
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    let app = {
        use glide_ui::effects::SceneEffect;
        app.effect(
            "aurora",
            SceneEffect::new(include_str!("materials/aurora.wgsl"))?,
        )
        .effect(
            "focus",
            SceneEffect::new(include_str!("materials/focus.wgsl"))?,
        )
    };
    app.run()
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() -> std::process::ExitCode {
    eprintln!("materials requires a desktop window; on Android see examples/android_host.rs");
    std::process::ExitCode::FAILURE
}
