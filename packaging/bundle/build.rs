//! Finds the compiled libraries for the target, and refuses a compiler that
//! cannot read them with a message that says what to do.
#![forbid(unsafe_code)]

use std::path::Path;
use std::process::{exit, Command};

fn fail(message: &str) -> ! {
    println!("cargo::error={message}");
    exit(1);
}

/// What `command` prints, or nothing if it does not run.
fn output(command: &mut Command) -> String {
    let done = command.output().ok().filter(|o| o.status.success());
    done.map_or_else(String::new, |o| {
        String::from_utf8_lossy(&o.stdout).trim().to_owned()
    })
}

fn main() {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let (target, version) = (var("TARGET"), var("CARGO_PKG_VERSION"));
    let lib = Path::new(&var("CARGO_MANIFEST_DIR"))
        .join("lib")
        .join(&target);
    let facts = lib.join("bundle.txt");
    println!("cargo::rerun-if-changed={}", facts.display());

    let Ok(facts) = std::fs::read_to_string(&facts) else {
        fail(&format!(
            "this bundle of stavro-graphics-sdk {version} has no libraries for {target}. Unpack \
             the bundle for that target into the same folder, or use the source crates."
        ));
    };
    let fact = |key: &str| {
        let mut lines = facts.lines().filter_map(|l| l.split_once('='));
        lines.find(|(k, _)| *k == key).map_or("", |(_, v)| v)
    };

    let (built_by, compiler) = (
        fact("rustc"),
        output(Command::new(var("RUSTC")).arg("--version")),
    );
    if compiler != built_by {
        let channel = built_by.split(' ').nth(1).unwrap_or_default();
        fail(&format!(
            "this bundle of stavro-graphics-sdk {version} was built by `{built_by}`, but this \
             project is being built by `{compiler}`. Compiled Rust libraries work only with the \
             exact compiler that made them. Install it with `rustup toolchain install {channel}` \
             and build with `cargo +{channel} build`, or take the bundle for your compiler, or \
             use the source crates."
        ));
    }
    if std::env::var_os("CARGO_FEATURE_GL").is_some() && fact("features") != "gl" {
        fail(&format!(
            "this bundle of stavro-graphics-sdk {version} for {target} was built without the \
             feature `gl`. Leave the feature out, or use the source crates."
        ));
    }
    let static_crt = var("CARGO_CFG_TARGET_FEATURE").contains("crt-static");
    if target.contains("windows") && static_crt {
        fail(
            "this bundle needs the dynamic C runtime. Remove `+crt-static`, or use the source \
             crates.",
        );
    }

    println!("cargo::rustc-link-search={}", lib.display());
    if target.contains("apple") {
        // The renderer asks for a library that comes with Xcode's clang.
        let dir = output(Command::new("xcrun").args(["clang", "--print-runtime-dir"]));
        if dir.is_empty() {
            fail("`xcrun clang` does not run: install Xcode or its command line tools.");
        }
        println!("cargo::rustc-link-search=native={dir}");
    }
}
