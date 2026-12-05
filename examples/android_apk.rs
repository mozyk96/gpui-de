//! NativeActivity entry point for the Android validation APK.
#![cfg(target_os = "android")]

use glide_ui::{gpui::AppContext, prelude::*, widgets::button::Button};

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

// android-activity's NativeActivity entry point calls this exported Rust symbol.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
fn android_main(app: android_activity::AndroidApp) {
    gpui_mobile::android::jni::run_native_activity(app, |cx| {
        glide_ui::initialize(cx, ColorMode::Dark);
        glide_ui::open_window_with(Default::default(), cx, |_, cx| cx.new(|_| Counter(0)))
            .expect("open the Android validation window");
    });
}
