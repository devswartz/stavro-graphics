//! Large assets are in a program once. Named through a constant that owns its
//! bytes, one is copied into every compilation unit that uses it; the demo
//! carried 14 copies of Bravura's metadata (docs/FIRST-LAUNCH-MEMORY.md).
//! This test's own program uses them from several crates and is searched.

use stavro_graphics_chart::{board::PHOTO_PNG, chart::ChartConfig, chart::FixtureChart};
use stavro_graphics_skia::fonts::bundled;

/// Where `asset` starts in `program`.
fn copies(program: &[u8], asset: &[u8]) -> usize {
    // A slice from the middle: file heads can be alike.
    let at = asset.len() / 2;
    let part = &asset[at..at + 256];
    program.windows(part.len()).filter(|w| *w == part).count()
}

#[test]
fn large_assets_are_embedded_once() {
    // Lays out the chart, so its crate's uses are linked in.
    let book = bundled::book().unwrap();
    let config = ChartConfig::bundled(600., 16.);
    FixtureChart::new(&config, &book).unwrap();
    // All of it is checked before the test fails, so that one fault does not
    // hide another.
    let mut wrong = Vec::new();
    // One address, which the once-per-process parse relies on.
    if !std::ptr::eq(config.smufl_metadata, bundled::BRAVURA_METADATA) {
        wrong.push("Bravura.json has more than one address".to_owned());
    }
    let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    for (name, asset) in [
        ("Bravura.json", bundled::BRAVURA_METADATA.as_bytes()),
        ("lake.png", PHOTO_PNG),
        ("Bravura.otf", bundled::BRAVURA),
        ("NotoSansKR", bundled::NOTO_SANS_KR),
    ] {
        let n = copies(&program, asset);
        if n != 1 {
            wrong.push(format!("{name} is in the program {n} times"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}

#[test]
fn a_second_copy_is_counted() {
    let asset = bundled::BRAVURA_METADATA.as_bytes();
    let mut twice = asset.to_vec();
    assert_eq!(copies(&twice, asset), 1);
    twice.extend_from_slice(asset);
    assert_eq!(copies(&twice, asset), 2);
    assert_eq!(copies(&twice[..asset.len() / 2], asset), 0);
}
