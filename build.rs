use image::imageops::FilterType;
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    // app.png: the icon of the window and the taskbar. logo.png: the logo on top in the window.
    for (from, to, size) in [("assets/app.png", "icon.rgba", 256), ("assets/logo.png", "logo.rgba", 168)] {
        let picture = image::open(from).expect("missing picture in assets");
        let rgba = picture.resize_exact(size, size, FilterType::Lanczos3).to_rgba8();
        fs::write(out.join(to), rgba.as_raw()).expect("could not write the picture");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "LCRacing LMU Result Tracker");
        res.set("FileDescription", "LCRacing LMU Result Tracker");
        res.compile().expect("could not put the icon into the program");
    }
}
