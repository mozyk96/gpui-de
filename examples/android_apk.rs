//! NativeActivity entry point for the Android validation APK.
#![cfg(target_os = "android")]

use glide_ui::{
    ColorMode,
    gld::{Document, StateAccess},
    gpui::AppContext,
};

// android-activity's NativeActivity entry point calls this exported Rust symbol.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
fn android_main(app: android_activity::AndroidApp) {
    gpui_mobile::android::jni::run_native_activity(app, |cx| {
        glide_ui::initialize(cx, ColorMode::Dark);
        let document =
            Document::parse(include_str!("counter.gld")).expect("parse embedded counter");
        let view = glide_ui::app("Counter")
            .document(document)
            .state("count", 0.)
            .on("increment", |state| {
                state.set("count", state.number("count").unwrap_or_default() + 1.);
            })
            .into_view()
            .expect("load counter");
        glide_ui::open_window_with(Default::default(), cx, |_, cx| cx.new(|_| view))
            .expect("open the Android validation window");
    });
}
