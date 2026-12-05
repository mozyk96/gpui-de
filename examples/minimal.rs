#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() -> glide_ui::gpui::Result<()> {
    use glide_ui::{
        app,
        gld::{Document, StateAccess},
    };

    let application =
        app("Glide counter")
            .size(700., 480.)
            .state("count", 0.)
            .on("increment", |state| {
                state.set("count", state.number("count").unwrap_or_default() + 1.);
            });
    #[cfg(not(target_family = "wasm"))]
    if std::env::args_os().any(|argument| argument == "--watch") {
        return application
            .load("examples/counter.gld")
            .hot_reload(true)
            .run();
    }
    application
        .document(Document::parse(include_str!("counter.gld"))?)
        .run()
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() -> std::process::ExitCode {
    eprintln!("minimal requires a desktop window; on Android see examples/android_host.rs");
    std::process::ExitCode::FAILURE
}
