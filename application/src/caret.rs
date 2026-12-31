//! Moving a caret through a [Paragraph] with the arrow, home and end keys.
//!
//! The paragraph answers where carets can stand; which one a key goes to,
//! across lines and at the ends, is decided here.

use stavro_graphics::{Caret, Direction, Paragraph};

/// Arrow-key movement. Left and right are visual (they follow the screen,
/// also across bidi runs); up and down keep a goal x.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Motion {
    /// One grapheme to the left on screen.
    Left,
    /// One grapheme to the right on screen.
    Right,
    /// To the line above, near the goal x.
    Up,
    /// To the line below, near the goal x.
    Down,
    /// Logical start of the caret's line.
    LineStart,
    /// Logical end of the caret's line, before a hard line break.
    LineEnd,
    /// Start or end of the paragraph.
    Start,
    /// Logical end of the paragraph.
    End,
}

/// Move a caret. `goal_x` is the sticky x for up and down (pass the previous
/// result's goal while the user keeps pressing up or down; `None` starts from
/// the caret). Returns the new caret and the goal to keep. Left and right move
/// one grapheme visually; at a line's end they continue on the next or
/// previous line in the base direction (in a left-to-right paragraph, right
/// from the end of a line goes to the start of the next). Up from the first
/// line goes to the start of the paragraph, down from the last to its end.
/// Home and end ([Motion::LineStart], [Motion::LineEnd]) are logical. An
/// invalid caret is snapped first.
pub fn move_caret(
    p: &Paragraph,
    c: Caret,
    motion: Motion,
    goal_x: Option<f64>,
) -> (Caret, Option<f64>) {
    let c = Caret {
        offset: p.snap(c.offset),
        ..c
    };
    let (Some(caret), Some(at)) = (p.caret(c), p.caret_rect(c)) else {
        return (c, None);
    };
    let last = p.lines.len() - 1;
    let next = match motion {
        Motion::Left | Motion::Right => {
            let right = motion == Motion::Right;
            let stop = if right {
                p.caret_right(caret)
            } else {
                p.caret_left(caret)
            };
            if let Some(stop) = stop {
                return (stop, None);
            }
            // Off the end of a line: continue in the base direction.
            let line = if right != (p.base == Direction::Rtl) {
                (at.line < last).then(|| at.line + 1)
            } else {
                at.line.checked_sub(1)
            };
            // Right enters a line at its left end, left at its right end.
            let end = if right {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            };
            line.map_or(caret, |l| p.hit_line(l, end))
        }
        Motion::Up | Motion::Down => {
            let x = goal_x.unwrap_or(at.x);
            let next = if motion == Motion::Up {
                match at.line.checked_sub(1) {
                    Some(l) => p.hit_line(l, x),
                    None => Caret::downstream(0),
                }
            } else if at.line < last {
                p.hit_line(at.line + 1, x)
            } else {
                Caret::upstream(p.text_len)
            };
            return (p.caret(next).unwrap_or(next), Some(x));
        }
        Motion::LineStart => Caret::downstream(p.lines[at.line].range.start),
        Motion::LineEnd => {
            let end = match p.graphemes.iter().rfind(|g| g.line == at.line) {
                Some(g) if g.newline => g.range.start,
                _ => p.lines[at.line].range.end,
            };
            Caret::upstream(end)
        }
        Motion::Start => Caret::downstream(0),
        Motion::End => Caret::upstream(p.text_len),
    };
    (p.caret(next).unwrap_or(next), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics::{Cluster, ParagraphLine, Point, Rect};
    use std::ops::Range;

    const W: f64 = 10.;

    /// A paragraph from a script: each `char` one 10-unit cluster.
    /// Uppercase letters and `#` are right-to-left. Lines are given as
    /// (byte range, visual order of byte offsets), so the test spells out
    /// the bidi reordering instead of computing it. `lig` lists byte ranges
    /// shaped as one cluster.
    fn para(text: &str, base: Direction, lines: &[&[usize]], lig: &[Range<usize>]) -> Paragraph {
        let mut out_lines = Vec::new();
        let mut clusters = Vec::new();
        for (li, order) in lines.iter().enumerate() {
            let top = li as f64 * 20.;
            let mut x = 0.;
            let mut i = 0;
            while i < order.len() {
                let b = order[i];
                let ch = text[b..].chars().next().unwrap();
                let rtl = ch.is_ascii_uppercase() || ch == '#';
                if let Some(r) = lig.iter().find(|r| r.contains(&b)) {
                    let n = r.len();
                    clusters.push(Cluster {
                        range: r.clone(),
                        line: li,
                        x0: x,
                        x1: x + W * n as f64,
                        rtl,
                    });
                    x += W * n as f64;
                    i += n;
                    continue;
                }
                let w = if ch == '\n' { 0. } else { W };
                clusters.push(Cluster {
                    range: b..b + ch.len_utf8(),
                    line: li,
                    x0: x,
                    x1: x + w,
                    rtl,
                });
                x += w;
                i += 1;
            }
            out_lines.push(ParagraphLine {
                top,
                bottom: top + 20.,
                baseline: top + 15.,
                left: 0.,
                width: x,
                ..ParagraphLine::default()
            });
        }
        Paragraph::new(
            text,
            base,
            out_lines,
            clusters,
            vec![(0..text.len(), [0, 0, 0, 255])],
        )
    }

    fn x(p: &Paragraph, c: Caret) -> f64 {
        p.caret_rect(c).unwrap().x
    }

    #[test]
    fn bidi_boundaries_have_two_positions_and_movement_is_visual() {
        // Logical "ab CD ef" in a left-to-right paragraph: visual "ab DC ef".
        let p = para(
            "ab CD ef",
            Direction::Ltr,
            &[&[0, 1, 2, 4, 3, 5, 6, 7]],
            &[],
        );
        // Offset 3 (between the space and C): upstream is after the space
        // (x 30), downstream is C's leading (right) edge (x 50).
        assert_eq!(x(&p, Caret::upstream(3)), 30.);
        assert_eq!(x(&p, Caret::downstream(3)), 50.);
        // Offset 5 (between D and the space): upstream is D's trailing
        // (left) edge at 30, downstream the space's left edge at 50.
        assert_eq!(x(&p, Caret::upstream(5)), 30.);
        assert_eq!(x(&p, Caret::downstream(5)), 50.);
        for c in p.carets() {
            let r = p.caret_rect(c).unwrap();
            let back = p.hit(Point(r.x, 10.));
            assert_eq!(p.caret_rect(back), Some(r), "{c:?} -> {back:?}");
        }
        // Right from the start visits every visual slot once.
        let mut c = Caret::downstream(0);
        let mut xs = vec![x(&p, c)];
        loop {
            let (n, _) = move_caret(&p, c, Motion::Right, None);
            if n == c {
                break;
            }
            c = n;
            xs.push(x(&p, c));
        }
        assert_eq!(xs, [0., 10., 20., 30., 40., 50., 60., 70., 80.]);
        assert_eq!(c, Caret::upstream(8));
        // And left goes back the same way.
        let mut back = vec![x(&p, c)];
        loop {
            let (n, _) = move_caret(&p, c, Motion::Left, None);
            if n == c {
                break;
            }
            c = n;
            back.push(x(&p, c));
        }
        back.reverse();
        assert_eq!(back, xs);
        // Selecting logical 1..4 ("b C") covers b, the space and C, which
        // are not visually contiguous.
        assert_eq!(
            p.selection_rects(1..4),
            [Rect(10., 0., 20., 20.), Rect(40., 0., 10., 20.)]
        );
    }

    #[test]
    fn rtl_paragraph_ends_and_line_movement() {
        // RTL base "AB cd" / "EF": line 0 visual "cd BA" (cd LTR at left),
        // line 1 "FE".
        let p = para("AB cdEF", Direction::Rtl, &[&[3, 4, 2, 1, 0], &[6, 5]], &[]);
        assert_eq!(x(&p, Caret::downstream(0)), 50., "start is at the right");
        assert_eq!(x(&p, Caret::upstream(7)), 0.);
        // Left from the start moves logically forward.
        let (c, _) = move_caret(&p, Caret::downstream(0), Motion::Left, None);
        assert_eq!(c, Caret::downstream(1), "after A, before B: one place");
        // Left at the left end of line 0 continues at the right end of line 1.
        let (end0, _) = move_caret(&p, Caret::downstream(0), Motion::LineEnd, None);
        assert_eq!(end0, Caret::upstream(5));
        let left_end = p.hit(Point(-1., 5.));
        assert_eq!(x(&p, left_end), 0.);
        let (c, _) = move_caret(&p, left_end, Motion::Left, None);
        assert_eq!(p.caret_rect(c).unwrap().line, 1);
        assert_eq!(x(&p, c), 20.);
        let (home, _) = move_caret(&p, c, Motion::LineStart, None);
        assert_eq!(home, Caret::downstream(5));
        assert_eq!(x(&p, home), 20.);
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn ligatures_split_and_combining_marks_stay_whole() {
        // "office": 'ffi' is one 30-unit cluster; e + U+0301 is one grapheme.
        let text = "office\u{301}";
        let p = para(text, Direction::Ltr, &[&[0, 1, 2, 3, 4, 5, 6]], &[1..4]);
        assert!(
            p.is_boundary(2) && p.is_boundary(3),
            "carets inside the ligature"
        );
        assert_eq!(x(&p, Caret::downstream(2)), 20.);
        assert_eq!(x(&p, Caret::downstream(3)), 30.);
        assert!(!p.is_boundary(6), "not between e and its mark");
        assert_eq!(p.snap(7), 5);
        let (c, _) = move_caret(&p, Caret::downstream(5), Motion::Right, None);
        assert_eq!(c, Caret::upstream(text.len()));
        assert_eq!(p.selection_rects(2..3), [Rect(20., 0., 10., 20.)]);
    }

    #[test]
    fn hard_breaks_empty_lines_and_vertical_goal() {
        let p = para(
            "abcd\n\nab",
            Direction::Ltr,
            &[&[0, 1, 2, 3, 4], &[5], &[6, 7]],
            &[],
        );
        assert_eq!(p.lines[1].range, 5..6);
        // After a hard break the caret is downstream on the new line.
        assert_eq!(p.caret(Caret::upstream(5)), Some(Caret::downstream(5)));
        assert_eq!(p.caret_rect(Caret::downstream(5)).unwrap().line, 1);
        assert_eq!(p.caret_rect(Caret::downstream(4)).unwrap().x, 40.);
        let (end, _) = move_caret(&p, Caret::downstream(1), Motion::LineEnd, None);
        assert_eq!(end, Caret::downstream(4), "before the break: one place");
        let (r, _) = move_caret(&p, end, Motion::Right, None);
        assert_eq!(r, Caret::downstream(5), "right from a line end: next line");
        // Down keeps the goal x across the short empty line.
        let start = Caret::upstream(3);
        let (c1, goal) = move_caret(&p, start, Motion::Down, None);
        assert_eq!((c1, goal), (Caret::downstream(5), Some(30.)));
        let (c2, _) = move_caret(&p, c1, Motion::Down, goal);
        assert_eq!(c2, Caret::upstream(8));
        let (c3, _) = move_caret(&p, c2, Motion::Down, None);
        assert_eq!(c3, Caret::upstream(8));
        let (c4, _) = move_caret(&p, Caret::downstream(2), Motion::Up, None);
        assert_eq!(c4, Caret::downstream(0));
        // A selected break shows on its line.
        assert_eq!(
            p.selection_rects(4..6),
            [Rect(40., 0., 5., 20.), Rect(0., 20., 5., 20.)]
        );
        for c in p.carets() {
            let r = p.caret_rect(c).unwrap();
            assert_eq!(
                p.caret_rect(p.hit(Point(r.x, r.top + 1.))),
                Some(r),
                "{c:?}"
            );
        }
    }
}
