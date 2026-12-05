#[cfg(target_os = "android")]
use glide_ui::{ColorMode, app, gld::Document, gpui::AppContext};

// Entry point called by android-activity's NativeActivity bridge.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(activity: android_activity::AndroidApp) {
    let ui = app("Glide Mobile").document(
        Document::parse(include_str!("../ui/main.gld")).expect("parse embedded Glide UI"),
    );
    gpui_mobile::android::jni::run_native_activity(activity, move |cx| {
        glide_ui::initialize(cx, ColorMode::System);
        let view = ui.into_view().expect("load embedded Glide UI");
        glide_ui::open_window_with(Default::default(), cx, |_, cx| cx.new(|_| view))
            .expect("open the NativeActivity window");
    });
}
