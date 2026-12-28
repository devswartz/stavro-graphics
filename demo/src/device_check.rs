//! `--device-check [dir]`: the benchmark for a named machine. One command
//! runs the M10 performance suite and the M11 shell run on the GPU renderer
//! (where this build has one) and on the CPU renderer, and prints what the
//! machine is (OS, CPU, memory, graphics adapters) with the results.
//!
//! Every suite is a run of this same executable, one after the other: the
//! memory budgets are per process, and a process has one event loop. The
//! budgets are the suites' own (`docs/M10-BUDGETS.md`,
//! `docs/M11-BUDGETS.md`). `docs/DEVICE-RESULTS.md` has the instructions
//! and the table the last printed lines go into.
//!
//! The identity names hardware and OS versions only: no host, user or
//! network name, serial number or path.

use crate::gpu_targets;
use crate::os_peak;
use crate::perf_window::GPU_UNAVAILABLE;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// Whether this build draws its windows on the GPU on this OS.
const HAS_GPU_RENDERER: bool = cfg!(any(windows, target_os = "linux"));

struct Suite {
    name: &'static str,
    renderer: &'static str,
    args: &'static [&'static str],
    /// The report's file under the suite's own directory.
    report: fn() -> String,
    summary: fn(&Value) -> Value,
}

const SUITES: [Suite; 4] = [
    Suite {
        name: "m10-perf",
        renderer: "gpu",
        args: &["--renderer=gpu", "--perf-check"],
        report: || format!("m10-perf-{}-gpu.json", std::env::consts::OS),
        summary: m10,
    },
    Suite {
        name: "m11-shell",
        renderer: "gpu",
        args: &["--renderer=gpu", "--shell-smoke"],
        report: shell_report,
        summary: m11,
    },
    Suite {
        name: "m10-perf",
        renderer: "cpu",
        args: &["--perf-check"],
        report: || format!("m10-perf-{}.json", std::env::consts::OS),
        summary: m10,
    },
    Suite {
        name: "m11-shell",
        renderer: "cpu",
        args: &["--renderer=cpu", "--shell-smoke"],
        report: shell_report,
        summary: m11,
    },
];

/// The file `--shell-smoke` writes (`demo/src/shell/smoke.rs`).
fn shell_report() -> String {
    if cfg!(windows) {
        "m11-windows.json".into()
    } else {
        format!("m11-winit-{}.json", std::env::consts::OS)
    }
}

/// The figures of an M10 report that the results table has columns for.
fn m10(r: &Value) -> Value {
    let f = &r["frame_ms"];
    let l = &r["latency_ms"];
    let m = &r["memory"];
    let empty = Vec::new();
    // What a check that missed measured, and what it had to be.
    let missed = r["checks"].as_array().unwrap_or(&empty).iter();
    let missed = missed.filter(|c| c["pass"] != true).map(|c| {
        let (got, max) = match c["check"].as_str() {
            Some("growth") => (&c["measured"]["growth_mb"], &c["budget"]["growth_mb_max"]),
            _ => (&c["measured"], &c["budget"]),
        };
        json!(format!(
            "{} {} (budget {})",
            cell(&c["check"]),
            cell(got),
            cell(max)
        ))
    });
    let errors = r["failures"].as_array().unwrap_or(&empty).iter().cloned();
    let failures: Vec<Value> = missed.chain(errors).collect();
    json!({
        "frame_ms": [f["median"], f["p95"], f["p99"]],
        "latency_ms": [l["first"]["p95"], l["steady"]["median"]],
        "peak_process_mb": m["peak_process_mb"],
        "peak_os_mb": m[os_peak::KEY]["mb"],
        "peak_gpu_mb": m["peak_gpu_mb"],
        "device_scale": r["device_scale"],
        "failures": failures,
        gpu_targets::KEY: r[gpu_targets::KEY],
    })
}

