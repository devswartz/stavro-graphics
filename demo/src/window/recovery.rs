//! Smoke mode: what the window keeps when its GL context is lost, and what
//! it draws when it cannot have one.
//!
//! Each walk opens a window of its own with a fresh [Host] and takes it
//! through the same input on a scripted clock: ink on the zoomed page, the
//! image board, the desk, the book and the document, a pen stroke in each.
//! The losses go through the host's own paint and [Host::recover]; the
//! results are compared with walks that never lost anything.
//!
//! The loss is simulated ([GlShare::lose] abandons Skia's `DirectContext`
//! and the host makes a new GL context), and so is the refusal of a new
//! context ([GlShare::refuse]). In further walks the paint finds a driver
//! reset status instead ([GlShare::pretend_reset]). Where this machine has no GL at all, the
//! same walk checks the real fallback instead.
//!
//! The comparisons have negative controls that run every time: recoveries
//! broken on purpose must not pass them.

use super::*;
use crate::perf_check::{normalized_ops, pixel_diff};
use serde_json::{json, Value};

/// The states a context is lost in, in walk order.
const STAGES: [&str; 5] = ["ink", "board", "desk", "book", "document"];
const BOARD: usize = 1;
const DOCUMENT: usize = 4;
/// Reset statuses the driver may answer. The last is not one of the three
/// that OpenGL defines.
const RESETS: [(&str, u32); STAGES.len()] = [
    ("GL_GUILTY_CONTEXT_RESET", 0x8253),
    ("GL_INNOCENT_CONTEXT_RESET", 0x8254),
    ("GL_UNKNOWN_CONTEXT_RESET", 0x8255),
    ("GL_PURGED_CONTEXT_RESET_NV", 0x92BB),
    ("GL_GUILTY_CONTEXT_RESET", 0x8253),
];
const NOT_NOTICED: &str = "a paint on a lost GL context did not report it";
const REFUSED: &str = "refused by the smoke test";
/// Script clock: one frame.
const FRAME_MS: f64 = 16.;

/// A recovery that is wrong on purpose.
#[derive(Clone, Copy)]
enum Broken {
    /// The images of the lost context are kept.
    KeepsCaches,
    /// The chart comes back without the last stroke.
    LosesStroke,
}

#[derive(Clone, Copy)]
struct Loss {
    stage: usize,
    /// No new context can be made after it.
    refuse: bool,
    broken: Option<Broken>,
    /// Not given up by the host: the next presents find these driver reset
    /// statuses.
    resets: &'static [u32],
}

/// One walk: which renderer, what goes wrong, and where it ends.
struct Walk {
    renderer: Renderer,
    refuse_at_start: bool,
    losses: Vec<Loss>,
    last: usize,
    /// Leave out the last stage's pen stroke (a negative control).
    short: bool,
}

impl Walk {
    fn new(renderer: Renderer) -> Self {
        Self {
            renderer,
            refuse_at_start: false,
            losses: Vec::new(),
            last: STAGES.len() - 1,
            short: false,
        }
    }

    fn losing(renderer: Renderer, loss: Loss) -> Self {
        Self {
            losses: vec![loss],
            last: loss.stage,
            ..Self::new(renderer)
        }
    }
}

/// What a state consists of: the ink, the document's strokes, the draw ops
/// and the pixels.
struct Evidence {
    active: &'static str,
    ink: Value,
    /// Strokes on the page and in the document.
    strokes: [usize; 2],
    /// Strokes added to the document by the pen.
    annotations: u64,
    ops: Vec<String>,
    pixels: Pixels,
}

/// One stage of a walk: as it was reached, and after the loss if it had one.
struct Stage {
    reached: Evidence,
    recovered: Option<Evidence>,
}

struct Walked {
    stages: Vec<Stage>,
    contexts: u64,
    /// How often the driver answered whether it was reset.
    queries: u64,
    why: Option<String>,
}

impl Evidence {
    fn image_ops(&self) -> usize {
        self.ops.iter().filter(|o| o.contains("Image(")).count()
    }

