//! How long the shell took from process start to its first frame (report
//! only, docs/M11-BUDGETS.md). The judged cold create starts when the shell
//! begins its first window. This shows what came before it, and what the
//! thread that loads the GL driver did meanwhile
//! (`GlShare::preloading`), so that work cannot leave the judged time unseen.
//!
//! The time before `main` needs the moment Windows started the process. A
//! short PowerShell process reads it after the run, as for
//! [os_peak](crate::os_peak): the first window waits for none of this.

use crate::os_peak;
use serde_json::{json, Value};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The start of `main`, on both clocks.
#[derive(Debug, Clone, Copy)]
pub struct Launch {
    main: Instant,
    main_wall: SystemTime,
}

/// The thread that loaded the driver: when it began and its steps, or why
/// it failed.
pub type DriverThread = Result<(Instant, Vec<(&'static str, Duration)>), String>;

impl Launch {
    /// Call it first in `main`.
    pub fn now() -> Self {
        Self {
            main: Instant::now(),
            main_wall: SystemTime::now(),
        }
    }

    /// The report. The first window's create began at `window` and took
    /// `create` (the judged time) to its first frame. `started`: when the
    /// process started ([process_start]).
    pub fn report(
        &self,
        started: Result<SystemTime, String>,
        window: Instant,
        create: Duration,
        driver: Option<DriverThread>,
    ) -> Value {
        let before_window = window.saturating_duration_since(self.main);
        let to_frame = before_window + create;
        let before_main = started.and_then(|t| {
            self.main_wall
                .duration_since(t)
                .map_err(|_| "the process started after main?".to_owned())
        });
        let start = before_main.as_ref().ok();
        json!({
            "process_start_to_first_frame_ms": start.map(|b| ms(*b + to_frame)),
            "process_start_to_main_ms": start.map(|b| ms(*b)),
            "process_start_error": before_main.as_ref().err(),
            "main_to_window_ms": ms(before_window),
            "cold_create_ms": ms(create),
            "main_to_first_frame_ms": ms(to_frame),
            "driver_thread": driver.map(|d| match d {
                Err(why) => json!({"error": why}),
                Ok((began, steps)) => {
                    let took: Duration = steps.iter().map(|s| s.1).sum();
                    // Its work before the judged time began.
                    let ahead = window.saturating_duration_since(began).min(took);
                    json!({
                        "began_after_main_ms": ms(began.saturating_duration_since(self.main)),
                        "steps": steps.iter()
                            .map(|(n, d)| json!({"step": n, "ms": ms(*d)}))
                            .collect::<Vec<_>>(),
                        "total_ms": ms(took),
                        "before_window_ms": ms(ahead),
                        "cold_create_plus_before_window_ms": ms(create + ahead),
                    })
                }
            }),
        })
    }
}

fn ms(d: Duration) -> f64 {
    d.as_micros() as f64 / 1000.
}

/// When the system started this process. Windows notes it by its clock
/// tick, so it can be up to about 16 ms early, never late.
pub fn process_start() -> Result<SystemTime, String> {
    if !cfg!(windows) {
        return Err(format!("not read on {}", std::env::consts::OS));
    }
    // .NET counts 100 ns from the year 1; the constant is 1970.
    let ask = format!(
        "$ErrorActionPreference = 'Stop'; [Diagnostics.Process]::GetProcessById({}).StartTime.ToUniversalTime().Ticks - 621355968000000000",
        std::process::id()
    );
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command", &ask]);
    from_ticks(&os_peak::output(c, os_peak::PATIENCE)?)
}

/// 100 ns since 1970, and nothing else.
fn from_ticks(text: &str) -> Result<SystemTime, String> {
    let text = text.trim();
    let ticks: u64 = text.parse().map_err(|_| format!("not a time: {text:?}"))?;
    UNIX_EPOCH
        .checked_add(Duration::from_micros(ticks / 10))
        .ok_or_else(|| format!("not a time: {text:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn the_parts_add_up_from_process_start_to_first_frame() {
        let l = Launch::now();
        let driver = Ok((
            l.main + MS(2),
            vec![("gl_display", MS(10)), ("pixel_format", MS(190))],
        ));
        let r = l.report(
            Ok(l.main_wall - MS(30)),
            l.main + MS(50),
            MS(300),
            Some(driver),
        );
        assert_eq!(r["process_start_to_main_ms"], 30.);
        assert_eq!(r["main_to_window_ms"], 50.);
        assert_eq!(r["cold_create_ms"], 300.);
        assert_eq!(r["main_to_first_frame_ms"], 350.);
        assert_eq!(r["process_start_to_first_frame_ms"], 380.);
        // 48 of the thread's 200 ms were before the judged time.
        let d = &r["driver_thread"];
        assert_eq!(d["began_after_main_ms"], 2.);
        assert_eq!(d["total_ms"], 200.);
        assert_eq!(d["before_window_ms"], 48.);
        assert_eq!(d["cold_create_plus_before_window_ms"], 348.);
    }

    #[test]
    fn a_thread_that_was_done_early_counts_whole_and_a_late_one_not_at_all() {
        let l = Launch::now();
        let ahead = |began: u64| {
            let d = Ok((l.main + MS(began), vec![("pixel_format", MS(20))]));
            let r = l.report(Err("x".into()), l.main + MS(100), MS(10), Some(d));
            r["driver_thread"]["before_window_ms"].clone()
        };
        assert_eq!(ahead(0), 20.);
        assert_eq!(ahead(90), 10.);
        assert_eq!(ahead(150), 0.);
    }

    #[test]
    fn what_is_missing_is_named_and_never_a_number() {
        let l = Launch::now();
        let r = l.report(Err("no powershell".into()), l.main, MS(5), None);
        assert!(r["process_start_to_first_frame_ms"].is_null());
        assert_eq!(r["process_start_error"], "no powershell");
        assert_eq!(r["main_to_first_frame_ms"], 5.);
        assert!(r["driver_thread"].is_null());
        // A start after main is no start of this process.
        let r = l.report(
            Ok(l.main_wall + MS(1)),
            l.main,
            MS(5),
            Some(Err("panic".into())),
        );
        assert!(r["process_start_to_first_frame_ms"].is_null(), "{r}");
        assert!(r["process_start_error"].is_string());
        assert_eq!(r["driver_thread"]["error"], "panic");
        assert!(r["driver_thread"]["total_ms"].is_null());
    }

    #[test]
    fn only_a_whole_number_of_ticks_is_a_time() {
        let t = from_ticks("17983872000000000\r\n").unwrap();
        assert_eq!(
            t.duration_since(UNIX_EPOCH).unwrap().as_secs(),
            1_798_387_200
        );
        for bad in ["", "-5", "1,5", "2026-12-28"] {
            assert!(from_ticks(bad).is_err(), "{bad:?}");
        }
    }

    /// The real start of this test's own process.
    #[test]
    fn this_system_gives_the_start_or_says_why_not() {
        let before = SystemTime::now();
        let read = process_start();
        assert_eq!(read.is_ok(), cfg!(windows), "{read:?}");
        match read {
            Ok(t) => {
                let age = before.duration_since(t).expect("started before now");
                assert!(age < Duration::from_secs(3600), "{age:?}");
            }
            Err(why) => assert!(why.contains("not read"), "{why}"),
        }
    }
}
