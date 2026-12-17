//! `--regression-check` (M11): every headless suite in one process, one
//! pass/fail row each, so a regression anywhere in M0–M11 shows on every
//! target in one place.
//!
//! The suites are the existing check entry points, called in-process
//! exactly as their own `--…-check` flags call them: replay fixtures (M2),
//! motion (M2), viewport (M3), paths (M4), images (M5), nested (M6), curl
//! (M7), text (M8), print (M9) and integration (M11). Perf (M10) needs a
//! real window and stays its own job. A suite that returns an error or
//! panics fails its row; the rest still run. The report's `pass` is the AND
//! of all rows.
//!
//! `scripts/regression-summary.py` turns `regression-<os>.json` (and any
//! host results beside it) into the CI step summary.

use crate::{
    curl_check, images_check, integration_check, motion_check, nested_check, paths_check,
    print_check, replay, text_check, viewport_check,
};
use serde_json::{json, Value};
use stavro_graphics_skia::FontBook;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

/// The suites in run order: name, milestone and the flag that runs it alone.
pub const SUITES: [(&str, &str, &str); 10] = [
    ("replay", "M2", "--replay-check"),
    ("motion", "M2", "--motion-check"),
    ("viewport", "M3", "--viewport-check"),
    ("paths", "M4", "--paths-check"),
    ("images", "M5", "--images-check"),
    ("nested", "M6", "--nested-check"),
    ("curl", "M7", "--curl-check"),
    ("text", "M8", "--text-check"),
    ("print", "M9", "--print-check"),
    ("integration", "M11", "--integration-check"),
];

/// Run one suite: `Ok(detail)` on a pass, `Err(message)` on a failure.
fn suite(
    name: &str,
    book: &FontBook,
    memory: &mut dyn FnMut() -> Option<u64>,
) -> Result<String, String> {
    let passed = |v: Value| -> Result<String, String> {
        if v["pass"] == true {
            Ok(String::new())
        } else {
            Err(format!("pass is {}: {}", v["pass"], v["failures"]))
        }
    };
    match name {
        "replay" => replay::check_fixtures(book).map(|l| format!("{} fixtures", l.len())),
        "motion" => motion_check::run(book).and_then(passed),
        "viewport" => viewport_check::run(book).and_then(passed),
        "paths" => paths_check::run(book).and_then(passed),
        "images" => images_check::run(book).and_then(passed),
        "nested" => nested_check::run(book).and_then(passed),
        "curl" => curl_check::run(book).and_then(passed),
        "text" => text_check::run(book).and_then(passed),
        "print" => print_check::run(book, &print_check::exports(book)?).and_then(passed),
        "integration" => {
            let v = integration_check::run(book, memory);
            let parts = v["parts"].as_object().map_or(0, |p| p.len());
            passed(v).map(|_| format!("{parts} parts"))
        }
        _ => Err(format!("unknown suite {name}")),
    }
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".to_owned())
}

/// Run every suite and return the report.
pub fn run(book: &FontBook, memory: &mut dyn FnMut() -> Option<u64>) -> Value {
    run_only(book, memory, &SUITES.map(|s| s.0))
}

/// Run the named suites (names from [SUITES]) and return the report.
pub fn run_only(book: &FontBook, memory: &mut dyn FnMut() -> Option<u64>, names: &[&str]) -> Value {
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for name in names {
        let (milestone, flag) = SUITES
            .iter()
            .find(|s| s.0 == *name)
            .map_or(("?", "?"), |s| (s.1, s.2));
        let start = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| suite(name, book, memory)))
            .unwrap_or_else(|p| Err(format!("panicked: {}", panic_text(p.as_ref()))));
        let seconds = (start.elapsed().as_secs_f64() * 100.).round() / 100.;
        let (pass, detail) = match result {
            Ok(d) => (true, d),
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                (false, e)
            }
        };
        rows.push(json!({
            "suite": name,
            "milestone": milestone,
            "flag": flag,
            "pass": pass,
            "seconds": seconds,
            "detail": detail,
        }));
    }
    json!({
        "check": "regression",
        "milestone": "M11",
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "build": if cfg!(debug_assertions) { "debug" } else { "release" },
        "pass": failures.is_empty(),
        "failures": failures,
        "suites": rows,
    })
}

