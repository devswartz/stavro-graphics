//! The ink toolbar the winit host draws itself (winit has no native
//! widgets; the web page uses HTML controls and the Apple apps use
//! NSToolbar and SwiftUI). Layout and hit testing are plain geometry so the
//! tests can drive them; the host offsets the chart below the strip.

use crate::ink::{Control, Ink, Tool, PALETTE, WIDTHS};
use stavro_graphics::{
    FontId, Painter, PlacedRun, Point, Rect, Rgba, TextError, TextMeasure, TextStyle,
};

/// Height of the strip in logical points.
pub const HEIGHT: f64 = 40.;
const PAD: f64 = 6.;
const BUTTON: f64 = 28.;
const GAP: f64 = 4.;
const GROUP_GAP: f64 = 14.;
const LABEL_SIZE: f64 = 11.;

const STRIP: Rgba = [244, 242, 238, 255];
const EDGE: Rgba = [200, 196, 188, 255];
const FACE: Rgba = [255, 255, 255, 255];
const ACTIVE: Rgba = [214, 228, 248, 255];
const LABEL: Rgba = [32, 39, 47, 255];
const DIM: Rgba = [160, 160, 160, 255];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Item {
    Tool(Tool),
    Color(Rgba),
    Width(f64),
    Smoothing,
    Undo,
    Redo,
    Clear,
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Item::Tool(Tool::Select) => "Sel",
            Item::Tool(Tool::Pen) => "Pen",
            Item::Tool(Tool::Highlighter) => "Hi",
            Item::Tool(Tool::Eraser) => "Er",
            Item::Smoothing => "Sm",
            Item::Undo => "Un",
            Item::Redo => "Re",
            Item::Clear => "Clr",
            Item::Color(_) | Item::Width(_) => "",
        }
    }
}

pub struct Toolbar {
    items: Vec<(Rect, Item, Vec<PlacedRun>)>,
}

impl Toolbar {
    pub fn new(measure: &dyn TextMeasure, fonts: &[FontId]) -> Result<Self, TextError> {
        let mut groups: Vec<Vec<Item>> = vec![
            Tool::ALL.into_iter().map(Item::Tool).collect(),
            PALETTE.into_iter().map(Item::Color).collect(),
            WIDTHS.into_iter().map(Item::Width).collect(),
        ];
        groups.push(vec![Item::Smoothing, Item::Undo, Item::Redo, Item::Clear]);
        let style = TextStyle {
            fonts,
            size: LABEL_SIZE,
        };
        let mut items = Vec::new();
        let mut x = PAD;
        for group in groups {
            for item in group {
                let r = Rect(x, (HEIGHT - BUTTON) / 2., BUTTON, BUTTON);
                let mut runs = Vec::new();
                let label = item.label();
                if !label.is_empty() {
                    let l = measure.layout(label, style, f64::INFINITY)?;
                    if let Some(line) = l.lines.first() {
                        let origin = Point(
                            r.0 + (r.2 - line.width) / 2.,
                            r.1 + r.3 / 2. + (line.ascent - line.descent) / 2.,
                        );
                        line.place_into(origin, &mut runs);
                    }
                }
                items.push((r, item, runs));
                x += BUTTON + GAP;
            }
            x += GROUP_GAP - GAP;
        }
        Ok(Self { items })
    }

    /// Button rectangles, in strip coordinates.
    pub fn items(&self) -> impl Iterator<Item = (Rect, Item)> + '_ {
        self.items.iter().map(|(r, i, _)| (*r, *i))
    }

    /// The control a press at `at` (strip coordinates) triggers.
    pub fn hit(&self, at: Point, ink: &Ink) -> Option<Control> {
        let (_, item) = self.items().find(|(r, _)| r.contains(at))?;
        Some(match item {
            Item::Tool(t) => Control::Tool(t),
            Item::Color(c) => Control::Color(c),
            Item::Width(w) => Control::Width(w),
            Item::Smoothing => Control::Smoothing(!ink.smoothing),
            Item::Undo => Control::Undo,
            Item::Redo => Control::Redo,
            Item::Clear => Control::Clear,
        })
    }

    /// Each button's look: active (the current choice) and enabled. The
    /// strip draws nothing else that changes, so a host repaints it when
    /// this or its width did.
    pub fn look(&self, ink: &Ink) -> Vec<(bool, bool)> {
        let current_width = if ink.tool == Tool::Highlighter {
            ink.highlighter_width
        } else {
            ink.width
        };
        let look = |(_, item, _): &(Rect, Item, Vec<PlacedRun>)| {
            let active = match item {
                Item::Tool(t) => *t == ink.tool,
                Item::Color(c) => *c == ink.color,
                Item::Width(w) => *w == current_width,
                Item::Smoothing => ink.smoothing,
                _ => false,
            };
            let enabled = match item {
                Item::Undo => ink.can_undo(),
                Item::Redo => ink.can_redo(),
                Item::Clear => !ink.strokes().is_empty(),
                _ => true,
            };
            (active, enabled)
        };
        self.items.iter().map(look).collect()
    }

    pub fn render(&self, p: &mut dyn Painter, width: f64, ink: &Ink) {
        p.fill(Rect(0., 0., width, HEIGHT), STRIP);
        p.line(
            Point(0., HEIGHT - 0.5),
            Point(width, HEIGHT - 0.5),
            1.,
            EDGE,
        );
        for ((r, item, runs), (active, enabled)) in self.items.iter().zip(self.look(ink)) {
            p.fill(
                Rect(r.0 - 1., r.1 - 1., r.2 + 2., r.3 + 2.),
                if active { [70, 120, 200, 255] } else { EDGE },
            );
            p.fill(*r, if active { ACTIVE } else { FACE });
            match item {
                Item::Color(c) => p.fill(Rect(r.0 + 6., r.1 + 6., r.2 - 12., r.3 - 12.), *c),
                Item::Width(w) => {
                    let y = r.1 + r.3 / 2.;
                    p.line(Point(r.0 + 6., y), Point(r.0 + r.2 - 6., y), w * 1.5, LABEL);
                }
                _ => {
                    for run in runs {
                        run.draw(p, if enabled { LABEL } else { DIM });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics::recording::MonospaceMeasure;

    #[test]
    fn every_button_maps_to_its_control() {
        let bar = Toolbar::new(&MonospaceMeasure::new(6.), &[FontId(0)]).unwrap();
        let ink = Ink::new();
        let centre = |r: Rect| Point(r.0 + r.2 / 2., r.1 + r.3 / 2.);
        let controls: Vec<Control> = bar
            .items()
            .map(|(r, _)| bar.hit(centre(r), &ink).unwrap())
            .collect();
        assert_eq!(controls.len(), 4 + PALETTE.len() + WIDTHS.len() + 4);
        assert_eq!(controls[1], Control::Tool(Tool::Pen));
        assert_eq!(controls[4], Control::Color(PALETTE[0]));
        assert!(controls.contains(&Control::Smoothing(true)));
        assert!(controls.contains(&Control::Undo));
        assert_eq!(bar.hit(Point(-5., 20.), &ink), None);
        // Nothing overlaps and everything sits inside the strip.
        let rects: Vec<Rect> = bar.items().map(|(r, _)| r).collect();
        for (i, a) in rects.iter().enumerate() {
            assert!(a.1 >= 0. && a.1 + a.3 <= HEIGHT);
            for b in &rects[i + 1..] {
                assert!(a.0 + a.2 <= b.0, "{a:?} overlaps {b:?}");
            }
        }
    }
}