    /// Compare with `want`: everything must be equal, the pixels byte for
    /// byte.
    fn against(&self, want: &Evidence) -> (bool, Value) {
        let first = (0..self.ops.len().max(want.ops.len()))
            .find(|&i| self.ops.get(i) != want.ops.get(i))
            .map(|i| json!({"index": i, "before": want.ops.get(i), "after": self.ops.get(i)}));
        let ink = self.ink == want.ink;
        let diff = pixel_diff(&self.pixels, &want.pixels);
        let pass = first.is_none()
            && ink
            && self.strokes == want.strokes
            && self.annotations == want.annotations
            && diff == Some((0, 0));
        let row = json!({
            "pass": pass,
            "ops": self.ops.len(),
            "ops_equal": first.is_none(),
            "first_op_difference": first,
            "ink_equal": ink,
            "page_strokes": [want.strokes[0], self.strokes[0]],
            "document_strokes": [want.strokes[1], self.strokes[1]],
            "annotations": [want.annotations, self.annotations],
            "pixel_bytes_differing": diff.map(|d| d.0),
            "pixel_max_difference": diff.map(|d| d.1),
        });
        (pass, row)
    }
}

impl Host {
    /// Run the walks the active renderer allows, print their line, and fail
    /// if a comparison fails or a negative control passes.
    pub(super) fn recovery_check(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        self.rss_mb = resident_mb();
        let reset_check = match self.gfx.as_ref().map(|g| &g.target) {
            Some(Target::Gpu(gl)) => Some(gl.reset_check()),
            _ => None,
        };
        if let Some(reset_check) = reset_check {
            // The walks and the shares below start without a context, as a
            // program does: this window gives its own up until they are done.
            self.share.lose();
            let done = shares::check(event_loop, &self.book)
                .map(|()| println!("{{\"gl_shares\": {{\"pass\": true}}}}"))
                .map_err(|e| format!("GL shares: {e}"))
                .and_then(|()| gpu_walks(event_loop, &self.book, reset_check));
            self.recover(event_loop)?;
            done
        } else if self.renderer == Renderer::Auto {
            real_fallback(event_loop, &self.book)
        } else {
            Ok(())
        }
    }

    /// One scripted input at `clock`, then frames until the view rests.
    fn walk_line(&mut self, line: &Line, settle: bool, clock: &mut f64) -> Result<(), String> {
        let router = &mut self.router;
        self.session
            .apply(|chart| replay::apply(chart, router, line));
        let mut frames = 0;
        while settle && self.session.wants_frame() {
            *clock += FRAME_MS;
            self.session.frame(Duration::from_secs_f64(*clock / 1e3));
            if self.session.take_redraw() && self.gfx.is_some() {
                self.paint();
            }
            frames += 1;
            if frames > 600 {
                return Err(format!("{line} never settled"));
            }
        }
        Ok(())
    }

    /// The input that leads from the stage before to `stage`, ending in one
    /// pen stroke (left out for [Broken::LosesStroke]).
    fn walk_to(&mut self, stage: usize, stroke: bool, clock: &mut f64) -> Result<(), String> {
        let keys: &[&str] = match STAGES[stage] {
            "ink" => {
                // Five strokes with pressure, a zoom to 125% among them.
                let (_, pen, _) = replay::FIXTURES[0];
                for line in replay::parse_script(pen)? {
                    self.walk_line(&line, false, clock)?;
                    *clock = clock.max(line.ms().unwrap_or(0.));
                }
                let at = self
                    .word_view_point(PRINT_WORD)
                    .ok_or("the chart lost its word")?;
                *clock += 500.;
                self.walk_line(&Line::Click(at, *clock), true, clock)?;
                &[]
            }
            "board" => &["g", "j"],
            "desk" => &["d"],
            "book" => &["k"],
            _ => &["7"],
        };
        for key in keys {
            *clock += 500.;
            self.walk_line(&Line::Key((*key).to_owned(), *clock), true, clock)?;
        }
        *clock += 500.;
        for i in 0..=12 {
            if !stroke {
                break;
            }
            let t = f64::from(i) / 12.;
            let phase = match i {
                0 => PointerPhase::Down,
                12 => PointerPhase::Up,
                _ => PointerPhase::Move,
            };
            let at = Point(330. + 320. * t, 300. + 24. * (t * 9.).sin());
            let mut s = PointerSample::new(PointerId(9), PointerKind::Pen, phase, at);
            s.pressure = Some(0.35 + 0.5 * t);
            *clock += FRAME_MS;
            self.walk_line(&Line::Pointer(s, *clock), i == 12, clock)?;
        }
        Ok(())
    }

