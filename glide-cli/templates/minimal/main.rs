use glide_ui::{app, gld::Document};

fn main() -> glide_ui::gpui::Result<()> {
    let app = app("Hello Glide").size(720., 480.);
    if cfg!(debug_assertions) {
        app.load("ui/main.gld").run()
    } else {
        app.document(Document::parse(include_str!("../ui/main.gld"))?)
            .run()
    }
}