/// The same of an M11 shell report.
fn m11(r: &Value) -> Value {
    let empty = Vec::new();
    let checks = r["checks"].as_array().unwrap_or(&empty);
    let detail = |name: &str| {
        checks
            .iter()
            .find(|c| c["name"] == name)
            .map_or(Value::Null, |c| c["detail"].clone())
    };
    let latency = detail("input latency first / steady");
    json!({
        "frame_ms": detail("frame time median / p95 / p99")["ms"],
        "latency_ms": [latency["first_ms"], latency["steady_median_ms"]],
        "create_cold_ms": detail("lifecycle: create to first frame, cold")["ms"],
        "create_warm_ms": detail("lifecycle: create to first frame, warm median / p95")["ms"],
        "dispose_ms": detail("lifecycle: dispose median / p95")["ms"],
        "growth_mb": detail("lifecycle: memory growth over the measured cycles")["mb"],
        "gpu": r["gpu"],
        "launch": r["launch"],
        "failures": checks.iter().filter(|c| c["pass"] != true).map(|c| c["name"].clone()).collect::<Vec<_>>(),
    })
}

/// Run one suite in its own process and read its report.
fn run_suite(s: &Suite, dir: &Path) -> Value {
    let base = json!({"suite": s.name, "renderer": s.renderer});
    let with = |status: &str, more: Value| {
        let mut v = base.clone();
        v["status"] = status.into();
        for (k, x) in more.as_object().into_iter().flatten() {
            v[k] = x.clone();
        }
        v
    };
    if s.renderer == "gpu" && !HAS_GPU_RENDERER {
        let why = format!("no GPU renderer on {} in this build", std::env::consts::OS);
        return with("not built", json!({"why": why}));
    }
    let out = dir.join(format!("{}-{}", s.name, s.renderer));
    let path = out.join((s.report)());
    // A report of an earlier run must not stand in for this one.
    if let Err(e) = std::fs::remove_file(&path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return with("error", json!({"why": format!("old report: {e}")}));
        }
    }
    let run = std::env::current_exe().and_then(|exe| {
        Command::new(exe)
            .args(s.args)
            .arg(&out)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
    });
    let run = match run {
        Ok(o) => o,
        Err(e) => return with("error", json!({"why": e.to_string()})),
    };
    let stderr = String::from_utf8_lossy(&run.stderr);
    let report = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    match report {
        Some(r) => {
            // Both must agree; a crash after the report is not a pass.
            let pass = r["pass"] == true && run.status.success();
            let mut v = with(if pass { "pass" } else { "fail" }, (s.summary)(&r));
            if !run.status.success() {
                v["exit"] = run.status.code().into();
            }
            v
        }
        None => {
            let gone = stderr
                .lines()
                .find(|l| l.contains(GPU_UNAVAILABLE.trim_end()));
            let last = stderr.lines().rev().find(|l| !l.trim().is_empty());
            let status = if gone.is_some() {
                "unavailable"
            } else {
                "error"
            };
            with(
                status,
                json!({"why": gone.or(last).unwrap_or("no report and no message"), "exit": run.status.code()}),
            )
        }
    }
}

fn command(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// `KEY=value` (quoted or not) of an os-release file.
fn os_release(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        .map(|v| v.trim_matches('"').to_owned())
}

/// The adapters in `lspci` output: what follows the class name.
fn lspci_gpus(text: &str) -> Vec<String> {
    [
        "VGA compatible controller: ",
        "3D controller: ",
        "Display controller: ",
    ]
    .iter()
    .flat_map(|class| {
        text.lines()
            .filter_map(move |l| Some(l.split_once(class)?.1.to_owned()))
    })
    .collect()
}

/// `Chipset Model: X` lines of macOS's `system_profiler SPDisplaysDataType`.
fn profiler_gpus(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("Chipset Model: "))
        .map(str::to_owned)
        .collect()
}

