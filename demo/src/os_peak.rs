//! The highest memory of this process as the **operating system** counted it,
//! for the M10 performance suite (`docs/M10-BUDGETS.md`, "The system's own
//! peak"). The suite's `peak_rss` judges the largest of its samples, and a peak
//! between two samples is not in them. The system's counter misses none.
//!
//! - **Windows**: the peak working set. The check [`CHECK`] judges it against
//!   the same limit as `peak_rss`, beside that check and never instead of it.
//! - **Linux**: `VmHWM` of `/proc/self/status`, reported and not judged.
//! - **macOS**: no figure. `getrusage` and `task_info` have one, but only
//!   through `unsafe` calls.
//!
//! It is read once, after the suite has ended and its window is gone, so the
//! reading is in no frame, idle count, growth figure or sample. On Windows a
//! short PowerShell process reads it, which needs no `unsafe` code here. The
//! counter covers the whole life of the process, so also what the suite itself
//! allocates, such as its screenshot before the simulated loss.

use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The judged check's name.
pub const CHECK: &str = "peak_rss_os";
/// The figure's key in the report's `memory`.
pub const KEY: &str = "peak_os";
/// Whether this system's figure is judged.
const JUDGED: bool = cfg!(windows);
/// How long the process that reads the figure may take.
pub(crate) const PATIENCE: Duration = Duration::from_secs(60);

/// What this system's figure is.
fn source() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows' peak working set (PeakWorkingSet64)",
        "linux" => "VmHWM in /proc/self/status",
        _ => "none",
    }
}

/// The peak in bytes, or why there is none.
fn read() -> Result<u64, String> {
    match std::env::consts::OS {
        "windows" => {
            // The .NET class and not `Get-Process`: that is in a module, which
            // Windows PowerShell may not find when a newer one started us.
            let ask = format!(
                "$ErrorActionPreference = 'Stop'; [Diagnostics.Process]::GetProcessById({}).PeakWorkingSet64",
                std::process::id()
            );
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-NonInteractive", "-Command", &ask]);
            whole_bytes(&output(c, PATIENCE)?)
        }
        "linux" => std::fs::read_to_string("/proc/self/status")
            .map_err(|e| format!("/proc/self/status: {e}"))
            .and_then(|t| vm_hwm(&t)),
        os => Err(format!("{os} gives no such figure without unsafe code")),
    }
}

