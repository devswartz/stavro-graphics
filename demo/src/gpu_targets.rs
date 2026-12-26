//! Memory **targets** of the desktop GPU's M10 run (`docs/M10-BUDGETS.md`,
//! "Desktop GPU memory targets"). These rows only report: they are added to a
//! report that already has its verdict, under a key of their own, and nothing
//! that decides `pass` or an exit code reads them.
//!
//! The process peak is judged all the same, by the suite's own `peak_rss`
//! check at the same 192 MB, in GPU reports too. Its row says so, so that "not
//! met" is not taken for a miss that passes. The GPU resources row has no
//! check behind it.

use serde_json::{json, Value};

/// The report's key for the rows.
pub const KEY: &str = "gpu_targets";
/// Peak resident memory of the process, MiB.
pub const PROCESS_MB: u32 = 192;
/// The judged check on the same figure.
const PROCESS_CHECK: &str = "peak_rss";
/// Peak bytes Skia holds in GPU resources, MiB.
pub const GPU_MB: u32 = 128;

/// The largest samples of a run, in bytes. The report's own peaks are rounded
/// to 0.01 MiB, which could turn a miss by less into "met".
#[derive(Clone, Copy, Debug, Default)]
pub struct Peaks {
    process: Option<usize>,
    gpu: Option<usize>,
}

impl Peaks {
    /// Take in one sample; `None` is a figure that could not be read.
    pub fn sample(&mut self, process: Option<usize>, gpu: Option<usize>) {
        self.process = self.process.max(process);
        self.gpu = self.gpu.max(gpu);
    }

    fn rows(self) -> Value {
        json!([
            row(
                "peak process memory",
                self.process,
                PROCESS_MB,
                Some(PROCESS_CHECK)
            ),
            row("peak GPU resources", self.gpu, GPU_MB, None),
        ])
    }
}

fn row(name: &str, measured: Option<usize>, target_mb: u32, judged_by: Option<&str>) -> Value {
    // A process or a GL context that holds nothing was not read.
    let measured = measured.filter(|b| *b > 0);
    let result = match measured {
        None => "not measured",
        Some(b) if b as u64 <= u64::from(target_mb) << 20 => "met",
        Some(_) => "not met",
    };
    json!({
        "target": name,
        "measured_mb": measured.map(|b| (b as f64 / 1_048_576. * 100.).round() / 100.),
        "measured_bytes": measured,
        "target_mb": target_mb,
        "result": result,
        "judged_by": judged_by,
    })
}

/// Add the rows to a finished report.
pub fn attach(report: &mut Value, peaks: Peaks) {
    report[KEY] = json!({
        "judged": false,
        "note": "these rows do not decide pass or the exit code; a row with judged_by is judged by that check",
        "rows": peaks.rows(),
    });
}

