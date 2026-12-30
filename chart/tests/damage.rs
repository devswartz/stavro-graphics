//! Partial repaints of the chart: every frame painted from the replies'
//! damage has exactly the pixels of a full repaint, and small edits repaint
//! small areas.
#![forbid(unsafe_code)]

use stavro_application::{
    Event, Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, TextEdit,
};
use stavro_graphics::{Damage, Point, Rect};
use stavro_graphics_chart::area::{AreaLayout, ChartArea, BACKDROP};
use stavro_graphics_chart::ink::{Control, Tool};
use stavro_graphics_chart::replay::{self, Line};
use stavro_graphics_skia::{fonts::bundled, PixelRect, RetainedFrame};
use std::time::Duration;

const VIEW: (f64, f64) = replay::VIEW;

/// An area and a second frame that is always repainted in full.
struct Both {
    area: ChartArea,
    full: RetainedFrame,
    scale: f64,
    ms: f64,
    /// Frames painted in part, and all frames.
    partial: usize,
    frames: usize,
}

impl Both {
    fn new(scale: f64) -> Self {
        let book = bundled::book().unwrap();
        let layout = AreaLayout::fixed(replay::PAGE_WIDTH, replay::LYRIC_SIZE);
        let mut both = Both {
            area: ChartArea::with_layout(VIEW, scale, book, layout).unwrap(),
            full: RetainedFrame::default(),
            scale,
            ms: 1000.,
            partial: 0,
            frames: 0,
        };
        assert_eq!(both.paint("first"), Some(both.whole().area()));
        both
    }

    fn whole(&self) -> PixelRect {
        let (w, h) = self.area.pixel_size();
        PixelRect::full(w, h)
    }

    /// Paint if the view asked for it, as a host does, and compare. Returns
    /// the pixels repainted.
    fn paint(&mut self, what: &str) -> Option<u64> {
        if !self.area.take_redraw() {
            return None;
        }
        let whole = self.whole();
        let got = self.area.render_rgba().unwrap();
        let painted = got.painted;
        let area = painted[0].area() + painted[1].area();
        let got = got.data.to_vec();
        let (book, chart) = (self.area.book().clone(), self.area.chart());
        let size = (whole.w, whole.h);
        self.full
            .paint(size, self.scale, BACKDROP, &book, Damage::All, |p| {
                stavro_application::View::render(chart, p)
            })
            .unwrap();
        let want = self.full.data();
        if got != want {
            let wrong: Vec<usize> = (0..want.len() / 4)
                .filter(|i| got[i * 4..i * 4 + 4] != want[i * 4..i * 4 + 4])
                .collect();
            let at = (wrong[0] as u32 % whole.w, wrong[0] as u32 / whole.w);
            panic!(
                "{what} at {}x: {} pixels differ, the first at {at:?}; painted {painted:?}",
                self.scale,
                wrong.len()
            );
        }
        self.frames += 1;
        self.partial += usize::from(area < whole.area());
        Some(area)
    }

    /// No repaint was asked for, so a full one must give the last frame.
    fn unchanged(&mut self, what: &str) {
        let last = self.full.data().to_vec();
        let (book, chart) = (self.area.book().clone(), self.area.chart());
        let size = self.area.pixel_size();
        self.full
            .paint(size, self.scale, BACKDROP, &book, Damage::All, |p| {
                stavro_application::View::render(chart, p)
            })
            .unwrap();
        assert!(last == self.full.data(), "{what} changed pixels unreported");
    }

    fn step(&mut self, line: &Line) -> Option<u64> {
        self.area.apply(|c, router| replay::apply(c, router, line));
        self.paint(&format!("{line:?}"))
    }

    fn line(&mut self, text: &str) -> Option<u64> {
        self.step(&Line::parse(text).unwrap())
    }

    fn event(&mut self, e: Event<'_>) -> Option<u64> {
        self.ms += 8.;
        self.area.input(e, replay::time(self.ms));
        self.paint(&format!("{e:?}"))
    }

    fn control(&mut self, c: Control) -> Option<u64> {
        self.area.apply(|chart, _| chart.control(c));
        self.paint(&format!("{c:?}"))
    }

    fn pointer(&mut self, kind: PointerKind, phase: PointerPhase, at: Point) -> Option<u64> {
        let mut s = PointerSample::new(PointerId(1), kind, phase, at);
        if kind == PointerKind::Pen {
            s.pressure = Some(0.2 + (self.ms / 40.).sin().abs() * 0.8);
        }
        self.event(Event::Pointer(s))
    }