/// What a short process prints, or why it did not answer.
pub(crate) fn output(mut c: Command, patience: Duration) -> Result<String, String> {
    let name = c.get_program().to_string_lossy().into_owned();
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{name} did not start: {e}"))?;
    // It prints far less than a pipe holds, so it never waits for a reader.
    let end = Instant::now() + patience;
    while child
        .try_wait()
        .map_err(|e| format!("{name}: {e}"))?
        .is_none()
    {
        if Instant::now() >= end {
            // Already gone is as good as stopped.
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "{name} gave no answer in {} s",
                patience.as_secs_f32()
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{name}: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        let why = why.lines().map(str::trim).find(|l| !l.is_empty());
        return Err(format!(
            "{name} failed ({}): {}",
            out.status,
            why.unwrap_or("no message")
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A whole number of bytes and nothing else.
fn whole_bytes(text: &str) -> Result<u64, String> {
    let text = text.trim();
    text.parse()
        .map_err(|_| format!("not a number of bytes: {text:?}"))
}

/// The `VmHWM` line of `/proc/<pid>/status`; its kB are 1024 bytes.
fn vm_hwm(status: &str) -> Result<u64, String> {
    let line = status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .ok_or("no VmHWM line")?;
    line.trim()
        .strip_suffix("kB")
        .and_then(|n| n.trim().parse::<u64>().ok())
        .and_then(|kb| kb.checked_mul(1024))
        .ok_or_else(|| format!("VmHWM not understood: {line:?}"))
}

/// Read the system's figure and add it to a finished report of the suite; on
/// Windows also judge it. It can only make a report fail, never pass.
pub fn attach(report: &mut Value) {
    add(report, read(), JUDGED);
}

fn add(report: &mut Value, reading: Result<u64, String>, judged: bool) {
    // Without a target no budget applies to the run (docs/M10-BUDGETS.md).
    let judged = judged && !report["target"].is_null();
    // A process that uses no memory was not read.
    let reading = reading.and_then(|b| (b > 0).then_some(b).ok_or("it read 0 bytes".into()));
    let mb = reading.as_ref().ok().map(|b| *b as f64 / 1_048_576.);
    let shown = mb.map(|v| (v * 100.).round() / 100.);
    report["memory"][KEY] = json!({
        "mb": shown,
        "bytes": reading.as_ref().ok(),
        "source": source(),
        "judged": judged,
        "error": reading.as_ref().err(),
    });
    if !judged {
        return;
    }
    let limit = &report["budget"]["memory_mb"];
    let sampled = &report["memory"]["peak_process_mb"];
    // The samples' peak is rounded in the report, so both are compared so.
    let wrong = match (&reading, limit.as_f64(), sampled.as_f64()) {
        (Err(why), ..) => Some(format!("the system's peak could not be read: {why}")),
        (_, None, _) => Some("the report has no memory budget".into()),
        (.., None) => Some("the report has no sampled peak to compare with".into()),
        (.., Some(s)) if shown < Some(s) => Some(format!(
            "the system's peak, {:.2} MB, is below the largest sample, {s:.2} MB, so one of them is wrong",
            shown.unwrap_or_default()
        )),
        _ => None,
    };
    let within = matches!((mb, limit.as_f64()), (Some(v), Some(max)) if v <= max);
    let pass = wrong.is_none() && within;
    let check = json!({"check": CHECK, "pass": pass, "measured": shown, "budget": limit});
    push(&mut report["checks"], check);
    if let Some(why) = wrong {
        push(&mut report["failures"], format!("{CHECK}: {why}").into());
    }
    if !pass {
        report["pass"] = false.into();
    }
}

fn push(list: &mut Value, item: Value) {
    match list {
        Value::Array(a) => a.push(item),
        other => *other = json!([item]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    /// A finished report of a judged run, as the suite writes it.
    fn report(sampled: f64) -> Value {
        let ok = sampled <= 192.;
        json!({
            "target": "windows", "pass": ok, "budget": {"memory_mb": 192.},
            "memory": {"peak_process_mb": sampled}, "failures": [],
            "checks": [{"check": "peak_rss", "pass": ok, "measured": sampled, "budget": 192.}],
        })
    }

    fn judged(sampled: f64, reading: Result<u64, String>) -> Value {
        let mut r = report(sampled);
        add(&mut r, reading, true);
        r
    }

    /// The new check, the verdict and the reasons.
    fn result(r: &Value) -> (bool, bool, String) {
        let checks = r["checks"].as_array().unwrap();
        assert_eq!(checks.len(), 2, "{r}");
        assert_eq!(checks[0]["check"], "peak_rss");
        assert_eq!(checks[1]["check"], CHECK);
        assert_eq!(checks[1]["budget"], 192.);
        let passed = |v: &Value| v.as_bool().unwrap();
        (
            passed(&checks[1]["pass"]),
            passed(&r["pass"]),
            r["failures"].to_string(),
        )
    }

    #[test]
    fn the_limit_passes_and_a_byte_over_it_fails() {
        for (bytes, pass) in [
            (150 * MIB, true),
            (192 * MIB, true),
            (192 * MIB + 1, false),
            (203 * MIB, false),
        ] {
            let r = judged(140., Ok(bytes));
            assert_eq!(result(&r), (pass, pass, "[]".into()), "{bytes}");
            assert_eq!(r["memory"][KEY]["bytes"], bytes);
        }
    }

    #[test]
    fn a_passing_sample_does_not_hide_the_systems_peak() {
        // A cold first launch of 2026-12-27: 187.02 sampled, 193.04 counted.
        let r = judged(187.02, Ok(202_417_111));
        assert_eq!(r["checks"][0]["pass"], true);
        assert_eq!(r["checks"][1]["measured"], 193.04);
        assert_eq!(result(&r), (false, false, "[]".into()));
    }

    #[test]
    fn a_figure_that_cannot_be_read_fails_and_says_why() {
        for (reading, why) in [
            (Err("powershell did not start".into()), "did not start"),
            (whole_bytes(""), "not a number of bytes"),
            (whole_bytes("12,5"), "not a number of bytes"),
            (Ok(0), "0 bytes"),
        ] {
            let r = judged(140., reading);
            let (check, pass, reasons) = result(&r);
            assert!(!check && !pass, "{why}");
            assert!(reasons.contains(why), "{reasons}");
            assert!(r["checks"][1]["measured"].is_null());
            assert!(r["memory"][KEY]["error"].as_str().unwrap().contains(why));
        }
    }

    #[test]
    fn a_peak_below_the_samples_fails() {
        let (check, pass, reasons) = result(&judged(150.01, Ok(150 * MIB)));
        assert!(!check && !pass);
        assert!(reasons.contains("below the largest sample"), "{reasons}");
        // Equal is right: a sample can be the peak. The report rounds it, up
        // here, and that is no contradiction.
        let bytes = 150 * MIB + 7000;
        assert!(result(&judged(150.01, Ok(bytes))).0);
        assert!(result(&judged(150., Ok(150 * MIB))).0);
    }

    #[test]
    fn a_report_without_a_budget_or_samples_fails() {
        for (key, field) in [("budget", "memory_mb"), ("memory", "peak_process_mb")] {
            let mut r = report(140.);
            r[key][field] = Value::Null;
            add(&mut r, Ok(150 * MIB), true);
            assert_eq!(r["checks"][1]["pass"], false, "{field}");
            assert_eq!(r["pass"], false, "{field}");
            assert!(r["failures"][0].as_str().unwrap().contains("report has no"));
        }
    }

    #[test]
    fn a_failed_run_stays_failed() {
        let r = judged(196., Ok(MIB * 197));
        assert_eq!(result(&r), (false, false, "[]".into()));
        let mut r = report(140.);
        r["pass"] = false.into();
        add(&mut r, Ok(150 * MIB), true);
        assert_eq!(result(&r), (true, false, "[]".into()));
    }

    #[test]
    fn a_run_that_is_not_judged_only_reports_the_figure() {
        // Linux, and any run without budgets.
        let mut linux = report(140.);
        add(&mut linux, Ok(300 * MIB), false);
        let mut free = report(140.);
        free["target"] = Value::Null;
        add(&mut free, Ok(300 * MIB), true);
        for r in [linux, free] {
            assert_eq!(r["pass"], true);
            assert_eq!(r["checks"].as_array().unwrap().len(), 1);
            assert_eq!(r["failures"], json!([]));
            assert_eq!(r["memory"][KEY]["mb"], 300.);
            assert_eq!(r["memory"][KEY]["judged"], false);
        }
    }

    #[test]
    fn the_kernels_line_is_read_in_its_unit() {
        let status = "Name:\tdemo\nVmPeak:\t  900000 kB\nVmHWM:\t  156789 kB\nVmRSS:\t 1 kB\n";
        assert_eq!(vm_hwm(status), Ok(156_789 * 1024));
        for bad in ["", "VmRSS:\t 1 kB\n", "VmHWM:\t 12 MB\n", "VmHWM:\t kB\n"] {
            assert!(vm_hwm(bad).is_err(), "{bad:?}");
        }
    }

    /// The real figure of this test's own process, read the way the suite does.
    #[test]
    fn this_system_gives_the_figure_or_says_why_not() {
        // Held until after the reading, so the peak is at least this much.
        let held = vec![1_u8; 32 << 20];
        let r = read();
        assert!(held.iter().all(|b| *b == 1));
        if cfg!(any(windows, target_os = "linux")) {
            let bytes = r.unwrap();
            assert!((32 * MIB..64 << 30).contains(&bytes), "{bytes}");
        } else {
            assert!(r.unwrap_err().contains("no such figure"));
        }
    }

    #[test]
    fn a_program_that_does_not_exist_is_an_error() {
        let r = output(Command::new("stavro-no-such-program"), PATIENCE);
        assert!(r.unwrap_err().contains("did not start"));
    }

    #[cfg(unix)]
    #[test]
    fn a_reader_that_fails_or_hangs_is_an_error() {
        let sh = |script: &str| {
            let mut c = Command::new("sh");
            c.args(["-c", script]);
            c
        };
        assert_eq!(output(sh("echo 42"), PATIENCE).unwrap(), "42\n");
        let failed = output(sh("echo 42; echo broken >&2; exit 3"), PATIENCE);
        assert!(failed.unwrap_err().contains("broken"));
        let start = Instant::now();
        let hung = output(sh("exec sleep 30"), Duration::from_millis(100));
        assert!(hung.unwrap_err().contains("no answer in 0.1 s"));
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
