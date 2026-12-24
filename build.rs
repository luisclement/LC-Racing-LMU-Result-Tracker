use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/LC-SIM.ico");
    println!("cargo:rerun-if-changed=assets/LC-SIM.png");

    // 1. Decode icon to raw 256x256 RGBA bytes for egui's runtime window/taskbar icon
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let rgba_out = out_dir.join("icon.rgba");

    let img_source = if Path::new("assets/LC-SIM.png").exists() {
        Path::new("assets/LC-SIM.png")
    } else {
        Path::new("assets/LC-SIM.ico")
    };

    let img = image::open(img_source).expect("Failed to open LC-SIM icon asset");
    let rgba = img
        .resize_exact(256, 256, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    fs::write(&rgba_out, rgba.as_raw()).expect("Failed to write icon.rgba to OUT_DIR");

    // 2. Embed LC-SIM.ico into the Windows .exe resource (Explorer & shortcut icon)
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ico_path = Path::new("assets/LC-SIM.ico");
        if ico_path.exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/LC-SIM.ico");
            res.compile().expect("Failed to embed Windows icon resource");
        }
    }
}
