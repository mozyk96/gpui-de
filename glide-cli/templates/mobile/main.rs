use glide_ui::{app, gld::Document};

fn main() -> glide_ui::gpui::Result<()> {
    let app = app("Glide Mobile Preview").size(650., 740.).min_size(320., 420.);
    if cfg!(debug_assertions) {
        app.load("ui/main.gld").run()
    } else {
        app.document(Document::parse(include_str!("../ui/main.gld"))?)
            .run()
    }
}
