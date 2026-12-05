//! Rust side of an Android Activity integration. Call `start` after the
//! Activity has registered itself via the GPUI-CE host bridge, before
//! forwarding its first `SurfaceHolder` callback.
#![cfg(target_os = "android")]

use glide_ui::app::android_host;
use glide_ui::gpui::{self, AppContext};
use glide_ui::prelude::*;
use glide_ui::widgets::button::Button;

struct Counter(usize);

impl Render for Counter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                Button::new("increment")
                    .label(format!("Count: {}", self.0))
                    .on_click(cx.listener(|counter, _, _, cx| {
                        counter.0 += 1;
                        cx.notify();
                    })),
            )
    }
}

/// Register the first launch and the root view for each hosted surface.
pub fn start() {
    android_host::on_open_window(|_, cx| {
        glide_ui::open_window_with(gpui::WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Counter(0))
        })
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
