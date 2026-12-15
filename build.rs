use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.jpg");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let jpg_path = Path::new("assets/icon.jpg");
        let ico_path = Path::new("assets/icon.ico");

        if jpg_path.exists() {
            let img = image::open(jpg_path).expect("Failed to open assets/icon.jpg");
            let resized = img.resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
            resized.save(ico_path).expect("Failed to generate assets/icon.ico");

            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.compile().expect("Failed to embed Windows icon resource");
        }
    }
}
