//! `stavro-graphics-demo`: the desktop window (winit + Skia on the GPU or
//! the CPU), the
//! scripted `--smoke` run, and headless `--export-pdf <path>`. The native
//! Apple apps under `apple/` reach the same view through `stavro-graphics-ffi`.
//!
//! The export needs no display or GPU, and no files next to the executable:
//! the fonts are embedded in the binary by the Skia backend crate.

#[cfg(feature = "window")]
mod shell;

use stavro_graphics_demo::export::export_pdf;
#[cfg(feature = "window")]
use stavro_graphics_demo::launch::Launch;
use stavro_graphics_demo::replay;
#[cfg(feature = "window")]
use stavro_graphics_demo::window::Renderer;
use std::process::ExitCode;

const USAGE: &str = "\
Stavro Graphics M0 demo

usage: stavro-graphics-demo                  open the window (on Windows the
                                             M11 native shell: menu bar, context
                                             menu, UI Automation, New Window)
       stavro-graphics-demo --shell          open the M11 shell (every platform)
       stavro-graphics-demo --shell-smoke [dir]
                                             scripted M11 shell run: commands vs
                                             shortcuts, focus, ink, display change,
                                             parity, accessibility, 5+50 window
                                             create/dispose cycles, frame time,
                                             latency, idle; print the report
                                             (exit 1 on any failure); with a dir,
                                             also write m11-windows.json there
       stavro-graphics-demo --smoke          scripted window run: replay input,
                                             two idle seconds, print timings
       stavro-graphics-demo --export-pdf <path>
       stavro-graphics-demo --renderer=gpu|cpu|auto [<window, --shell, --shell-smoke, --perf-check, --smoke or --record>]
                                             pick the window's renderer (default
                                             auto: GPU, else the CPU)
       stavro-graphics-demo --record <path>   open the window and append every
                                             input to <path> as replay lines
       stavro-graphics-demo --replay-check   replay the bundled ink fixtures
                                             headless and compare (exit 1 on
                                             any difference)
       stavro-graphics-demo --motion-check   run the M2 animation checks headless
                                             on a controlled clock, print the
                                             report (exit 1 on any failure)
       stavro-graphics-demo --viewport-check run the M3 viewport checks headless
                                             on a controlled clock, print the
                                             report (exit 1 on any failure)
       stavro-graphics-demo --paths-check [dir]
                                             run the M4 vector path checks headless
                                             (joins, holes, nested restore, scaling,
                                             M0 glyphs, reference capture), print
                                             the report (exit 1 on any failure);
                                             with a dir, also save this machine's
                                             m4-gallery.png and paths-check.json
                                             there for cross-target comparison
       stavro-graphics-demo --paths-png <path>
                                             write the gallery reference capture
                                             (developer tool)
       stavro-graphics-demo --images-check [dir]
                                             run the M5 image and offscreen checks
                                             headless (cached equals direct, moving
                                             without layout, edits, zoom, layers,
                                             idle, reference capture), print the
                                             report (exit 1 on any failure); with a
                                             dir, also save m5-board.png and
                                             images-check.json there
       stavro-graphics-demo --images-png <path>
                                             write the board reference capture
                                             (developer tool)
       stavro-graphics-demo --nested-check [dir]
                                             run the M6 nested view checks headless
                                             (parent move and clip, routing at
                                             overlaps, focus, captured drags and
                                             Cancel, per-child cache reuse, cached
                                             equals direct, idle, reference
                                             capture), print the report (exit 1 on
                                             any failure); with a dir, also save
                                             m6-desk.png and nested-check.json
       stavro-graphics-demo --nested-png <path>
                                             write the desk reference capture
                                             (developer tool)
       stavro-graphics-demo --curl-check [dir]
                                             run the M7 page curl checks headless
                                             (grabbed point follows, pause,
                                             reversal, complete/cancel table,
                                             re-grab, front/back, page order,
                                             shadows, ink at 1/1.25/2, cache
                                             reuse, idle, reference capture),
                                             print the report (exit 1 on any
                                             failure); with a dir, also save the
                                             m7-curl*.png captures and
                                             curl-check.json
       stavro-graphics-demo --curl-png <path>
                                             write the curl reference capture
                                             (developer tool)
       stavro-graphics-demo --text-check [dir]
                                             run the M8 rich text checks headless
                                             (caret round trip at 100/125/161%,
                                             affinity, movement, drag and
                                             Shift+click selection, graphemes,
                                             ligature, zoom x device 1/1.25/2,
                                             editing and undo, chords, idle,
                                             reference capture), print the
                                             report (exit 1 on any failure);
                                             with a dir, also save the
                                             m8-text*.png captures,
                                             m8-geometry.json and
                                             text-check.json
       stavro-graphics-demo --text-png <path>
                                             write the text reference capture
                                             (developer tool)
       stavro-graphics-demo --print-check [dir]
                                             run the M9 printing checks headless
                                             (the annotated page to PDF, PNG at
                                             72/144/300 dpi and the screen
                                             preview: same drawing, PDF reopen,
                                             page size, fonts, raster regions,
                                             100 mm rule, preview vs PNG pixels,
                                             Ctrl/Cmd+P preview flow, idle,
                                             reference capture), print the
                                             report (exit 1 on any failure);
                                             with a dir, also save the m9-*.pdf,
                                             m9-*.png, ops texts and
                                             print-check.json
       stavro-graphics-demo --print-png <path> <letter|a4> <dpi>
                                             write the page as a PNG at <dpi>
                                             (developer tool; the reference
                                             capture is letter 72)
       stavro-graphics-demo --perf-check [dir]
                                             run the M10 performance suite in a
                                             window (the 100-page document:
                                             scroll, zoom, annotate, resize, turn
                                             pages, sparks, three runs, resource
                                             loss and recovery, idle), judge it
                                             against docs/M10-BUDGETS.md and print
                                             the report (exit 1 on a miss; on
                                             Windows the system's own memory peak
                                             is judged too); with
                                             a dir, also save m10-perf-<os>.json;
                                             on the CPU, or on the GPU with
                                             --renderer=gpu (m10-perf-<os>-gpu.json)
       stavro-graphics-demo --device-check [dir]
                                             the benchmark for a named machine
                                             (docs/DEVICE-RESULTS.md): --perf-check
                                             and --shell-smoke on the GPU and the
                                             CPU, one after the other, then what
                                             the machine is and a results table;
                                             reports go to dir (default
                                             stavro-device-check)
       stavro-graphics-demo --integration-check [dir]
                                             run the M11 embedding checks headless
                                             (the ChartArea every native host
                                             embeds: M0 parity, commands, focus
                                             routing, accessibility, display
                                             change, gestures, 5 + 50 create and
                                             dispose cycles, idle), judge them
                                             against docs/M11-BUDGETS.md and print
                                             the report (exit 1 on a miss); with
                                             a dir, also save
                                             m11-integration-<os>.json
       stavro-graphics-demo --regression-check [dir]
                                             run every headless suite in-process
                                             (replay, motion, viewport, paths,
                                             images, nested, curl, text, print,
                                             integration) and print a pass/fail
                                             table (exit 1 on a failure); with a
                                             dir, also save regression-<os>.json
                                             and regression-<os>.md
       stavro-graphics-demo --replay <file>  replay a file headless, print ink
       stavro-graphics-demo --replay-bless <dir>
                                             rewrite <dir>/*.ink.json from
                                             <dir>/*.txt (developer tool)

  --export-pdf <path>  render the fixture chart to a Letter PDF (100% above,
                       125% with a selected word below). No display or GPU.
                       Prints the two sample regions as JSON on success.

The window is a winit host drawn by Skia: on the GPU over OpenGL (glutin) on
Windows and Linux, else on the CPU through softbuffer (macOS, --renderer=cpu,
or when the GPU cannot start; --renderer=gpu fails instead). Click a word
to select it (200 ms fade), press Z to toggle 100% / 125%, G to ease to the
M4 path gallery below the page, J to the M5 image board below it (Y slides
the cached page, W edits its annotation, U turns the page cache off and on)
and D to the M6 desk of nested views below that (F moves its page; a press
gives a pane focus and keys go there, Escape clears it).
M3 viewport:
Ctrl + wheel or a pinch zooms about the pointer, a wheel notch or an arrow key
scrolls, a trackpad or a drag pans and a released drag flings (a touch catches
it), + / - zoom about the centre, 0 eases back to 100%, I switches between
200 ms easing and immediate. The toolbar (or keys V P H E, 1-4 colours, [ ] width, S
smoothing, Ctrl+Z / Ctrl+Y) picks the ink tool; a pen always writes.
The M2 motion tile: M / N move it +100 / -100 (presses overlap), R reverses,
X cancels, T sends it home, B scale, O opacity, C colour, L eased or velocity
release; drag it with the Select tool, throw it, and catch it again. The macOS and iPad hosts are the native apps (see apple/README.md).";

fn main() -> ExitCode {
    #[cfg(feature = "window")]
    let launch = Launch::now();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(feature = "window")]
    let mut renderer = Renderer::default();
    if let Some(i) = args.iter().position(|a| a.starts_with("--renderer=")) {
        let arg = args.remove(i);
        #[cfg(feature = "window")]
        match Renderer::parse(&arg["--renderer=".len()..]) {
            Some(r) => renderer = r,
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
        #[cfg(not(feature = "window"))]
        {
            eprintln!("stavro-graphics-demo: {arg}: this build has no window");
            return ExitCode::from(2);
        }
    }
    match args.as_slice() {
        [flag, path] if flag == "--export-pdf" => match export_pdf(std::path::Path::new(path)) {
            Ok(sheet) => {
                println!("{}", sheet.summary_json(path));
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("stavro-graphics-demo: export failed: {e}");
                ExitCode::FAILURE
            }
        },
        [flag] if flag == "--replay-check" => replay_check(),
        [flag] if flag == "--motion-check" => motion_check(),
        [flag] if flag == "--viewport-check" => viewport_check(),
        [flag] if flag == "--paths-check" => paths_check(None),
        [flag, dir] if flag == "--paths-check" => paths_check(Some(dir)),
        [flag, path] if flag == "--paths-png" => paths_png(path),
        [flag] if flag == "--images-check" => images_check(None),
        [flag, dir] if flag == "--images-check" => images_check(Some(dir)),
        [flag, path] if flag == "--images-png" => images_png(path),
        [flag] if flag == "--nested-check" => nested_check(None),
        [flag, dir] if flag == "--nested-check" => nested_check(Some(dir)),
        [flag, path] if flag == "--nested-png" => nested_png(path),
        [flag] if flag == "--curl-check" => curl_check(None),
        [flag, dir] if flag == "--curl-check" => curl_check(Some(dir)),
        [flag, path] if flag == "--curl-png" => curl_png(path),
        [flag] if flag == "--text-check" => text_check(None),
        [flag, dir] if flag == "--text-check" => text_check(Some(dir)),
        [flag, path] if flag == "--text-png" => text_png(path),
        [flag] if flag == "--print-check" => print_check(None),
        [flag, dir] if flag == "--print-check" => print_check(Some(dir)),
        [flag, path, paper, dpi] if flag == "--print-png" => print_png(path, paper, dpi),
        [flag] if flag == "--integration-check" => {
            stavro_graphics_demo::integration_check::main(None, &mut memory_bytes)
        }
        [flag, dir] if flag == "--integration-check" => {
            stavro_graphics_demo::integration_check::main(Some(dir.as_ref()), &mut memory_bytes)
        }
        [flag] if flag == "--regression-check" => {
            stavro_graphics_demo::regression_check::main(None, &mut memory_bytes)
        }
        [flag, dir] if flag == "--regression-check" => {
            stavro_graphics_demo::regression_check::main(Some(dir.as_ref()), &mut memory_bytes)
        }
        [flag, path] if flag == "--replay" => replay_file(path),
        [flag, dir] if flag == "--replay-bless" => replay_bless(dir),
        // M11: on Windows the default window is the native shell (menus,
        // UI Automation, several windows); elsewhere the M0-M10 window.
        #[cfg(all(feature = "window", windows))]
        [] => shell_exit(None, renderer, launch),
        #[cfg(all(feature = "window", not(windows)))]
        [] => window_exit(false, None, renderer),
        #[cfg(feature = "window")]
        [flag] if flag == "--shell" => shell_exit(None, renderer, launch),
        #[cfg(feature = "window")]
        [flag] if flag == "--shell-smoke" => shell_exit(Some(None), renderer, launch),
        #[cfg(feature = "window")]
        [flag, dir] if flag == "--shell-smoke" => {
            shell_exit(Some(Some(dir.into())), renderer, launch)
        }
        #[cfg(feature = "window")]
        [flag] if flag == "--perf-check" => perf_check(None, renderer),
        #[cfg(feature = "window")]
        [flag, dir] if flag == "--perf-check" => perf_check(Some(dir), renderer),
        #[cfg(feature = "window")]
        [flag] if flag == "--device-check" => stavro_graphics_demo::device_check::main(None),
        #[cfg(feature = "window")]
        [flag, dir] if flag == "--device-check" => {
            stavro_graphics_demo::device_check::main(Some(dir.as_ref()))
        }
        #[cfg(feature = "window")]
        [flag] if flag == "--smoke" => window_exit(true, None, renderer),
        #[cfg(feature = "window")]
        [flag, path] if flag == "--record" => window_exit(false, Some(path.into()), renderer),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn print_check(dir: Option<&str>) -> ExitCode {
    use stavro_graphics_demo::{export::write_file, print_check};
    let run = || -> Result<String, String> {
        let book = book()?;
        let dir = dir.map(std::path::Path::new);
        let ex = print_check::exports(&book)?;
        // The exports are saved first so a failing check still leaves them.
        if let Some(dir) = dir {
            for (name, bytes) in &ex.files {
                write_file(&dir.join(name), bytes)?;
            }
        }
        let report = print_check::run(&book, &ex)?.to_string();
        if let Some(dir) = dir {
            write_file(
                &dir.join("print-check.json"),
                format!("{report}\n").as_bytes(),
            )?;
        }
        Ok(report)
    };
    match run() {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: print check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn print_png(path: &str, paper: &str, dpi: &str) -> ExitCode {
    use stavro_graphics_demo::page::Paper;
    let Some(paper) = Paper::parse(paper) else {
        eprintln!("stavro-graphics-demo: paper is letter or a4");
        return ExitCode::from(2);
    };
    let Ok(dpi) = dpi.parse::<f64>() else {
        eprintln!("stavro-graphics-demo: bad dpi");
        return ExitCode::from(2);
    };
    match book().and_then(|b| stavro_graphics_demo::print_check::write_one(path, paper, dpi, &b)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

/// This process's memory in bytes for the M11 growth row: the physical
/// footprint on macOS (departure 13, read with vmmap), the resident set
/// elsewhere. `None` (the row fails) without the window feature's reader.
fn memory_bytes() -> Option<u64> {
    if cfg!(target_os = "macos") {
        let mb = stavro_graphics_demo::perf_check::vm_summary()?["phys_footprint_mb"].as_f64()?;
        return Some((mb * 1_048_576.) as u64);
    }
    resident_bytes()
}

#[cfg(feature = "window")]
fn resident_bytes() -> Option<u64> {
    memory_stats::memory_stats().map(|m| m.physical_mem as u64)
}

#[cfg(not(feature = "window"))]
fn resident_bytes() -> Option<u64> {
    None
}

fn book() -> Result<stavro_graphics_skia::FontBook, String> {
    stavro_graphics_skia::fonts::bundled::book().map_err(|e| format!("bundled fonts: {e}"))
}

fn replay_check() -> ExitCode {
    match book().and_then(|b| replay::check_fixtures(&b)) {
        Ok(lines) => {
            for l in lines {
                println!("{l}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn motion_check() -> ExitCode {
    match book().and_then(|b| stavro_graphics_demo::motion_check::run(&b)) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: motion check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn viewport_check() -> ExitCode {
    match book().and_then(|b| stavro_graphics_demo::viewport_check::run(&b)) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: viewport check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn paths_check(dir: Option<&str>) -> ExitCode {
    use stavro_graphics_demo::{export::write_file, paths_check};
    let run = || -> Result<String, String> {
        let book = book()?;
        let dir = dir.map(std::path::Path::new);
        // The capture is saved first so a failing check still leaves it.
        if let Some(dir) = dir {
            write_file(
                &dir.join("m4-gallery.png"),
                &paths_check::gallery_png(&book)?,
            )?;
        }
        let report = paths_check::run(&book)?.to_string();
        if let Some(dir) = dir {
            write_file(
                &dir.join("paths-check.json"),
                format!("{report}\n").as_bytes(),
            )?;
        }
        Ok(report)
    };
    match run() {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: paths check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn images_check(dir: Option<&str>) -> ExitCode {
    use stavro_graphics_demo::{export::write_file, images_check};
    let run = || -> Result<String, String> {
        let book = book()?;
        let dir = dir.map(std::path::Path::new);
        // The capture is saved first so a failing check still leaves it.
        if let Some(dir) = dir {
            write_file(&dir.join("m5-board.png"), &images_check::board_png(&book)?)?;
        }
        let report = images_check::run(&book)?.to_string();
        if let Some(dir) = dir {
            write_file(
                &dir.join("images-check.json"),
                format!("{report}\n").as_bytes(),
            )?;
        }
        Ok(report)
    };
    match run() {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: images check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn nested_check(dir: Option<&str>) -> ExitCode {
    use stavro_graphics_demo::{export::write_file, nested_check};
    let run = || -> Result<String, String> {
        let book = book()?;
        let dir = dir.map(std::path::Path::new);
        // The capture is saved first so a failing check still leaves it.
        if let Some(dir) = dir {
            write_file(&dir.join("m6-desk.png"), &nested_check::desk_png(&book)?)?;
        }
        let report = nested_check::run(&book)?.to_string();
        if let Some(dir) = dir {
            write_file(
                &dir.join("nested-check.json"),
                format!("{report}\n").as_bytes(),
            )?;
        }
        Ok(report)
    };
    match run() {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: nested check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn curl_check(dir: Option<&str>) -> ExitCode {
    use stavro_graphics_demo::{curl_check, export::write_file};
    let run = || -> Result<String, String> {
        let book = book()?;
        let dir = dir.map(std::path::Path::new);
        // The captures are saved first so a failing check still leaves them.
        if let Some(dir) = dir {
            for (name, png) in curl_check::captures(&book)? {
                write_file(&dir.join(name), &png)?;
            }
        }
        let report = curl_check::run(&book)?.to_string();
        if let Some(dir) = dir {
            write_file(
                &dir.join("curl-check.json"),
                format!("{report}\n").as_bytes(),
            )?;
        }
        Ok(report)
    };
    match run() {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: curl check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn curl_png(path: &str) -> ExitCode {
    let run = || -> Result<(), String> {
        let png = stavro_graphics_demo::curl_check::curl_png(&book()?)?;
        stavro_graphics_demo::export::write_file(std::path::Path::new(path), &png)
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn text_check(dir: Option<&str>) -> ExitCode {
    use stavro_graphics_demo::{export::write_file, text_check};
    let run = || -> Result<String, String> {
        let book = book()?;
        let dir = dir.map(std::path::Path::new);
        // The captures are saved first so a failing check still leaves them.
        if let Some(dir) = dir {
            for (name, bytes) in text_check::captures(&book)? {
                write_file(&dir.join(name), &bytes)?;
            }
            // The full paragraph geometry, compared exactly across targets.
            let geometry = text_check::geometry_text(&book)?;
            write_file(&dir.join("m8-geometry.json"), geometry.as_bytes())?;
        }
        let report = text_check::run(&book)?.to_string();
        if let Some(dir) = dir {
            write_file(
                &dir.join("text-check.json"),
                format!("{report}\n").as_bytes(),
            )?;
        }
        Ok(report)
    };
    match run() {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: text check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn text_png(path: &str) -> ExitCode {
    let run = || -> Result<(), String> {
        let png = stavro_graphics_demo::text_check::text_png(&book()?)?;
        stavro_graphics_demo::export::write_file(std::path::Path::new(path), &png)
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn nested_png(path: &str) -> ExitCode {
    let run = || -> Result<(), String> {
        let png = stavro_graphics_demo::nested_check::desk_png(&book()?)?;
        stavro_graphics_demo::export::write_file(std::path::Path::new(path), &png)
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn images_png(path: &str) -> ExitCode {
    let run = || -> Result<(), String> {
        let png = stavro_graphics_demo::images_check::board_png(&book()?)?;
        stavro_graphics_demo::export::write_file(std::path::Path::new(path), &png)
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn paths_png(path: &str) -> ExitCode {
    let run = || -> Result<(), String> {
        let png = stavro_graphics_demo::paths_check::gallery_png(&book()?)?;
        stavro_graphics_demo::export::write_file(std::path::Path::new(path), &png)
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn replay_summary(path: &std::path::Path) -> Result<serde_json::Value, String> {
    let script = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let book = book()?;
    let mut r = replay::Replayer::new(&book)?;
    r.run(&script)?;
    Ok(replay::ink_summary(&r.chart))
}

fn replay_file(path: &str) -> ExitCode {
    match replay_summary(std::path::Path::new(path)) {
        Ok(v) => {
            println!("{v}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn replay_bless(dir: &str) -> ExitCode {
    let run = || -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .map_err(|e| format!("{dir}: {e}"))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "txt"))
            .collect();
        entries.sort();
        for p in entries {
            let v = replay_summary(&p)?;
            let out = p.with_extension("ink.json");
            let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
            std::fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("{}", out.display());
        }
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "window")]
fn shell_exit(
    smoke: Option<Option<std::path::PathBuf>>,
    renderer: Renderer,
    launch: Launch,
) -> ExitCode {
    match shell::run(smoke, renderer, launch) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "window")]
fn window_exit(smoke: bool, record: Option<std::path::PathBuf>, renderer: Renderer) -> ExitCode {
    match stavro_graphics_demo::window::run_with(smoke, record, renderer) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "window")]
fn perf_check(dir: Option<&str>, renderer: Renderer) -> ExitCode {
    let report = match stavro_graphics_demo::perf_window::run(renderer) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("stavro-graphics-demo: perf check failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    let text = serde_json::to_string_pretty(&report).unwrap_or_default();
    if let Some(dir) = dir {
        // The CPU path is the budgeted CI row and the default; the GPU's
        // report has a name of its own so that neither replaces the other.
        let gpu = if renderer == Renderer::Gpu {
            "-gpu"
        } else {
            ""
        };
        let name = format!("m10-perf-{}{gpu}.json", std::env::consts::OS);
        let path = std::path::Path::new(dir).join(name);
        if let Err(e) =
            stavro_graphics_demo::export::write_file(&path, format!("{text}\n").as_bytes())
        {
            eprintln!("stavro-graphics-demo: {e}");
            return ExitCode::FAILURE;
        }
    }
    println!("{text}");
    for line in stavro_graphics_demo::gpu_targets::lines(&report) {
        eprintln!("target: {line}");
    }
    if report["pass"] == true {
        ExitCode::SUCCESS
    } else {
        eprintln!("stavro-graphics-demo: perf check: a budget or check failed");
        ExitCode::FAILURE
    }
}