    /// A whole contact along `points`; the largest area one frame repainted.
    fn drag(&mut self, kind: PointerKind, points: &[Point]) -> u64 {
        let mut most = 0;
        let last = points.len() - 1;
        for (i, at) in points.iter().enumerate() {
            let phase = match i {
                0 => PointerPhase::Down,
                _ if i == last => PointerPhase::Up,
                _ => PointerPhase::Move,
            };
            let painted = self.pointer(kind, phase, *at);
            most = most.max(painted.unwrap_or(0));
        }
        most
    }

    /// Run frames until the view rests; the largest area of one.
    fn settle(&mut self) -> u64 {
        let mut most = 0;
        for _ in 0..200 {
            if !self.area.wants_frame() {
                return most;
            }
            self.ms += 16.;
            self.area.frame(replay::time(self.ms));
            let painted = self.paint("a frame");
            most = most.max(painted.unwrap_or(0));
        }
        panic!("the view never rests");
    }

    fn key(&mut self, k: &str) -> Option<u64> {
        self.event(Event::Key(k))
    }

    /// `at` in page units, in view units.
    fn page(&self, at: Point) -> Point {
        self.area.chart().transform().to_view(at)
    }
}

/// Percent of the frame that `pixels` are.
fn percent(b: &Both, pixels: u64) -> f64 {
    100. * pixels as f64 / b.whole().area() as f64
}

fn replay_at(scale: f64) {
    for (name, script, _) in replay::FIXTURES {
        let mut b = Both::new(scale);
        for line in replay::parse_script(script).unwrap() {
            b.step(&line);
        }
        println!(
            "{name} at {scale}x: {} of {} frames partial",
            b.partial, b.frames
        );
        if name != "viewport" {
            assert!(b.partial * 2 > b.frames, "{name}: most frames are partial");
        }
    }
}

#[test]
fn replayed_partial_frames_match_full_frames() {
    replay_at(1.);
}

#[test]
fn replayed_partial_frames_match_full_frames_at_a_fractional_scale() {
    replay_at(1.5);
}

#[test]
fn ink_edits_match_at_an_odd_zoom() {
    let mut b = Both::new(1.25);
    b.event(Event::Zoom {
        anchor: Point(200., 150.),
        factor: 1.37,
    });
    b.settle();
    let path = |x: f64, y: f64| -> Vec<Point> {
        let wave = |i| f64::from(i) * 0.7;
        (0..14)
            .map(|i| Point(x + 9. * f64::from(i), y + 25. * f64::sin(wave(i))))
            .collect()
    };
    let before = b.partial;
    for (tool, y) in [
        (Tool::Pen, 200.),
        (Tool::Highlighter, 215.),
        (Tool::Pen, 230.),
    ] {
        b.control(Control::Tool(tool));
        b.control(Control::Width(if y > 220. { 4. } else { 2. }));
        b.drag(PointerKind::Pen, &path(180., y));
        b.drag(PointerKind::Mouse, &path(320., y));
    }
    b.control(Control::Smoothing(true));
    b.control(Control::Tool(Tool::Eraser));
    b.drag(PointerKind::Mouse, &[Point(230., 150.), Point(240., 300.)]);
    for c in [
        Control::Undo,
        Control::Undo,
        Control::Undo,
        Control::Redo,
        Control::Smoothing(false),
        Control::Clear,
        Control::Undo,
    ] {
        b.control(c);
    }
    assert!(b.partial > before + 80, "{} partial frames", b.partial);
}

#[test]
fn text_edits_match() {
    let mut b = Both::new(1.);
    b.key("8");
    b.settle();
    let at = |b: &Both, block: usize, dx: f64, dy: f64| {
        let r = b.area.chart().text().unwrap().blocks[block].bounds();
        b.area
            .chart()
            .text_to_view()
            .apply(Point(r.0 + dx, r.1 + dy))
    };
    let before = b.partial;
    let p = at(&b, 0, 80., 35.);
    b.event(Event::Click(p));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let command = Modifiers {
        command: true,
        ..Modifiers::default()
    };
    for k in [
        "a",
        "W",
        " ",
        "Enter",
        "f",
        "Backspace",
        "ArrowUp",
        "End",
        "Delete",
    ] {
        b.key(k);
    }
    for key in ["ArrowLeft", "ArrowUp", "ArrowRight"] {
        b.event(Event::ModifiedKey {
            key,
            modifiers: shift,
        });
    }
    b.key("x");
    for key in ["z", "z", "y", "a"] {
        b.event(Event::ModifiedKey {
            key,
            modifiers: command,
        });
    }
    let (from, to) = (at(&b, 1, 300., 20.), at(&b, 1, 60., 40.));
    b.drag(PointerKind::Mouse, &[from, Point(to.0 + 40., to.1), to]);
    b.key("ש");
    b.key("Escape");
    assert!(b.partial > before + 20, "{} partial frames", b.partial);
}

