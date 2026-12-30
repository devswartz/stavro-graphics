//! Ink: strokes on the page, the tools that make and remove them, undo, and
//! smoothing. All of it is demo policy; the library only delivers pointer
//! samples. Points are kept in page units, so ink stays attached to the same
//! page points at every zoom and pan.

use stavro_application::{
    PointerId, PointerKind, PointerPhase, PointerSample, Reply, VelocityTracker,
};
use stavro_graphics::{Damage, Painter, Point, Rgba, Transform};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    /// Mouse and touch select words and pan; a pen still writes with the pen.
    Select,
    Pen,
    Highlighter,
    /// Removes whole strokes the eraser passes over.
    Eraser,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Select, Tool::Pen, Tool::Highlighter, Tool::Eraser];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Select => "select",
            Tool::Pen => "pen",
            Tool::Highlighter => "highlighter",
            Tool::Eraser => "eraser",
        }
    }

    pub fn parse(s: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.name() == s)
    }
}

/// A change made through a native control (toolbar, menu, shortcut).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Control {
    Tool(Tool),
    /// Pen colour (opaque). The highlighter keeps its own translucent colour.
    Color(Rgba),
    /// Nominal stroke width in page units for the current ink tool.
    Width(f64),
    Smoothing(bool),
    Undo,
    Redo,
    Clear,
}

/// The pen colours offered by every host's controls.
pub const PALETTE: [Rgba; 4] = [
    [178, 34, 52, 255],
    [24, 84, 160, 255],
    [32, 39, 47, 255],
    [40, 140, 70, 255],
];
/// Widths offered by every host's controls (page units).
pub const WIDTHS: [f64; 3] = [1., 2., 4.];
pub const HIGHLIGHTER: Rgba = [255, 214, 0, 96];
pub const HIGHLIGHTER_WIDTH: f64 = 14.;
/// Eraser radius in page units.
pub const ERASER_RADIUS: f64 = 8.;

/// Width multiplier for a pressure. Pressure 0.5 and "not reported" both
/// give the nominal width, so a mouse draws like a pen at medium force.
pub fn pressure_factor(pressure: Option<f64>) -> f64 {
    match pressure {
        Some(p) => 0.4 + 1.2 * p.clamp(0., 1.),
        None => 1.,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeKind {
    Pen,
    Highlighter,
}

/// One committed sample of a stroke, in page units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkPoint {
    pub at: Point,
    pub pressure: Option<f64>,
    /// The sample's own time.
    pub time: Duration,
    /// Page units per second at this sample (least squares over 100 ms).
    pub velocity: Point,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub id: u64,
    pub kind: StrokeKind,
    pub device: PointerKind,
    pub color: Rgba,
    pub width: f64,
    /// Raw samples, exactly as received (smoothing never changes them).
    pub points: Vec<InkPoint>,
}

impl Stroke {
    /// The positions to draw: raw, or smoothed when `smooth` is set. The
    /// smoothed path keeps the first and last raw points.
    pub fn path(&self, smooth: bool) -> Vec<Point> {
        let raw: Vec<Point> = self.points.iter().map(|p| p.at).collect();
        if smooth {
            smooth_path(&raw)
        } else {
            raw
        }
    }

    pub fn segment_width(&self, i: usize) -> f64 {
        match self.kind {
            StrokeKind::Highlighter => self.width,
            StrokeKind::Pen => {
                let a = self.points[i].pressure;
                let b = self.points.get(i + 1).map_or(a, |p| p.pressure);
                let p = match (a, b) {
                    (Some(a), Some(b)) => Some((a + b) / 2.),
                    (a, b) => a.or(b),
                };
                self.width * pressure_factor(p)
            }
        }
    }

    /// Everything the stroke can cover, at any pressure and smoothed or not
    /// (the smoothed path stays within the raw points' bounds).
    fn extent(&self) -> Damage {
        let reach = self.width * pressure_factor(Some(1.)) / 2.;
        Damage::around(self.points.iter().map(|p| p.at), reach)
    }

    fn near(&self, at: Point, radius: f64) -> bool {
        let reach = radius + self.width * 0.8;
        let pts: Vec<Point> = self.points.iter().map(|p| p.at).collect();
        if pts.len() == 1 {
            return dist(pts[0], at) <= reach;
        }
        pts.windows(2)
            .any(|w| segment_distance(at, w[0], w[1]) <= reach)
    }
}

fn dist(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 == 0. {
        return dist(p, a);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0., 1.);
    dist(p, Point(a.0 + t * dx, a.1 + t * dy))
}

/// Exponential smoothing with a weight of 0.5, ending on the last raw point
/// so a finished stroke ends where the contact lifted.
pub const SMOOTHING_WEIGHT: f64 = 0.5;

pub fn smooth_path(raw: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(raw.len());
    for (i, &p) in raw.iter().enumerate() {
        if i == 0 {
            out.push(p);
            continue;
        }
        let prev = out[i - 1];
        out.push(Point(
            prev.0 + SMOOTHING_WEIGHT * (p.0 - prev.0),
            prev.1 + SMOOTHING_WEIGHT * (p.1 - prev.1),
        ));
    }
    out
}

/// How far the smoothed path trails the raw samples while a stroke is being
/// drawn (the open stroke's tip is the last smoothed point, not the last
/// raw one). `mean`/`max` are page units; `ms` converts the mean distance
/// to time at each sample's own speed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lag {
    pub mean: f64,
    pub max: f64,
    pub mean_ms: f64,
}

