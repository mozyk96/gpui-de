fn main() {
    println!("cargo::rustc-check-cfg=cfg(gpui_de_scene_backdrop)");
    println!("cargo::rerun-if-env-changed=GPUI_DE_SCENE_BACKDROP");
    if std::env::var("GPUI_DE_SCENE_BACKDROP").as_deref() == Ok("1") {
        println!("cargo::rustc-cfg=gpui_de_scene_backdrop");
    }
}
