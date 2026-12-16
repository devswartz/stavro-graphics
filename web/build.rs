fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("emscripten") {
        for arg in [
            "-sDEFAULT_TO_CXX".to_string(),
            "-sALLOW_MEMORY_GROWTH=1".to_string(),
            // WebGL 2 for Skia's Ganesh GL backend (the page creates the
            // context with emscripten's GL.createContext; docs/WEB.md).
            "-sMAX_WEBGL_VERSION=2".to_string(),
            // Emscripten's default stack is 64 KB, and overflowing it is
            // silent: it corrupts static data. The M9 page layout, built for
            // every chart the shared viewport suite creates, went past it and
            // crashed the browser tab. Native main threads have 1 to 8 MB.
            "-sSTACK_SIZE=4MB".to_string(),
        ] {
            println!("cargo:rustc-link-arg-bins={arg}");
        }
    }
}
