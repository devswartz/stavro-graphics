//! `cargo run -p stavro-graphics-uniffi-bindgen --bin uniffi-bindgen -- generate --library …`
#![forbid(unsafe_code)]

fn main() {
    uniffi::uniffi_bindgen_main()
}