/// Every step of a composition repaints what it changed: the preedit, its
/// underlines, the lines after it, the caret and the status line.
#[test]
fn composition_edits_match() {
    for scale in [1., 1.5] {
        let mut b = Both::new(scale);
        b.key("8");
        b.settle();
        let r = b.area.chart().text().unwrap().blocks[0].bounds();
        let to_view = b.area.chart().text_to_view();
        b.event(Event::Click(to_view.apply(Point(r.0 + 80., r.1 + 35.))));
        let edit = |b: &mut Both, e: TextEdit<'_>| {
            let whole = b.whole().area();
            match b.event(Event::Text(e)) {
                Some(painted) => assert!(painted < whole, "{e:?} repainted everything"),
                None => b.unchanged(&format!("{e:?}")),
            }
        };
        let preedit = |text, cursor| TextEdit::Preedit { text, cursor };
        let commit = |text| TextEdit::Commit {
            text,
            replace: None,
        };
        let long = "にほんごのながいへんかんもじれつがつぎのぎょうへおりかえす";
        for e in [
            preedit("ㅎ", Some((3, 3))),
            preedit("하", Some((3, 3))),
            preedit("한", Some((0, 3))),
            commit("한"),
            commit("\n"),
            // Only the clause moves, then the preedit is given up.
            preedit("한글", Some((0, 3))),
            preedit("한글", Some((3, 6))),
            preedit("한글", None),
            preedit("", None),
            // Wraps, and the block below moves.
            preedit("한글 한글 한글 한글 한글 한글 한글 한글 한글", None),
            TextEdit::Finish,
            TextEdit::Finish,
            preedit(long, None),
            preedit("x", Some((1, 1))),
            TextEdit::Select {
                anchor: 0,
                caret: 4,
            },
            preedit("글", None),
            TextEdit::Commit {
                text: "two words",
                replace: Some((0, 4)),
            },
            commit(""),
            preedit("가", None),
        ] {
            edit(&mut b, e);
        }
        // A key the text does not use leaves the composition as it is.
        let alt = Modifiers {
            alt: true,
            ..Modifiers::default()
        };
        let odd = Event::ModifiedKey {
            key: "ArrowLeft",
            modifiers: alt,
        };
        assert_eq!(b.event(odd), None);
        b.unchanged("an unused key");
        assert!(b.area.chart().text().unwrap().marked().is_some());
        // One it uses ends it, and so do leaving the text and a click.
        for end in ["ArrowLeft", "a", "Backspace", "Enter", "Escape"] {
            edit(&mut b, preedit("나", None));
            b.key(end).unwrap();
            assert!(b.area.chart().text().unwrap().marked().is_none());
        }
        b.event(Event::Click(to_view.apply(Point(r.0 + 80., r.1 + 35.))));
        edit(&mut b, preedit("다", None));
        b.event(Event::Click(Point(5., 5.)));
        b.event(Event::Click(to_view.apply(Point(r.0 + 80., r.1 + 35.))));
        edit(&mut b, preedit("라", None));
        // Losing the keyboard finishes it too.
        let now = replay::time(b.ms);
        b.area.focus(false, now);
        b.paint("focus out").unwrap();
        assert!(b.area.chart().text().unwrap().marked().is_none());
    }
}

#[test]
fn leaving_the_desk_or_text_leaves_no_ring_behind() {
    let mut b = Both::new(1.);
    b.key("d");
    b.settle();
    // Focus whatever is there, then ink and click on empty page around it.
    for (x, y) in [(200., 150.), (500., 150.), (200., 400.), (500., 400.)] {
        b.control(Control::Tool(Tool::Select));
        b.drag(PointerKind::Mouse, &[Point(x, y), Point(x + 3., y)]);
        b.event(Event::Click(Point(x, y)));
        b.settle();
        b.control(Control::Tool(Tool::Pen));
        b.drag(
            PointerKind::Pen,
            &[Point(8., 8.), Point(12., 20.), Point(6., 25.)],
        );
        b.event(Event::Click(Point(5., 5.)));
        b.settle();
    }
}