/// The renderer Mesa or the vendor's driver names (`glxinfo -B`).
fn glxinfo_renderer(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("OpenGL renderer string: "))
        .map(str::to_owned)
}

/// Whether a renderer name is a software implementation.
fn software(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "llvmpipe",
        "softpipe",
        "swiftshader",
        "software rasterizer",
        "microsoft basic render",
        "swrast",
    ]
    .iter()
    .any(|s| n.contains(s))
}

/// What this machine is. A fact that cannot be read is null, never guessed.
pub fn identity() -> Value {
    let mut v = crate::perf_check::machine();
    let powershell = |cmd: &str| command("powershell", &["-NoProfile", "-Command", cmd]);
    let lines = |s: String| -> Vec<String> {
        s.lines()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect()
    };
    let (version, gpus, renderer) = match std::env::consts::OS {
        "linux" => (
            std::fs::read_to_string("/etc/os-release")
                .ok()
                .and_then(|t| os_release(&t, "PRETTY_NAME")),
            command("lspci", &[]).map(|t| lspci_gpus(&t)),
            command("glxinfo", &["-B"]).and_then(|t| glxinfo_renderer(&t)),
        ),
        "macos" => (
            command("sw_vers", &["-productVersion"]).map(|v| format!("macOS {v}")),
            command("system_profiler", &["SPDisplaysDataType"]).map(|t| profiler_gpus(&t)),
            None,
        ),
        "windows" => (
            powershell("$o = Get-CimInstance Win32_OperatingSystem; \"$($o.Caption) $($o.Version)\""),
            powershell("Get-CimInstance Win32_VideoController | ForEach-Object { \"$($_.Name) (driver $($_.DriverVersion))\" }").map(lines),
            None,
        ),
        _ => (None, None, None),
    };
    if std::env::consts::OS == "macos" {
        v["model"] = json!(command("sysctl", &["-n", "hw.model"]));
    }
    v["os_version"] = json!(version);
    v["gpus"] = json!(gpus);
    // What GL reports, where a tool can say so without this program making
    // unsafe GL calls of its own (only `glxinfo`, if it is installed).
    v["gl_renderer"] = json!(renderer);
    v["gl_renderer_is_software"] = json!(renderer.as_deref().map(software));
    v
}

