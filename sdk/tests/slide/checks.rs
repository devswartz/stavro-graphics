//! A retained page that slides through the view, on any [Stage] of the caret
//! fixture. It uses the SDK alone, and the program owns the timer: see
//! [Slide].

use crate::fixture::{blink_faults, Report, Scene, Stage, ALIGNED, TEXT};
use stavro_graphics_sdk::anim::{Easing, Track};
use stavro_graphics_sdk::{Damage, Point};
use std::time::Duration;

/// Where the page goes: whole and fractional pixels, both ways, partly and
/// quite out of view, and back.
const STOPS: [Point; 9] = [
    Point(9., 8.),
    Point(24., 8.),
    Point(-120.5, 8.),
    Point(-120.5, 60.25),
    Point(200.3, 150.7),
    Point(500., 8.),
    Point(-0.75, -90.),
    Point(12., 8.4),
    Point(8., 8.),
];

fn step<S: Stage>(scene: &mut Scene<S>, to: Point, whole: bool) {
    let old = scene.page_damage();
    scene.place.at.offset = to;
    scene.show(match whole {
        true => Damage::All,
        false => old.union(scene.page_damage()),
    });
}

/// Slide a page past [STOPS]. `whole` repaints the view each time; without it
/// only where the page was and is.
fn slide<S: Stage>(
    stage: S,
    retain: bool,
    whole: bool,
    check: impl Fn(&Scene<S>, Point),
) -> Report {
    let mut scene = Scene::new(stage, ALIGNED, retain);
    scene.show(Damage::All);
    scene.reset();
    for to in STOPS {
        step(&mut scene, to, whole);
        check(&scene, to);
    }
    scene.report()
}

/// Sliding never draws the document, whatever part of the view is repainted,
/// and shows what a full redraw shows. The control without a retained page
/// must fail. Returns the reports with whole and partial frames, and the
/// control's.
pub fn slides<S: Stage>(stage: impl Fn() -> S) -> [Report; 3] {
    let [whole, part] = [true, false].map(|whole| {
        let r = slide(stage(), true, whole, |scene, to| {
            scene.matches(
                stage(),
                true,
                TEXT,
                &format!("slid to {to:?}, whole {whole}"),
            );
        });
        // The page's image itself may be out of view, and then is skipped.
        let mut seen = r;
        seen.frame.skipped = 0;
        assert_eq!(blink_faults(&seen), Vec::<String>::new());
        assert_eq!(r.document, Default::default());
        assert_eq!(r.cache.misses, 1, "the page's image is made once");
        assert_eq!(r.frames, STOPS.len() as u64);
        r
    });
    let control = slide(stage(), false, false, |_, _| ());
    assert!(!blink_faults(&control).is_empty(), "the control passes");
    assert!(control.drawn > 0);
    [whole, part, control]
}

/// The caller's animation. It wants frames until it arrives.
struct Slide {
    from: Point,
    to: Point,
    start: Duration,
    running: bool,
}

impl Slide {
    const TIME: Duration = Duration::from_millis(250);