/// The report as a markdown pass/fail table.
pub fn markdown(report: &Value) -> String {
    let mut out = format!(
        "### Regression check: {} ({})\n\n| Suite | Milestone | Result | Seconds | Detail |\n| --- | --- | --- | ---: | --- |\n",
        report["os"].as_str().unwrap_or("?"),
        report["build"].as_str().unwrap_or("?"),
    );
    for row in report["suites"].as_array().into_iter().flatten() {
        let detail = row["detail"]
            .as_str()
            .unwrap_or("")
            .replace('|', "\\|")
            .replace('\n', " ");
        let detail: String = if detail.chars().count() > 300 {
            detail.chars().take(300).collect::<String>() + "…"
        } else {
            detail
        };
        out += &format!(
            "| {} | {} | {} | {:.2} | {} |\n",
            row["suite"].as_str().unwrap_or("?"),
            row["milestone"].as_str().unwrap_or("?"),
            if row["pass"] == true {
                "pass"
            } else {
                "**FAIL**"
            },
            row["seconds"].as_f64().unwrap_or(0.),
            detail,
        );
    }
    out += &format!(
        "\n**{}**\n",
        if report["pass"] == true {
            "All suites pass."
        } else {
            "FAILED."
        }
    );
    out
}

/// The `--regression-check [dir]` entry point: run, print the table, save
/// `regression-<os>.json` and `regression-<os>.md` in `dir` if given; exit 1
/// on any failure.
pub fn main(
    dir: Option<&std::path::Path>,
    memory: &mut dyn FnMut() -> Option<u64>,
) -> std::process::ExitCode {
    let book = match stavro_graphics_skia::fonts::bundled::book() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("stavro-graphics-demo: bundled fonts: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let report = run(&book, memory);
    let table = markdown(&report);
    if let Some(dir) = dir {
        let os = std::env::consts::OS;
        let text = serde_json::to_string_pretty(&report).unwrap_or_default() + "\n";
        for (name, bytes) in [
            (format!("regression-{os}.json"), text.as_bytes()),
            (format!("regression-{os}.md"), table.as_bytes()),
        ] {
            if let Err(e) = crate::export::write_file(&dir.join(name), bytes) {
                eprintln!("stavro-graphics-demo: {e}");
                return std::process::ExitCode::FAILURE;
            }
        }
    }
    println!("{table}");
    if report["pass"] == true {
        std::process::ExitCode::SUCCESS
    } else {
        eprintln!(
            "stavro-graphics-demo: regression check failed: {}",
            report["failures"]
        );
        std::process::ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> FontBook {
        stavro_graphics_skia::fonts::bundled::book().unwrap()
    }

    #[test]
    fn an_unknown_suite_fails_its_row() {
        let r = run_only(&book(), &mut || Some(1), &["nonsense"]);
        assert_eq!(r["pass"], false);
        assert!(r["failures"][0].as_str().unwrap().contains("unknown suite"));
    }

    #[test]
    fn a_fast_suite_passes_and_tabulates() {
        let r = run_only(&book(), &mut || Some(1), &["replay", "motion"]);
        assert_eq!(r["pass"], true, "{r}");
        assert_eq!(r["suites"].as_array().unwrap().len(), 2);
        let md = markdown(&r);
        assert!(md.contains("| replay | M2 | pass |"), "{md}");
        assert!(md.contains("All suites pass."));
    }

    #[test]
    fn a_failing_suite_fails_the_report_and_the_table() {
        let r = run_only(&book(), &mut || Some(1), &["motion", "nonsense"]);
        assert_eq!(r["pass"], false);
        assert_eq!(r["suites"][0]["pass"], true);
        let md = markdown(&r);
        assert!(md.contains("| nonsense | ? | **FAIL** |"), "{md}");
        assert!(md.contains("FAILED."));
    }
}
