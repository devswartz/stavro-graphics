//! Caret movement over real shaping: every position is reached.
#![forbid(unsafe_code)]

use stavro_application::caret::{move_caret, Motion};
use stavro_graphics::{Caret, Direction, Point};

#[path = "../../skia/tests/common/paragraph.rs"]
mod sample;
use sample::layout;

#[test]
fn walking_right_and_left_visits_every_position() {
    for base in [Direction::Ltr, Direction::Rtl] {
        let p = layout(base, 260.);
        let start = match base {
            Direction::Ltr => Caret::downstream(0),
            // Right moves backwards through the text: start at the end.
            Direction::Rtl => p.hit(Point(-1., p.height - 1.)),
        };
        let mut seen = vec![p.caret_rect(start).unwrap()];
        let mut c = start;
        for _ in 0..10_000 {
            let (n, _) = move_caret(&p, c, Motion::Right, None);
            if n == c {
                break;
            }
            c = n;
            seen.push(p.caret_rect(c).unwrap());
        }
        // Each line's slots, visited left to right, then the next line in
        // reading order.
        let slots: usize = p
            .lines
            .iter()
            .enumerate()
            .map(|(li, _)| {
                p.graphemes
                    .iter()
                    .filter(|g| g.line == li && !g.newline)
                    .count()
                    + 1
            })
            .sum();
        assert_eq!(seen.len(), slots, "{base:?}");
        let mut back = c;
        for _ in 0..seen.len() - 1 {
            back = move_caret(&p, back, Motion::Left, None).0;
        }
        assert_eq!(p.caret_rect(back), p.caret_rect(start), "{base:?}");
    }
}
