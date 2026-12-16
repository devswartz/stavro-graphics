fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("emscripten") {
        for arg in [
            "-sDEFAULT_TO_CXX".to_string(),
            "-sALLOW_MEMORY_GROWTH=1".to_string(),
        ] {
            println!("cargo:rustc-link-arg-bins={arg}");
        }
    }
}