fn cell(v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::Number(n) => n.as_f64().map_or(n.to_string(), |f| format!("{f:.2}")),
        Value::Array(a) => a.iter().map(cell).collect::<Vec<_>>().join(" / "),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The rows for `docs/DEVICE-RESULTS.md`.
fn rows(suites: &[Value]) -> String {
    let mut s = String::from(
        "| Suite | Renderer | Frame ms (median / p95 / p99) | Latency ms (first p95 / steady median) | Peak MB (samples / system's own / GPU) | Create ms (cold / warm median / warm p95) | Result |\n| --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for r in suites {
        let create = match &r["create_warm_ms"] {
            Value::Null => "—".into(),
            warm => format!("{} / {}", cell(&r["create_cold_ms"]), cell(warm)),
        };
        let peak = match (&r["peak_process_mb"], &r["peak_gpu_mb"]) {
            (Value::Null, _) => "—".into(),
            (p, g) => format!("{} / {} / {}", cell(p), cell(&r["peak_os_mb"]), cell(g)),
        };
        let mut result = cell(&r["status"]);
        for key in ["why", "failures"] {
            match &r[key] {
                Value::Array(a) if a.is_empty() => {}
                Value::Null => {}
                Value::Array(a) => {
                    let list: Vec<String> = a.iter().map(cell).collect();
                    result += &format!(": {}", list.join("; "));
                }
                v => result += &format!(": {}", cell(v)),
            }
        }
        s += &format!(
            "| {} | {} | {} | {} | {peak} | {create} | {} |\n",
            cell(&r["suite"]),
            cell(&r["renderer"]),
            cell(&r["frame_ms"]),
            cell(&r["latency_ms"]),
            result.replace(['|', '\n'], " "),
        );
    }
    s
}

/// Whether the run as a whole passed: every suite this build can run did. A
/// missing GPU is not a pass: the GPU rows are what the run is for.
fn passed(suites: &[Value]) -> bool {
    suites
        .iter()
        .all(|s| s["status"] == "pass" || s["status"] == "not built")
        && suites.iter().any(|s| s["status"] == "pass")
}

/// Run every device-check suite this build has and report the results, writing
/// the run's files under `dir` (`stavro-device-check` when `None`). Success only
/// when at least one suite passed and every other one passed or was not built.
pub fn main(dir: Option<&Path>) -> ExitCode {
    let dir = dir.map_or_else(|| PathBuf::from("stavro-device-check"), Path::to_path_buf);
    let identity = identity();
    eprintln!("Leave the windows alone until the table appears (a few minutes).");
    let suites: Vec<Value> = SUITES
        .iter()
        .map(|s| {
            eprintln!("{} on the {} ...", s.name, s.renderer.to_uppercase());
            let r = run_suite(s, &dir);
            eprintln!("  {}", cell(&r["status"]));
            r
        })
        .collect();
    let pass = passed(&suites);
    let report = json!({
        "check": "device-check",
        "app": "stavro-graphics-demo",
        "version": env!("CARGO_PKG_VERSION"),
        "identity": identity,
        "suites": suites,
        "pass": pass,
    });
    let text = serde_json::to_string_pretty(&report).unwrap_or_default();
    let path = dir.join(format!("device-check-{}.json", std::env::consts::OS));
    if let Err(e) = crate::export::write_file(&path, format!("{text}\n").as_bytes()) {
        eprintln!("stavro-graphics-demo: {e}");
        return ExitCode::FAILURE;
    }
    println!("{text}\n\n{}", rows(&suites));
    for line in suites.iter().flat_map(gpu_targets::lines) {
        println!("Target: {line}");
    }
    if report["identity"]["gl_renderer_is_software"] == true {
        println!(
            "Note: OpenGL runs in software here, so the GPU rows do not describe a graphics card."
        );
    }
    println!("Saved in {}", path.display());
    if pass {
        ExitCode::SUCCESS
    } else {
        eprintln!("stavro-graphics-demo: device check: something did not pass (see the table)");
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_output_is_read_as_adapters_and_versions() {
        let pci = "00:02.0 VGA compatible controller: Intel Corporation Iris Xe (rev 0c)\n\
                   00:1f.3 Audio device: Intel Corporation HDA\n\
                   01:00.0 3D controller: NVIDIA Corporation T1000 (rev a1)\n";
        assert_eq!(
            lspci_gpus(pci),
            [
                "Intel Corporation Iris Xe (rev 0c)",
                "NVIDIA Corporation T1000 (rev a1)"
            ]
        );
        let mac = "Graphics/Displays:\n\n    Apple M2:\n\n      Chipset Model: Apple M2\n      Type: GPU\n";
        assert_eq!(profiler_gpus(mac), ["Apple M2"]);
        let rel = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n";
        assert_eq!(
            os_release(rel, "PRETTY_NAME").as_deref(),
            Some("Ubuntu 24.04.1 LTS")
        );
        assert_eq!(os_release(rel, "ID").as_deref(), Some("ubuntu"));
        let glx = "name of display: :0\nOpenGL renderer string: llvmpipe (LLVM 19.1.7, 256 bits)\n";
        let name = glxinfo_renderer(glx).expect("renderer");
        assert!(software(&name));
        assert!(!software("Mesa Intel(R) Iris(R) Xe Graphics (TGL GT2)"));
    }

    #[test]
    fn a_missing_gpu_is_visible_and_not_a_pass() {
        let pass = json!({"suite": "m10-perf", "renderer": "cpu", "status": "pass", "frame_ms": [1., 2., 3.], "failures": []});
        let gone = json!({"suite": "m10-perf", "renderer": "gpu", "status": "unavailable", "why": "GPU unavailable: no GL"});
        let none = json!({"suite": "m10-perf", "renderer": "gpu", "status": "not built", "why": "no GPU renderer"});
        assert!(passed(&[pass.clone(), none.clone()]));
        assert!(!passed(&[pass.clone(), gone.clone()]));
        assert!(!passed(&[none]));
        let table = rows(&[pass, gone]);
        assert!(table.contains("| 1.00 / 2.00 / 3.00 |"), "{table}");
        assert!(
            table.contains("unavailable: GPU unavailable: no GL"),
            "{table}"
        );
    }

    #[test]
    fn a_missed_budget_says_what_was_measured() {
        let r = m10(&json!({
            "latency_ms": {"first": {"median": 4., "p95": 18.}, "steady": {"median": 1.5, "p95": 9.}},
            "checks": [
                {"check": "peak_rss", "pass": false, "measured": 441.5, "budget": 192.},
                {"check": "growth", "pass": false, "measured": {"growth_mb": 66.}, "budget": {"growth_mb_max": 8.}},
                {"check": "idle", "pass": true, "measured": 0, "budget": 0},
            ],
            "failures": [],
        }));
        assert_eq!(r["latency_ms"], json!([18., 1.5]));
        // A CPU report has no targets.
        assert!(gpu_targets::lines(&r).is_empty());
        assert_eq!(
            r["failures"],
            json!([
                "peak_rss 441.50 (budget 192.00)",
                "growth 66.00 (budget 8.00)"
            ])
        );
    }

    #[test]
    fn the_systems_peak_is_shown_and_its_miss_is_listed() {
        let mut r = m10(&json!({
            "memory": {"peak_process_mb": 187.02, "peak_os": {"mb": 193.04}},
            "checks": [
                {"check": "peak_rss", "pass": true, "measured": 187.02, "budget": 192.},
                {"check": os_peak::CHECK, "pass": false, "measured": 193.04, "budget": 192.},
            ],
            "failures": [],
        }));
        r["status"] = "fail".into();
        let table = rows(&[r]);
        assert!(table.contains("| 187.02 / 193.04 / — |"), "{table}");
        assert!(
            table.contains("fail: peak_rss_os 193.04 (budget 192.00)"),
            "{table}"
        );
        // One that could not be read is a dash, with the reason.
        let mut r = m10(&json!({
            "memory": {"peak_process_mb": 140., "peak_os": {"mb": null}},
            "checks": [{"check": os_peak::CHECK, "pass": false, "measured": null, "budget": 192.}],
            "failures": ["peak_rss_os: the system's peak could not be read: no answer"],
        }));
        r["status"] = "fail".into();
        let table = rows(&[r]);
        assert!(table.contains("| 140.00 / — / — |"), "{table}");
        assert!(table.contains("could not be read: no answer"), "{table}");
    }

    #[test]
    fn a_missed_target_is_kept_and_is_not_a_failure() {
        let mut report = json!({"checks": [], "failures": []});
        let mut peaks = gpu_targets::Peaks::default();
        peaks.sample(Some(200 << 20), Some(1 << 20));
        gpu_targets::attach(&mut report, peaks);
        let mut r = m10(&report);
        assert_eq!(r["failures"], json!([]));
        assert!(gpu_targets::lines(&r)[0].contains(": not met (judged by the peak_rss check)"));
        r["status"] = "pass".into();
        assert!(passed(&[r]));
    }

    #[test]
    fn the_identity_names_no_host_or_user() {
        let text = identity().to_string();
        for key in ["HOSTNAME", "COMPUTERNAME"] {
            if let Ok(v) = std::env::var(key) {
                assert!(
                    v.is_empty() || !text.contains(&v),
                    "{key} is in the identity"
                );
            }
        }
        assert!(identity()["logical_cores"].as_u64() > Some(0));
    }
}