    /// What the window shows now, and the state behind it.
    fn evidence(&mut self) -> Result<Evidence, String> {
        self.session.take_redraw();
        self.paint();
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        if self.lost {
            return Err("a paint found the GL context lost".into());
        }
        let on_cpu = match self.gfx.as_ref() {
            Some(Gfx {
                window,
                target: Target::Cpu(cpu),
            }) => {
                let size = window.inner_size();
                // The very frame the paint above presented.
                Some(Pixels {
                    width: size.width,
                    height: size.height,
                    data: cpu.frame.data().to_vec(),
                })
            }
            _ => None,
        };
        let pixels = match on_cpu {
            Some(p) => p,
            None => self.gpu_capture()?,
        };
        let ops = normalized_ops(self.session.chart());
        let ink = replay::ink_summary(self.session.chart());
        let page = self.session.chart().ink().strokes().len();
        let doc = self.session.chart_mut().document_mut().map(|d| d.stats());
        Ok(Evidence {
            active: self.active,
            ink,
            strokes: [page, doc.as_ref().map_or(0, |d| d.strokes)],
            annotations: doc.as_ref().map_or(0, |d| d.annotations),
            ops,
            pixels,
        })
    }

    /// Lose the context as `loss` says and come back.
    fn lose_and_recover(&mut self, event_loop: &ActiveEventLoop, loss: Loss) -> Result<(), String> {
        if loss.refuse {
            self.share.refuse(Some(REFUSED.into()));
        }
        if loss.resets.is_empty() {
            self.share.lose();
        } else {
            self.share.pretend_reset(loss.resets);
        }
        self.paint();
        if !self.lost {
            return Err(NOT_NOTICED.into());
        }
        match loss.broken {
            None => self.recover(event_loop),
            Some(Broken::KeepsCaches) => self.reattach(event_loop),
            Some(Broken::LosesStroke) => {
                let gfx = self.gfx.take();
                self.session = Session::new(&config(1000. - 2. * PAGE_ORIGIN), &self.book)
                    .map_err(|e| format!("chart: {e}"))?;
                self.session.set_text_measure(Rc::new(self.book.clone()));
                self.session.set_view(self.router.bounds());
                let mut clock = 0.;
                for stage in 0..=loss.stage {
                    self.walk_to(stage, stage != loss.stage, &mut clock)?;
                }
                self.gfx = gfx;
                self.recover(event_loop)
            }
        }
    }
}

/// Take a fresh host through one walk. Its window closes at the end.
fn walk(event_loop: &ActiveEventLoop, book: &FontBook, walk: &Walk) -> Result<Walked, String> {
    let mut host = Host::new(book.clone(), true)?;
    host.renderer = walk.renderer;
    if walk.refuse_at_start {
        host.share.refuse(Some(REFUSED.into()));
    }
    let attrs = Window::default_attributes()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(1000., 700.));
    host.create_target(event_loop, attrs)?;
    host.resize_page();
    let mut clock = 0.;
    let mut stages = Vec::new();
    for (stage, name) in STAGES.iter().enumerate().take(walk.last + 1) {
        let named = |e: String| format!("{name}: {e}");
        let stroke = !(walk.short && stage == walk.last);
        host.walk_to(stage, stroke, &mut clock).map_err(named)?;
        let reached = host.evidence().map_err(named)?;
        let recovered = match walk.losses.iter().find(|l| l.stage == stage) {
            Some(loss) => {
                host.lose_and_recover(event_loop, *loss).map_err(named)?;
                Some(host.evidence().map_err(named)?)
            }
            None => None,
        };
        stages.push(Stage { reached, recovered });
    }
    Ok(Walked {
        stages,
        contexts: host.share.contexts_made(),
        queries: host.share.reset_queries(),
        why: host.renderer_why.take(),
    })
}