pub fn smoothing_lag(stroke: &Stroke) -> Lag {
    let raw: Vec<Point> = stroke.points.iter().map(|p| p.at).collect();
    let smooth = smooth_path(&raw);
    let (mut sum, mut max, mut ms, mut n) = (0., 0f64, 0., 0usize);
    for ((r, s), p) in raw.iter().zip(&smooth).zip(&stroke.points).skip(1) {
        let d = dist(*r, *s);
        sum += d;
        max = max.max(d);
        let speed = p.velocity.0.hypot(p.velocity.1);
        if speed > 1. {
            ms += d / speed * 1000.;
        }
        n += 1;
    }
    if n == 0 {
        return Lag::default();
    }
    Lag {
        mean: sum / n as f64,
        max,
        mean_ms: ms / n as f64,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Add(Stroke),
    /// Strokes removed by one eraser pass, with their former indices.
    Erase(Vec<(usize, Stroke)>),
    Clear(Vec<Stroke>),
}

#[derive(Debug, Clone)]
enum Open {
    Stroke {
        id: PointerId,
        stroke: Stroke,
        velocity: VelocityTracker,
    },
    Erase {
        id: PointerId,
        kind: PointerKind,
        /// The eraser's previous point; it sweeps the segment to the next.
        last: Point,
        removed: Vec<(usize, Stroke)>,
    },
}

impl Open {
    fn id(&self) -> PointerId {
        match self {
            Open::Stroke { id, .. } | Open::Erase { id, .. } => *id,
        }
    }
    fn kind(&self) -> PointerKind {
        match self {
            Open::Stroke { stroke, .. } => stroke.device,
            Open::Erase { kind, .. } => *kind,
        }
    }
}

/// Everything the demo knows about ink.
#[derive(Debug, Clone)]
pub struct Ink {
    pub tool: Tool,
    pub color: Rgba,
    pub width: f64,
    pub highlighter_width: f64,
    pub smoothing: bool,
    strokes: Vec<Stroke>,
    open: Option<Open>,
    /// Display-only continuation of the open stroke, page units.
    predicted: Vec<Point>,
    undo: Vec<Action>,
    redo: Vec<Action>,
    /// A pen has been used: from now on touch does not ink (palm rule).
    pen_seen: bool,
    next_id: u64,
    /// Strokes that came or went in the running call.
    touched: Damage,
}

impl Default for Ink {
    fn default() -> Self {
        Self::new()
    }
}

const CHANGED: Reply = Reply {
    handled: true,
    redraw: true,
    damage: Damage::All,
    next_frame: false,
    capture: false,
};

impl Ink {
    pub fn new() -> Self {
        Self {
            tool: Tool::Select,
            color: PALETTE[0],
            width: WIDTHS[1],
            highlighter_width: HIGHLIGHTER_WIDTH,
            smoothing: false,
            strokes: Vec::new(),
            open: None,
            predicted: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            pen_seen: false,
            next_id: 1,
            touched: Damage::NONE,
        }
    }

    /// Committed strokes in drawing order.
    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    /// The stroke being drawn, if any.
    pub fn open_stroke(&self) -> Option<&Stroke> {
        match &self.open {
            Some(Open::Stroke { stroke, .. }) => Some(stroke),
            _ => None,
        }
    }

    pub fn predicted(&self) -> &[Point] {
        &self.predicted
    }

    pub fn pen_seen(&self) -> bool {
        self.pen_seen
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Apply a control. Changing tool mid-stroke leaves the open stroke alone.
    /// The damage is in page units: the strokes that changed, so nothing for
    /// a new tool, colour or width (a host that draws its own controls
    /// repaints those).
    pub fn control(&mut self, c: Control) -> Reply {
        self.tracked(|ink| ink.apply(c))
    }

    /// The open stroke and its predicted tail.
    fn open_extent(&self) -> Damage {
        self.open_stroke().map_or(Damage::NONE, |s| {
            let reach = s.width * pressure_factor(Some(1.)) / 2.;
            // The tail starts at the last sample.
            let last = s.points.last().filter(|_| !self.predicted.is_empty());
            let tail = last.map(|p| p.at).into_iter();
            let tail = tail.chain(self.predicted.iter().copied());
            s.extent().union(Damage::around(tail, reach))
        })
    }

    fn touch(&mut self, d: Damage) {
        self.touched = self.touched.union(d);
    }

    /// Run `f`, whose repaint covers the open stroke before and after it and
    /// every stroke it touched, in page units.
    fn tracked(&mut self, f: impl FnOnce(&mut Self) -> Reply) -> Reply {
        self.touched = self.open_extent();
        let r = f(self);
        r.map_damage(|_| self.touched.union(self.open_extent()))
    }

    fn apply(&mut self, c: Control) -> Reply {
        match c {
            Control::Tool(t) => self.tool = t,
            Control::Color(rgba) => self.color = [rgba[0], rgba[1], rgba[2], 255],
            Control::Width(w) if w.is_finite() && w > 0. => {
                if self.tool == Tool::Highlighter {
                    self.highlighter_width = w;
                } else {
                    self.width = w;
                }
            }
            Control::Width(_) => return Reply::default(),
            Control::Smoothing(on) => {
                self.smoothing = on;
                self.touch_all();
            }
            Control::Undo => {
                let Some(a) = self.undo.pop() else {
                    return Reply::default();
                };
                self.revert(&a);
                self.redo.push(a);
            }
            Control::Redo => {
                let Some(a) = self.redo.pop() else {
                    return Reply::default();
                };
                self.reapply(&a);
                self.undo.push(a);
            }
            Control::Clear => {
                if self.strokes.is_empty() {
                    return Reply::default();
                }
                self.touch_all();
                let all = std::mem::take(&mut self.strokes);
                self.commit(Action::Clear(all));
            }
        }
        CHANGED
    }

    fn touch_all(&mut self) {
        let all = self.strokes.iter().map(Stroke::extent);
        let all = all.fold(Damage::NONE, Damage::union);
        self.touch(all);
    }

    fn touch_action(&mut self, a: &Action) {
        let d = match a {
            Action::Add(s) => s.extent(),
            Action::Erase(removed) => removed
                .iter()
                .fold(Damage::NONE, |d, (_, s)| d.union(s.extent())),
            Action::Clear(all) => all
                .iter()
                .map(Stroke::extent)
                .fold(Damage::NONE, Damage::union),
        };
        self.touch(d);
    }

    fn commit(&mut self, a: Action) {
        self.undo.push(a);
        self.redo.clear();
    }

    fn revert(&mut self, a: &Action) {
        self.touch_action(a);
        match a {
            Action::Add(s) => self.strokes.retain(|x| x.id != s.id),
            Action::Erase(removed) => {
                for (i, s) in removed {
                    let i = (*i).min(self.strokes.len());
                    self.strokes.insert(i, s.clone());
                }
            }
            Action::Clear(all) => self.strokes = all.clone(),
        }
    }

    fn reapply(&mut self, a: &Action) {
        self.touch_action(a);
        match a {
            Action::Add(s) => self.strokes.push(s.clone()),
            Action::Erase(removed) => {
                let ids: Vec<u64> = removed.iter().map(|(_, s)| s.id).collect();
                self.strokes.retain(|s| !ids.contains(&s.id));
            }
            Action::Clear(_) => self.strokes.clear(),
        }
    }

    /// What this contact does on the page, or `None` if it does not ink.
    fn tool_for(&self, s: &PointerSample) -> Option<Tool> {
        if s.eraser {
            return Some(Tool::Eraser);
        }
        match (s.kind, self.tool) {
            (PointerKind::Pen, Tool::Select) => Some(Tool::Pen),
            (PointerKind::Pen, t) => Some(t),
            (PointerKind::Touch, _) if self.pen_seen => None,
            (_, Tool::Select) => None,
            (_, t) => Some(t),
        }
    }

    /// One pointer sample in view coordinates; `t` maps page to view. The
    /// reply's damage is in page units.
    pub fn pointer(&mut self, s: PointerSample, t: Transform, now: Duration) -> Reply {
        self.tracked(|ink| ink.sample(s, t, now))
    }

    fn sample(&mut self, s: PointerSample, t: Transform, now: Duration) -> Reply {
        let at = t.to_page(s.at);
        // Bad data is not drawn: a non-finite position or pressure is
        // rejected, not guessed at.
        if !(at.0.is_finite() && at.1.is_finite()) || s.pressure.is_some_and(|p| !p.is_finite()) {
            return Reply::default();
        }
        let pressure = s.pressure.map(|p| p.clamp(0., 1.));
        match s.phase {
            PointerPhase::Down => self.down(s, at, pressure, now),
            phase => {
                if self.open.as_ref().map(Open::id) != Some(s.id) {
                    return Reply::default();
                }
                match phase {
                    PointerPhase::Cancel => {
                        self.cancel();
                        CHANGED
                    }
                    _ => {
                        self.extend(at, pressure, now);
                        if phase == PointerPhase::Up {
                            self.finish();
                        }
                        CHANGED
                    }
                }
            }
        }
    }

    fn down(&mut self, s: PointerSample, at: Point, pressure: Option<f64>, now: Duration) -> Reply {
        if s.kind == PointerKind::Pen {
            self.pen_seen = true;
        }
        if let Some(open) = &self.open {
            match (open.kind(), s.kind) {
                // A second finger: the first was the start of a gesture.
                (PointerKind::Touch, PointerKind::Touch) => {
                    self.cancel();
                    return CHANGED;
                }
                // The pen lands while a touch is inking: that touch was a palm.
                (PointerKind::Touch, PointerKind::Pen) => self.cancel(),
                // Anything else while a stroke is open is ignored.
                _ => return Reply::default(),
            }
        }
        let Some(tool) = self.tool_for(&s) else {
            return Reply::default();
        };
        self.predicted.clear();
        match tool {
            Tool::Select => return Reply::default(),
            Tool::Eraser => {
                self.open = Some(Open::Erase {
                    id: s.id,
                    kind: s.kind,
                    last: at,
                    removed: Vec::new(),
                });
                self.erase_at(at);
            }
            Tool::Pen | Tool::Highlighter => {
                let (kind, color, width) = if tool == Tool::Pen {
                    (StrokeKind::Pen, self.color, self.width)
                } else {
                    (StrokeKind::Highlighter, HIGHLIGHTER, self.highlighter_width)
                };
                let mut velocity = VelocityTracker::new();
                velocity.push(at, now);
                let id = self.next_id;
                self.next_id += 1;
                self.open = Some(Open::Stroke {
                    id: s.id,
                    stroke: Stroke {
                        id,
                        kind,
                        device: s.kind,
                        color,
                        width,
                        points: vec![InkPoint {
                            at,
                            pressure,
                            time: now,
                            velocity: Point(0., 0.),
                        }],
                    },
                    velocity,
                });
            }
        }
        Reply {
            capture: true,
            ..CHANGED
        }
    }

    fn extend(&mut self, at: Point, pressure: Option<f64>, now: Duration) {
        self.predicted.clear();
        match &mut self.open {
            Some(Open::Stroke {
                stroke, velocity, ..
            }) => {
                velocity.push(at, now);
                let v = velocity.velocity();
                let last = stroke.points.last_mut().expect("a stroke has a point");
                if last.at == at {
                    // Same place: keep the newest pressure, no zero-length segment.
                    last.pressure = pressure.or(last.pressure);
                    last.time = now;
                    last.velocity = v;
                } else {
                    stroke.points.push(InkPoint {
                        at,
                        pressure,
                        time: now,
                        velocity: v,
                    });
                }
            }
            Some(Open::Erase { last, .. }) => {
                // Sweep the whole segment so a fast swipe cannot skip a
                // stroke between two samples.
                let from = std::mem::replace(last, at);
                let steps = (dist(from, at) / (ERASER_RADIUS / 2.)).ceil().max(1.) as usize;
                for k in 1..=steps {
                    let f = k as f64 / steps as f64;
                    self.erase_at(Point(
                        from.0 + (at.0 - from.0) * f,
                        from.1 + (at.1 - from.1) * f,
                    ));
                }
            }
            None => {}
        }
    }

    fn erase_at(&mut self, at: Point) {
        let mut hit = Vec::new();
        let mut i = 0;
        while i < self.strokes.len() {
            if self.strokes[i].near(at, ERASER_RADIUS) {
                let s = self.strokes.remove(i);
                self.touch(s.extent());
                hit.push((i, s));
            } else {
                i += 1;
            }
        }
        if let Some(Open::Erase { removed, .. }) = &mut self.open {
            // Indices are recorded against the list at removal time; undo
            // re-inserts in reverse order of removal.
            removed.extend(hit);
        }
    }

    fn finish(&mut self) {
        self.predicted.clear();
        match self.open.take() {
            Some(Open::Stroke { stroke, .. }) => {
                self.touch(stroke.extent());
                self.strokes.push(stroke.clone());
                self.commit(Action::Add(stroke));
            }
            Some(Open::Erase { removed, .. }) if !removed.is_empty() => {
                self.commit(Action::Erase(removed));
            }
            _ => {}
        }
    }

    /// Drop the open stroke; an open eraser pass puts its strokes back.
    pub fn cancel(&mut self) {
        self.predicted.clear();
        if let Some(Open::Erase { removed, .. }) = self.open.take() {
            self.revert(&Action::Erase(removed));
        }
    }

    /// The host's guess at where the open stroke goes next, drawn after it
    /// until the next sample. The reply's damage is in page units.
    pub fn predict(&mut self, id: PointerId, points: &[Point], t: Transform) -> Reply {
        if !matches!(&self.open, Some(Open::Stroke { id: open, .. }) if *open == id) {
            return Reply::default();
        }
        self.tracked(|ink| {
            ink.predicted = points
                .iter()
                .map(|p| t.to_page(*p))
                .filter(|p| p.0.is_finite() && p.1.is_finite())
                .collect();
            CHANGED
        })
    }

    /// Highlighter strokes, drawn under the text.
    pub fn render_under(&self, p: &mut dyn Painter) {
        for s in self.all().filter(|s| s.kind == StrokeKind::Highlighter) {
            self.draw(p, s);
        }
    }

    /// Pen strokes and the predicted tail, drawn over the text.
    pub fn render_over(&self, p: &mut dyn Painter) {
        for s in self.all().filter(|s| s.kind == StrokeKind::Pen) {
            self.draw(p, s);
        }
        if let (Some(s), false) = (self.open_stroke(), self.predicted.is_empty()) {
            let mut tail = vec![s.points.last().expect("a stroke has a point").at];
            tail.extend(&self.predicted);
            let [r, g, b, a] = s.color;
            p.polyline(&tail, s.segment_width(s.points.len() - 1), [r, g, b, a / 2]);
        }
    }

    fn all(&self) -> impl Iterator<Item = &Stroke> {
        self.strokes.iter().chain(self.open_stroke())
    }

    fn draw(&self, p: &mut dyn Painter, s: &Stroke) {
        let path = s.path(self.smoothing);
        let uniform =
            s.kind == StrokeKind::Highlighter || s.points.iter().all(|q| q.pressure.is_none());
        if uniform || path.len() == 1 {
            // One shape: a translucent highlighter covers each pixel once.
            p.polyline(&path, s.segment_width(0), s.color);
        } else {
            for (i, w) in path.windows(2).enumerate() {
                p.polyline(w, s.segment_width(i), s.color);
            }
        }
    }
}

/// The ink keyboard shortcuts every desktop host shares: V P H E pick the
/// tool, 1-4 a colour, `[` `]` step the width, S toggles smoothing, and
/// `command` (Ctrl, or Cmd on macOS) + Z / Shift+Z / Y undo and redo.
/// `None` when `key` is not an ink shortcut.
pub fn shortcut(ink: &Ink, key: &str, command: bool, shift: bool) -> Option<Control> {
    Some(match (key.to_ascii_lowercase().as_str(), command) {
        ("z", true) if shift => Control::Redo,
        ("z", true) => Control::Undo,
        ("y", true) => Control::Redo,
        (_, true) => return None,
        ("v", _) => Control::Tool(Tool::Select),
        ("p", _) => Control::Tool(Tool::Pen),
        ("h", _) => Control::Tool(Tool::Highlighter),
        ("e", _) => Control::Tool(Tool::Eraser),
        ("s", _) => Control::Smoothing(!ink.smoothing),
        (k @ ("[" | "]"), _) => {
            let i = WIDTHS.iter().position(|w| *w == ink.width).unwrap_or(1);
            let j = if k == "[" {
                i.saturating_sub(1)
            } else {
                (i + 1).min(WIDTHS.len() - 1)
            };
            Control::Width(WIDTHS[j])
        }
        (d @ ("1" | "2" | "3" | "4"), _) => Control::Color(PALETTE[d.parse::<usize>().ok()? - 1]),
        _ => return None,
    })
}
