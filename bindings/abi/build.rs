fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    let libs: &[&str] = match os.as_str() {
        "windows" => &["opengl32", "gdi32", "user32"],
        "macos" => &["framework=OpenGL"],
        "linux" => &["GL", "X11"],
        _ => return,
    };
    println!("cargo:rerun-if-changed=src/device.c");
    cc::Build::new()
        .file("src/device.c")
        .compile("stavro_device");
    for lib in libs {
        println!("cargo:rustc-link-lib={lib}")
    }
}