/// The rows of a report (or of a summary that kept them) as text, one line
/// each; none for a run without targets.
pub fn lines(report: &Value) -> Vec<String> {
    let rows = report[KEY]["rows"].as_array();
    rows.into_iter()
        .flatten()
        .map(|r| {
            let measured = r["measured_mb"]
                .as_f64()
                .map_or("—".into(), |v| format!("{v:.2} MB"));
            let judged = r["judged_by"].as_str().map_or_else(
                || "report only".into(),
                |check| format!("judged by the {check} check"),
            );
            format!(
                "{}: {measured}, target {} MB: {} ({judged})",
                r["target"].as_str().unwrap_or("?"),
                r["target_mb"],
                r["result"].as_str().unwrap_or("not measured"),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1 << 20;

    fn results(process: Option<usize>, gpu: Option<usize>) -> [String; 2] {
        let mut peaks = Peaks::default();
        peaks.sample(process, gpu);
        let mut r = json!({});
        attach(&mut r, peaks);
        [0, 1].map(|i| r[KEY]["rows"][i]["result"].as_str().unwrap().to_owned())
    }

    #[test]
    fn a_target_is_met_up_to_and_at_its_limit_and_not_a_byte_over() {
        assert_eq!(results(Some(130 * MIB), Some(98 * MIB)), ["met", "met"]);
        assert_eq!(results(Some(192 * MIB), Some(128 * MIB)), ["met", "met"]);
        assert_eq!(
            results(Some(192 * MIB + 1), Some(128 * MIB + 1)),
            ["not met", "not met"]
        );
        // The two are independent. 196.36 MB is the peak on record.
        let recorded = (196.36 * MIB as f64) as usize;
        assert_eq!(results(Some(recorded), Some(98 * MIB)), ["not met", "met"]);
        assert_eq!(results(Some(98 * MIB), Some(recorded)), ["met", "not met"]);
    }

    #[test]
    fn a_missing_figure_is_not_measured_and_never_met() {
        for none in [None, Some(0)] {
            assert_eq!(results(none, none), ["not measured", "not measured"]);
            assert_eq!(results(Some(MIB), none), ["met", "not measured"]);
            assert_eq!(results(none, Some(MIB)), ["not measured", "met"]);
        }
        let mut r = json!({});
        attach(&mut r, Peaks::default());
        assert_eq!(r[KEY]["rows"][0]["measured_mb"], Value::Null);
        assert!(lines(&r).iter().all(|l| l.contains(": not measured (")));
    }

    #[test]
    fn the_largest_sample_counts_and_a_failed_read_does_not_hide_it() {
        let mut peaks = Peaks::default();
        for (p, g) in [
            (Some(10), Some(2)),
            (Some(200 * MIB), None),
            (None, Some(1)),
        ] {
            peaks.sample(p, g);
        }
        assert_eq!(peaks.process, Some(200 * MIB));
        assert_eq!(peaks.gpu, Some(2));
    }

    #[test]
    fn a_target_leaves_the_verdict_and_every_judged_figure_alone() {
        let mut over = Peaks::default();
        over.sample(Some(500 * MIB), Some(500 * MIB));
        let mut under = Peaks::default();
        under.sample(Some(MIB), Some(MIB));
        for pass in [true, false] {
            for peaks in [over, under, Peaks::default()] {
                let before = json!({
                    "pass": pass,
                    "checks": [{"check": "peak_rss", "pass": pass}],
                    "failures": [],
                });
                let mut after = before.clone();
                attach(&mut after, peaks);
                assert_eq!(after[KEY]["judged"], false);
                after.as_object_mut().unwrap().remove(KEY);
                assert_eq!(after, before);
            }
        }
    }

    #[test]
    fn the_process_target_is_the_figure_and_the_limit_the_suite_judges() {
        use stavro_graphics_chart::perf_check::Target;
        for t in [Target::Windows, Target::Linux] {
            assert_eq!(PROCESS_CHECK, format!("peak_{}", t.memory_kind()));
            assert_eq!(t.budget().memory_mb, f64::from(PROCESS_MB));
            // No check stands behind the other row.
            assert_eq!(t.budget().gpu_mb, None);
        }
        let mut r = json!({});
        attach(&mut r, Peaks::default());
        assert_eq!(r[KEY]["rows"][0]["judged_by"], PROCESS_CHECK);
        assert_eq!(r[KEY]["rows"][1]["judged_by"], Value::Null);
    }

    #[test]
    fn a_report_without_targets_has_no_lines() {
        assert!(lines(&json!({"pass": true})).is_empty());
        let mut r = json!({});
        let mut peaks = Peaks::default();
        peaks.sample(Some(193 * MIB), Some(64 * MIB));
        attach(&mut r, peaks);
        assert_eq!(
            lines(&r),
            [
                "peak process memory: 193.00 MB, target 192 MB: not met (judged by the peak_rss check)",
                "peak GPU resources: 64.00 MB, target 128 MB: met (report only)",
            ]
        );
    }
}
