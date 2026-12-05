//! Rust side of an Android Activity integration. Call `start` after the
//! Activity has registered itself via the GPUI-CE host bridge, before
//! forwarding its first `SurfaceHolder` callback.
#![cfg(target_os = "android")]

use glide_ui::app::android_host;
use glide_ui::gld::{Document, StateAccess};
use glide_ui::gpui::{self, AppContext};
use glide_ui::{ColorMode, app};

/// Register the first launch and the root view for each hosted surface.
pub fn start() {
    android_host::on_open_window(|_, cx| {
        let document =
            Document::parse(include_str!("counter.gld")).expect("parse embedded counter");
        let view = app("Counter")
            .document(document)
            .state("count", 0.)
            .on("increment", |state| {
                state.set("count", state.number("count").unwrap_or_default() + 1.);
            })
            .into_view()
            .expect("load counter");
        glide_ui::open_window_with(gpui::WindowOptions::default(), cx, |_, cx| cx.new(|_| view))
            .expect("open GPUI content for the Android host");
    });
    #[cfg(feature = "assets")]
    let assets = gpui::assets::Assets;
    #[cfg(not(feature = "assets"))]
    let assets = glide_ui::widgets::widget_assets();
    android_host::start_with_assets(assets, |cx| {
        glide_ui::initialize(cx, ColorMode::System);
    });
}