/// The walk's states against those of a walk nothing happened to: one row
/// per stage from `from` on.
fn rows(got: &Walked, want: &Walked, from: usize, active: &str) -> (bool, Vec<Value>) {
    let mut all = true;
    let rows = (got.stages.iter().zip(&want.stages).zip(STAGES))
        .skip(from)
        .map(|((g, w), name)| {
            let now = g.recovered.as_ref().unwrap_or(&g.reached);
            let (fresh, against_fresh) = now.against(&w.reached);
            // Before and after are comparable on one renderer only.
            let before = g
                .recovered
                .as_ref()
                .filter(|r| r.active == g.reached.active)
                .map(|r| r.against(&g.reached));
            // The CPU draws other pixels than the GPU, but the same state.
            let state_kept = g.recovered.as_ref().is_none_or(|r| {
                (&r.ink, r.strokes, r.annotations, &r.ops)
                    == (
                        &g.reached.ink,
                        g.reached.strokes,
                        g.reached.annotations,
                        &g.reached.ops,
                    )
            });
            let pass = fresh
                && state_kept
                && before.as_ref().is_none_or(|b| b.0)
                && now.active == active
                && !blank(&now.pixels);
            all &= pass;
            json!({
                "state": name,
                "pass": pass,
                "renderer": now.active,
                "images_drawn": now.image_ops(),
                "state_kept": state_kept,
                "against_before": before.map(|b| b.1),
                "against_fresh": against_fresh,
            })
        })
        .collect();
    (all, rows)
}

fn blank(p: &Pixels) -> bool {
    let mut colours: Vec<[u8; 4]> = p.data.as_chunks().0.to_vec();
    colours.sort_unstable();
    colours.dedup();
    colours.len() < 8
}

/// This walk must fail with an error that contains `text`.
fn must_refuse(got: Result<Walked, String>, text: &str) -> Result<String, String> {
    match got {
        Err(e) if e.contains(text) && e.contains(REFUSED) => Ok(e),
        Err(e) => Err(format!("--renderer=gpu failed with another error: {e}")),
        Ok(_) => Err("--renderer=gpu fell back instead of failing".into()),
    }
}

