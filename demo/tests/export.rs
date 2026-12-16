//! PDF export: run the real `stavro-graphics-demo --export-pdf` binary from
//! an unrelated working directory, then reopen the PDF with poppler through
//! `scripts/validate-pdf.py` (the same validator the scripts and CI use).
//! Needs poppler-utils and python3; a missing tool fails the test.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn demo() -> Command {
    Command::new(env!("CARGO_BIN_EXE_stavro-graphics-demo"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/test-output")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn validate(pdf: &Path, placements: &Path) -> Output {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/validate-pdf.py");
    // The python launcher is `python` on Windows, `python3` elsewhere.
    let python = if cfg!(windows) { "python" } else { "python3" };
    Command::new(python)
        .arg("-I")
        .arg(script)
        .arg(pdf)
        .arg(placements)
        .output()
        .expect("python3 is required to run the PDF validator")
}

fn export(dir: &Path) -> (PathBuf, PathBuf) {
    let pdf = dir.join("sheet.pdf");
    let out = demo()
        .current_dir(std::env::temp_dir()) // unrelated working directory
        .arg("--export-pdf")
        .arg(&pdf)
        .output()
        .expect("demo runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let placements = dir.join("placements.json");
    std::fs::write(&placements, &out.stdout).unwrap();
    (pdf, placements)
}

#[test]
fn export_pdf_from_another_directory_passes_the_poppler_validation() {
    let dir = scratch("export");
    let (pdf, placements) = export(&dir);
    let out = validate(&pdf, &placements);
    let log = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{log}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(log.contains("PDF validation passed"), "{log}");
    assert!(!log.contains("FAIL"), "{log}");
}

/// Positive control for the validator: with the two regions swapped the
/// highlight appears in the "upper" region, which must be rejected.
#[test]
fn the_validator_rejects_a_sheet_whose_regions_do_not_match() {
    let dir = scratch("export-swapped");
    let (pdf, placements) = export(&dir);
    let text = std::fs::read_to_string(&placements).unwrap();
    let find = |key: &str| {
        let i = text.find(key).unwrap() + key.len();
        let end = text[i..].find(']').unwrap() + i + 1;
        text[i..end].to_owned()
    };
    let (upper, lower) = (find("\"upper\": "), find("\"lower\": "));
    let swapped = text
        .replace(&upper, "@@")
        .replace(&lower, &upper)
        .replace("@@", &lower);
    std::fs::write(&placements, swapped).unwrap();
    let out = validate(&pdf, &placements);
    let log = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{log}");
    assert!(log.contains("FAIL"), "{log}");
}

/// Page 2 carries the M4 gallery as vectors and page 3 the M5 image board:
/// three pages, gradients as PDF shadings, and images with soft masks (SkPDF
/// writes object dictionaries uncompressed). The validator checks per page
/// that page 2 holds no image and page 3 its images and masks.
#[test]
fn the_m4_page_is_vector_and_the_m5_page_has_masked_images() {
    let dir = scratch("export-vector");
    let (pdf, placements) = export(&dir);
    let bytes = std::fs::read(&pdf).unwrap();
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"/Count 3"), "three pages");
    assert!(has(b"/Shading"), "gradients are PDF shadings");
    assert!(has(b"/Subtype /Image"), "page 3 images");
    assert!(has(b"/SMask"), "page 3 soft masks");
    let out = validate(&pdf, &placements);
    let log = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{log}");
    assert!(log.contains("ok    page 2 has no images"), "{log}");
    assert!(log.contains("ok    page 3 has soft masks"), "{log}");
    let text = std::fs::read_to_string(&placements).unwrap();
    assert!(
        text.contains("\"gallery\": [52.5, 35, 504, 717.5]"),
        "{text}"
    );
    assert!(text.contains("\"board\": [18, 36, 576, 560]"), "{text}");
}

/// Positive control for page 3: a board region one inch off must fail.
#[test]
fn the_validator_rejects_a_misplaced_board() {
    let dir = scratch("export-board-moved");
    let (pdf, placements) = export(&dir);
    let text = std::fs::read_to_string(&placements).unwrap();
    std::fs::write(
        &placements,
        text.replace("\"board\": [18, 36,", "\"board\": [18, 108,"),
    )
    .unwrap();
    let out = validate(&pdf, &placements);
    let log = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{log}");
    assert!(log.contains("FAIL  page 3"), "{log}");
}

/// Positive control for page 2: a gallery region one inch off must fail.
#[test]
fn the_validator_rejects_a_misplaced_gallery() {
    let dir = scratch("export-gallery-moved");
    let (pdf, placements) = export(&dir);
    let text = std::fs::read_to_string(&placements).unwrap();
    std::fs::write(
        &placements,
        text.replace("\"gallery\": [52.5, 35,", "\"gallery\": [52.5, 107,"),
    )
    .unwrap();
    let out = validate(&pdf, &placements);
    let log = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{log}");
    assert!(log.contains("FAIL  page 2"), "{log}");
}

#[test]
fn export_fails_visibly_when_the_file_cannot_be_written() {
    let dir = scratch("export-bad");
    let blocker = dir.join("file");
    std::fs::write(&blocker, b"not a directory").unwrap();
    let out = demo()
        .arg("--export-pdf")
        .arg(blocker.join("sheet.pdf"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("export failed"));
    assert!(out.stdout.is_empty(), "no success line on failure");
}

#[test]
fn an_unknown_flag_prints_usage_and_exits_non_zero() {
    let out = demo().arg("--bogus").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--export-pdf"));
}
