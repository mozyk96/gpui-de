use glide_ui::{
    ColorMode, app,
    gld::{Document, StateAccess},
};

fn main() -> glide_ui::gpui::Result<()> {
    let app = app("Glide Desktop")
        .size(900., 600.)
        .color_mode(ColorMode::Dark)
        .state("count", 0.)
        .state("name", "")
        .on("increment", |state| {
            state.set("count", state.number("count").unwrap_or_default() + 1.);
        });
    if cfg!(debug_assertions) {
        app.load("ui/main.gld").run()
    } else {
        app.document(Document::parse(include_str!("../ui/main.gld"))?)
            .run()
    }
}