fn gpu_walks(
    event_loop: &ActiveEventLoop,
    book: &FontBook,
    reset_check: Result<&'static str, &'static str>,
) -> Result<(), String> {
    let run = |w: &Walk| walk(event_loop, book, w);
    let loss = |stage, refuse, broken| Loss {
        stage,
        refuse,
        broken,
        resets: &[],
    };
    let gpu = run(&Walk::new(Renderer::Gpu))?;
    let cpu = run(&Walk::new(Renderer::Cpu))?;
    let mut failed: Vec<String> = Vec::new();
    let mut judge = |ok: bool, what: &str| {
        if !ok {
            failed.push(what.to_owned());
        }
    };
    for stage in [BOARD, DOCUMENT] {
        judge(
            gpu.stages[stage].reached.image_ops() > 0,
            "a state meant to draw cached images draws none",
        );
    }

    // A loss in every state of one session, each time onto a new context.
    let mut w = Walk::new(Renderer::Gpu);
    w.losses = (0..STAGES.len()).map(|s| loss(s, false, None)).collect();
    let lost = run(&w)?;
    let (ok, new_context) = rows(&lost, &gpu, 0, "gpu");
    judge(ok, "loss, new context");
    let contexts = lost.contexts - 1;
    judge(contexts == STAGES.len() as u64, "one new context per loss");

    // The driver reports a reset, in every state again: the same recovery.
    let mut w = Walk::new(Renderer::Gpu);
    w.losses = (0..STAGES.len())
        .map(|s| Loss {
            resets: std::slice::from_ref(&RESETS[s].1),
            ..loss(s, false, None)
        })
        .collect();
    let reset = run(&w)?;
    let (ok, mut reset_rows) = rows(&reset, &gpu, 0, "gpu");
    judge(ok, "driver reset, new context");
    let reset_contexts = reset.contexts - 1;
    judge(
        reset_contexts == RESETS.len() as u64,
        "one new context per driver reset",
    );
    for (row, (name, _)) in reset_rows.iter_mut().zip(RESETS) {
        row["status"] = json!(name);
    }

    // The driver is still down: the new context is lost in its first frame.
    let mut w = Walk::new(Renderer::Auto);
    w.losses = vec![Loss {
        resets: &[0x8253, 0x8255],
        ..loss(BOARD, false, None)
    }];
    let twice = run(&w)?;
    let (ok, twice_rows) = rows(&twice, &cpu, BOARD, "cpu");
    judge(ok, "driver reset twice, CPU fallback");
    judge(
        twice.contexts == 2
            && twice.why.as_deref() == Some("GPU lost: the new GL context was lost at once"),
        "the reason for the CPU fallback after two resets",
    );

    // Negative controls: GL_NO_ERROR loses nothing, neither pretended nor
    // from this machine's driver, which was asked in every frame if it can be.
    let no_error = run(&Walk::losing(
        Renderer::Gpu,
        Loss {
            resets: &[0],
            ..loss(BOARD, false, None)
        },
    ));
    let no_error = match no_error {
        Err(e) if e.contains(NOT_NOTICED) => json!({"caught": true, "seen": e}),
        Err(e) => json!({"caught": false, "seen": e}),
        Ok(_) => json!({"caught": false, "seen": "the host recovered"}),
    };
    judge(
        no_error["caught"] == true,
        "GL_NO_ERROR was taken for a reset",
    );
    judge(gpu.contexts == 1, "a walk without a loss kept its context");
    judge(
        (gpu.queries > 0) == reset_check.is_ok(),
        "the driver is asked for its reset status exactly where it can be",
    );

    // A loss with no new context to be had: the CPU from there on.
    let mut to_cpu = Vec::new();
    for stage in [BOARD, DOCUMENT] {
        let mut w = Walk::new(Renderer::Auto);
        w.losses = vec![loss(stage, true, None)];
        let got = run(&w)?;
        let (ok, r) = rows(&got, &cpu, stage, "cpu");
        judge(ok, "loss, CPU fallback");
        judge(
            got.why == Some(format!("GPU lost: {REFUSED}")),
            "the reason for the CPU fallback after a loss",
        );
        to_cpu.push(json!({"lost_in": STAGES[stage], "renderer_why": got.why, "states": r}));
    }

    // No context at the start: the CPU all the way.
    let start = run(&Walk {
        refuse_at_start: true,
        ..Walk::new(Renderer::Auto)
    })?;
    let (ok, at_start) = rows(&start, &cpu, 0, "cpu");
    judge(ok, "CPU fallback at the start");
    judge(
        start.why == Some(format!("GPU unavailable: {REFUSED}")),
        "the reason for the CPU fallback at the start",
    );

    // --renderer=gpu never falls back.
    let forced_start = must_refuse(
        run(&Walk {
            refuse_at_start: true,
            ..Walk::new(Renderer::Gpu)
        }),
        "GPU renderer (--renderer=gpu)",
    )?;
    let forced_loss = must_refuse(
        run(&Walk::losing(Renderer::Gpu, loss(0, true, None))),
        "GPU renderer lost (--renderer=gpu)",
    )?;

    // Negative controls: the same comparison, recoveries that are wrong.
    let mut controls = Vec::new();
    for (name, broken, stage, refuse) in [
        ("old images kept", Broken::KeepsCaches, BOARD, false),
        ("old images kept", Broken::KeepsCaches, DOCUMENT, false),
        ("old images kept", Broken::KeepsCaches, BOARD, true),
        ("last stroke lost", Broken::LosesStroke, 0, false),
        ("last stroke lost", Broken::LosesStroke, DOCUMENT, false),
        ("last stroke lost", Broken::LosesStroke, DOCUMENT, true),
    ] {
        let renderer = if refuse {
            Renderer::Auto
        } else {
            Renderer::Gpu
        };
        let (active, want) = if refuse { ("cpu", &cpu) } else { ("gpu", &gpu) };
        let got = run(&Walk::losing(renderer, loss(stage, refuse, Some(broken))));
        let (caught, seen) = match got {
            Ok(got) => {
                let (ok, mut r) = rows(&got, want, stage, active);
                (!ok, r.pop().unwrap_or_default()["against_fresh"].take())
            }
            // A paint error is also a failure of the smoke run, but only
            // one from the paint: a walk that broke elsewhere shows nothing.
            Err(e) => (e.contains("paint errors"), json!(e)),
        };
        judge(caught, "a broken recovery was not noticed");
        controls.push(json!({
            "broken": name, "state": STAGES[stage], "renderer": active,
            "caught": caught, "seen": seen,
        }));
    }
    let (caught, row) = short_fallback(event_loop, book, &cpu, true)?;
    judge(caught, "a broken fallback was not noticed");
    controls.push(row);
    println!(
        "{{\"recovery\": {}}}",
        json!({
            "pass": failed.is_empty(),
            "failed": failed,
            "new_contexts": contexts,
            "loss_new_context": new_context,
            "loss_cpu_fallback": to_cpu,
            "driver_reset": {
                "injected": true,
                "check": reset_check.unwrap_or_else(|why| why),
                "check_available": reset_check.is_ok(),
                "driver_queries_without_loss": gpu.queries,
                "new_contexts": reset_contexts,
                "new_context": reset_rows,
                "twice_cpu_fallback": {"renderer_why": twice.why, "states": twice_rows},
                "no_error": no_error,
            },
            "start_cpu_fallback": {"injected": true, "renderer_why": start.why, "states": at_start},
            "renderer_gpu_refuses": [forced_start, forced_loss],
            "negative_controls": controls,
        })
    );
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("recovery: {}", failed.join("; ")))
    }
}