/// Random input of every kind, everywhere, at every zoom: whatever the view
/// reports, the pixels are those of a full repaint.
fn random_input(mut seed: u64, scale: f64) {
    let mut next = move |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let mut b = Both::new(scale);
    for _ in 0..45 {
        let at = Point(next(816) as f64, next(640) as f64);
        let kind = [PointerKind::Mouse, PointerKind::Touch, PointerKind::Pen][next(3) as usize];
        match next(9) {
            0 | 1 => {
                b.event(Event::Click(at));
            }
            2 | 3 => {
                let to = |n: f64| Point(at.0 + 11. * n, at.1 + 7. * n);
                b.drag(kind, &[at, to(1.), to(2.), to(4.), to(7.)]);
            }
            4 => {
                let keys = [
                    "m", "n", "r", "x", "t", "b", "o", "c", "l", "y", "w", "f", "q", "a",
                ];
                b.key(keys[next(14) as usize]);
            }
            5 => {
                b.key(["g", "j", "d", "k", "8", "9", "0", "z", "Escape"][next(9) as usize]);
            }
            6 => {
                let tools = [Tool::Select, Tool::Pen, Tool::Highlighter, Tool::Eraser];
                b.control(Control::Tool(tools[next(4) as usize]));
            }
            7 => {
                let c = [
                    Control::Undo,
                    Control::Redo,
                    Control::Smoothing(next(2) == 0),
                ];
                b.control(c[next(3) as usize]);
            }
            _ => {
                b.event(Event::Zoom {
                    anchor: at,
                    factor: 0.6 + next(100) as f64 / 100.,
                });
            }
        }
        // Mostly rest first; sometimes the next input meets a moving page.
        if next(4) == 0 {
            b.ms += 40.;
        } else {
            b.settle();
        }
    }
    assert!(b.partial > 0);
}

#[test]
fn random_input_matches() {
    random_input(1, 1.);
    random_input(2, 1.);
}

#[test]
fn random_input_matches_at_other_scales() {
    random_input(3, 1.5);
    random_input(4, 2.);
}

#[test]
fn a_small_edit_repaints_a_small_area() {
    let mut b = Both::new(1.);
    let word = b.area.chart().words()[3].rects[0];
    let at = b.page(Point(word.0 + word.2 / 2., word.1 + word.3 / 2.));
    let click = b.event(Event::Click(at)).unwrap();
    let fade = b.settle();
    let selected = percent(&b, click.max(fade));

    b.control(Control::Tool(Tool::Pen));
    let stroke: Vec<Point> = (0..12)
        .map(|i| Point(300. + 3. * f64::from(i), 300. + f64::from(i % 3)))
        .collect();
    let drawn = b.drag(PointerKind::Pen, &stroke);
    let ink = percent(&b, drawn);
    let undone = b.control(Control::Undo).unwrap();
    let undo = percent(&b, undone);

    b.key("m");
    let moved = b.settle();
    let tile = percent(&b, moved);
    let tool = b.control(Control::Tool(Tool::Select)).unwrap();

    b.key("8");
    b.settle();
    let r: Rect = b.area.chart().text().unwrap().blocks[0].bounds();
    let caret = b.area.chart().text_to_view();
    b.event(Event::Click(caret.apply(Point(r.0 + 80., r.1 + 35.))));
    let typed = b.key("a").unwrap();
    let typing = percent(&b, typed);

    println!(
        "largest frame, % of {:?}: word {selected:.2}, pen {ink:.2}, undo {undo:.2}, \
         tile {tile:.2}, tool {tool} px, typing {typing:.2}",
        b.whole()
    );
    assert!(selected < 1., "selecting a word: {selected:.2} %");
    assert!(ink < 1., "a short stroke: {ink:.2} %");
    assert!(undo < 1., "undoing it: {undo:.2} %");
    assert!(tile < 2., "moving the tile: {tile:.2} %");
    assert_eq!(tool, 0, "a new tool changes nothing in the view");
    // The block's text and the status line at the foot of the card.
    assert!(typing < 25., "typing: {typing:.2} %");
}

#[test]
fn a_new_size_scale_or_refused_frame_repaints_everything() {
    let mut b = Both::new(1.);
    b.line("control pen 1");
    b.area.resize(700., 500.).unwrap();
    let whole = b.whole();
    assert_eq!((whole.w, whole.h), (700, 500));
    assert_eq!(b.paint("resize"), Some(whole.area()));
    b.area.set_scale(2.);
    b.scale = 2.;
    assert_eq!(b.paint("scale"), Some(b.whole().area()));
    // Nothing changed, but the host paints: its window needs the pixels.
    assert_eq!(b.area.render_rgba().unwrap().painted[0], b.whole());
    let serial = b.area.render_rgba().unwrap().serial;
    assert_eq!(b.area.render_rgba().unwrap().serial, serial + 1);
    assert!(b.area.frame(Duration::from_secs(9)).redraw || b.paint("rest").is_none());
}