    /// The page's place for a frame at `now`; `None` once it has arrived.
    fn frame(&mut self, now: Duration) -> Option<Point> {
        if !self.running {
            return None;
        }
        let t = (now - self.start).as_secs_f64() / Self::TIME.as_secs_f64();
        self.running = t < 1.;
        let (a, b, t) = (self.from, self.to, t.min(1.));
        Some(Point(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
    }
}

/// A host's loop at 60 Hz: frames while the page moves, and none in the two
/// seconds after it arrived.
pub fn settles<S: Stage>(stage: impl Fn() -> S) {
    let mut scene = Scene::new(stage(), ALIGNED, true);
    scene.show(Damage::All);
    scene.reset();
    let mut motion = Slide {
        from: ALIGNED.at.offset,
        to: Point(-180., 20.),
        start: Duration::ZERO,
        running: true,
    };
    let mut frames = |scene: &mut Scene<S>, ticks: std::ops::Range<u32>| {
        scene.reset();
        for i in ticks {
            if let Some(to) = motion.frame(Duration::from_secs(1) * i / 60) {
                step(scene, to, false);
            }
        }
        let r = scene.report();
        assert_eq!(r.document, Default::default());
        r.frames
    };
    assert_eq!(frames(&mut scene, 1..20), 15);
    assert_eq!(frames(&mut scene, 20..140), 0);
    assert_eq!(scene.place.at.offset, Point(-180., 20.));
    scene.matches(stage(), true, TEXT, "at rest");
}

/// What happens to the page at one tick of the clock.
#[derive(Debug, Clone, Copy)]
enum Do {
    /// A finger holds the page here.
    Drag(Point),
    /// Time takes it there, from wherever it is.
    Go(Point),
    /// Back the way it came.
    Reverse,
    /// It stops where it is.
    Cancel,
    /// It is there at once.
    Jump(Point),
}

const HOME: Point = ALIGNED.at.offset;
/// Quite out of view, so that the next page is uncovered.
const AWAY: Point = Point(-330., 8.);

type Path = (&'static str, &'static [(u32, Do)], Option<Point>);

/// Every way a page can move, as steps at ticks of a 60 Hz clock, and where
/// it comes to rest; `None` is on the way.
const PATHS: [Path; 7] = [
    ("complete", &[(1, Do::Go(AWAY))], Some(AWAY)),
    (
        "drag, then complete",
        &[
            (1, Do::Drag(Point(-20.25, 8.))),
            (3, Do::Drag(Point(-90.5, 8.))),
            (4, Do::Go(AWAY)),
        ],
        Some(AWAY),
    ),
    (
        "drag, then back",
        &[(1, Do::Drag(Point(-60.5, 8.))), (5, Do::Go(HOME))],
        Some(HOME),
    ),
    (
        "reverse",
        &[(1, Do::Go(AWAY)), (8, Do::Reverse)],
        Some(HOME),
    ),
    ("cancel", &[(1, Do::Go(AWAY)), (8, Do::Cancel)], None),
    (
        "cancel, then resume",
        &[(1, Do::Go(AWAY)), (8, Do::Cancel), (12, Do::Go(AWAY))],
        Some(AWAY),
    ),
    (
        "immediate, also on the way",
        &[(1, Do::Jump(AWAY)), (3, Do::Go(HOME)), (8, Do::Jump(AWAY))],
        Some(AWAY),
    ),
];

/// Move a page over a still one along `steps`, for 40 ticks and then two
/// seconds in which no frame may be asked for.
fn travel<S: Stage>(
    stage: S,
    retain: bool,
    steps: &[(u32, Do)],
    check: impl Fn(&Scene<S>, u32),
) -> (Report, Point) {
    let mut scene = Scene::new(stage, ALIGNED, retain);
    scene.lay_under();
    scene.show(Damage::All);
    scene.reset();
    let mut track = Track::new(HOME);
    let mut moving = 0;
    for tick in 0..160 {
        let now = Duration::from_secs(1) * tick / 60;
        let mut wanted = !track.is_settled();
        track.advance(now);
        for (_, what) in steps.iter().filter(|s| s.0 == tick) {
            wanted = true;
            match *what {
                Do::Drag(to) | Do::Jump(to) => drop(track.set(to, now)),
                Do::Go(to) => {
                    track.animate_to(to, now, Slide::TIME, Easing::EaseInOut);
                }
                Do::Reverse => assert_eq!(track.reverse_all(now), 1),
                Do::Cancel => assert_eq!(track.cancel_all(now).len(), 1),
            }
        }
        if wanted {
            step(&mut scene, track.value_at(now), false);
        }
        if tick == 40 {
            moving = scene.report().frames;
        }
        if [3, 10, 159].contains(&tick) {
            check(&scene, tick);
        }
    }
    let r = scene.report();
    assert!(moving > 0 && r.frames == moving, "a frame once at rest");
    (r, scene.place.at.offset)
}

/// No path draws either page again, all show what a full redraw shows, and
/// all end idle where they should. Without retained pages it must fail.
pub fn paths<S: Stage>(stage: impl Fn() -> S) {
    for (name, steps, rest) in PATHS {
        let (r, at) = travel(stage(), true, steps, |scene, tick| {
            scene.matches(stage(), true, TEXT, &format!("{name}, tick {tick}"));
        });
        assert_eq!(r.document, Default::default(), "{name}");
        assert_eq!((r.drawn, r.shaped, r.cache.misses), (0, 0, 2), "{name}");
        assert_eq!((r.frame.glyph_runs, r.frame.shapes), (0, 0), "{name}");
        match rest {
            Some(rest) => assert_eq!(at, rest, "{name}"),
            None => assert!(AWAY.0 < at.0 && at.0 < HOME.0, "{name}: {at:?}"),
        }
    }
    let (control, _) = travel(stage(), false, PATHS[0].1, |_, _| ());
    assert!(control.drawn > 0 && control.frame.glyph_runs > 0);
}