/// The negative control of a CPU fallback at the start: one that ends a
/// stroke short must not equal the CPU walk `cpu`.
fn short_fallback(
    event_loop: &ActiveEventLoop,
    book: &FontBook,
    cpu: &Walked,
    refuse: bool,
) -> Result<(bool, Value), String> {
    let got = walk(
        event_loop,
        book,
        &Walk {
            refuse_at_start: refuse,
            short: true,
            ..Walk::new(Renderer::Auto)
        },
    )?;
    let (ok, mut r) = rows(&got, cpu, DOCUMENT, "cpu");
    let seen = r.pop().unwrap_or_default()["against_fresh"].take();
    let row = json!({
        "broken": "last stroke lost, fallback at the start", "state": STAGES[DOCUMENT],
        "renderer": "cpu", "caught": !ok, "seen": seen,
    });
    Ok((!ok, row))
}

/// `auto` found no GPU on this machine: the frames of a window that tried
/// and fell back equal those of one that was told to use the CPU.
fn real_fallback(event_loop: &ActiveEventLoop, book: &FontBook) -> Result<(), String> {
    let cpu = walk(event_loop, book, &Walk::new(Renderer::Cpu))?;
    let got = walk(event_loop, book, &Walk::new(Renderer::Auto))?;
    let (ok, states) = rows(&got, &cpu, 0, "cpu");
    let real = got
        .why
        .as_ref()
        .is_some_and(|w| w.starts_with("GPU unavailable: "));
    let (caught, control) = short_fallback(event_loop, book, &cpu, false)?;
    let pass = ok && real && caught;
    println!(
        "{{\"recovery\": {}}}",
        json!({
            "pass": pass,
            "start_cpu_fallback": {"injected": false, "renderer_why": got.why, "states": states},
            "negative_controls": [control],
        })
    );
    if pass {
        Ok(())
    } else {
        Err("recovery: the CPU fallback at the start".into())
    }
}
