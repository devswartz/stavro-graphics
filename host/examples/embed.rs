//! The smallest complete host: a trivial [View] in a [DrawingArea], driven
//! the way a native widget drives it. No window, no chart, no GPU.
//!
//! `cargo run -p stavro-graphics-host --example embed` presses a box, drags
//! it, lets go and prints what the host saw. The box fades back to its
//! resting colour through frames the view asks for.
#![forbid(unsafe_code)]

use stavro_graphics::{
    Event, Painter, Point, PointerId, PointerKind, PointerPhase, PointerSample, Rect, Reply, View,
};
use stavro_graphics_host::{area, DrawingArea};
use stavro_graphics_skia::fonts::bundled;
use std::time::Duration;

const SIDE: f64 = 40.;
const FADE: Duration = Duration::from_millis(100);

/// A box that follows the pointer pressed on it.
struct DragBox {
    at: Point,
    /// Where inside the box the pointer holds it.
    held: Option<Point>,
    released: Option<Duration>,
    /// 1 while held, fading to 0 after the release.
    glow: f64,
}

impl View for DragBox {
    fn render(&self, painter: &mut dyn Painter) {
        let red = (60. + 180. * self.glow).round() as u8;
        painter.fill(Rect(self.at.0, self.at.1, SIDE, SIDE), [red, 90, 160, 255]);
    }

    fn on_pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
        let took = Reply {
            handled: true,
            redraw: true,
            ..Reply::default()
        };
        match (s.phase, self.held) {
            (PointerPhase::Down, None) if Rect(self.at.0, self.at.1, SIDE, SIDE).contains(s.at) => {
                self.held = Some(Point(s.at.0 - self.at.0, s.at.1 - self.at.1));
                self.glow = 1.;
                Reply {
                    capture: true,
                    ..took
                }
            }
            (PointerPhase::Move, Some(grip)) => {
                self.at = Point(s.at.0 - grip.0, s.at.1 - grip.1);
                took
            }
            (PointerPhase::Up | PointerPhase::Cancel, Some(_)) => {
                self.held = None;
                self.released = Some(now);
                Reply {
                    next_frame: true,
                    ..took
                }
            }
            _ => Reply::default(),
        }
    }

    fn on_frame(&mut self, now: Duration) -> Reply {
        let Some(released) = self.released else {
            return Reply::default();
        };
        let t = now.saturating_sub(released).as_secs_f64() / FADE.as_secs_f64();
        self.glow = (1. - t).max(0.);
        if self.glow == 0. {
            self.released = None;
        }
        Reply {
            redraw: true,
            next_frame: self.released.is_some(),
            ..Reply::default()
        }
    }
}

/// The colour of the frame's pixel at `(x, y)` device pixels.
fn pixel(frame: area::Frame<'_>, (x, y): (u32, u32)) -> [u8; 4] {
    let i = 4 * (y * frame.width + x) as usize;
    frame.data[i..i + 4].try_into().expect("four bytes")
}

fn run() -> Result<(), String> {
    let view = DragBox {
        at: Point(0., 0.),
        held: None,
        released: None,
        glow: 0.,
    };
    // The book holds the faces a view's glyph runs name; this one has none.
    let book = bundled::book().map_err(|e| e.to_string())?;
    let mut control = DrawingArea::new(view, (200., 120.), 2., book);
    let ms = Duration::from_millis;
    let mut touch = |phase, x, y, now| {
        let at = Point(x, y);
        let sample = PointerSample::new(PointerId(1), PointerKind::Mouse, phase, at);
        control.input(Event::Pointer(sample), now)
    };
    let down = touch(PointerPhase::Down, 10., 10., ms(0));
    touch(PointerPhase::Move, 110., 60., ms(20));
    touch(PointerPhase::Up, 110., 60., ms(40));
    println!("the box took the pointer: {}", down.capture);

    // The host's frame loop: a callback only while the view wants one, a
    // paint only when one is due.
    let mut now = ms(40);
    let mut paints = 0;
    while control.wants_frame() || control.take_redraw() {
        now += ms(16);
        control.frame(now);
        control.render_rgba()?;
        paints += 1;
    }
    let Point(x, y) = control.view().at;
    println!("at rest at {x},{y} after {paints} paints");
    let frame = control.render_rgba()?;
    println!("{}x{} pixels", frame.width, frame.height);
    let (inside, outside) = (pixel(frame, (220, 120)), pixel(frame, (10, 10)));
    if inside != [60, 90, 160, 255] || outside != area::BACKDROP {
        return Err(format!("drew {inside:?} on {outside:?}"));
    }
    if !down.capture || Point(x, y) != Point(100., 50.) {
        return Err("the drag did not move the box".into());
    }
    let report = control.dispose();
    println!("released {:?} in {:?}", report.held, report.took);
    Ok(())
}

fn main() -> Result<(), String> {
    run()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_trivial_view_works_as_a_control() {
        super::run().unwrap();
    }
}
