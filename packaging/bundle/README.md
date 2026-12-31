# stavro-graphics-sdk, compiled

Compiled libraries of Stavro Graphics for **one exact Rust version**, and a small package that points Cargo at them. `lib/<target>/bundle.txt` names the compiler, the target, the features and the commit.

Put this folder beside your project and depend on it:

```toml
[dependencies]
stavro-graphics-sdk = { path = "../<this folder>" }
```

Build with the compiler in the folder's name, for example with a `rust-toolchain.toml` in your project. Any other compiler is refused with a message.

- Bundles of the same version and compiler for other targets can be unpacked into this same folder.
- Linux programs link to the system's fontconfig and FreeType, so building needs their development packages. macOS needs Xcode or its command line tools; Windows the Visual Studio C++ build tools.
- The features are fixed: `gl` is in the Windows and Linux bundles and not in the macOS one.

Licences: MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). The renderer and other libraries inside are listed in `THIRD-PARTY-NOTICES`, and the fonts compiled in are under the SIL Open Font License 1.1 (`fonts/`). A program that ships them must ship those notices.
