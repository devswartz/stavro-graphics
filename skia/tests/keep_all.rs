//! `WordBreak::KeepAll`: Korean lines break at spaces only.
#![forbid(unsafe_code)]
use stavro_graphics::{
    Caret, Direction, Paragraph, Point, TextLayout, TextMeasure, TextSpan, TextStyle, WordBreak,
};
use stavro_graphics_skia::{fonts::bundled, FontBook};

const TEXT: &str = "주님의 사랑을 노래해 온 세상이 함께 기뻐하며 찬양해";
const SIZE: f64 = 18.;

fn style() -> TextStyle<'static> {
    TextStyle {
        fonts: &bundled::ALL_SCRIPTS,
        size: SIZE,
    }
}

fn plain(b: &FontBook, text: &str, width: f64, words: WordBreak) -> TextLayout {
    b.layout_with(text, style(), width, words).unwrap()
}

fn rich(b: &FontBook, text: &str, base: Direction, width: f64, words: WordBreak) -> Paragraph {
    let span = TextSpan {
        range: 0..text.len(),
        style: style(),
        color: [0, 0, 0, 255],
    };
    b.paragraph_with(text, &[span], base, width, words).unwrap()
}

fn splits_a_word(lines: &[&str]) -> bool {
    lines.windows(2).any(|w| !w[0].ends_with([' ', '\n', '-']))
}

#[test]
fn korean_words_stay_whole_at_every_width() {
    let b = bundled::book().unwrap();
    let widest = TEXT
        .split(' ')
        .map(|w| plain(&b, w, 1e4, WordBreak::Normal).width)
        .fold(0., f64::max);
    let mut normal_splits = 0;
    for step in 0..60 {
        let width = widest.ceil() + 1. + f64::from(step) * 5.;
        let normal = plain(&b, TEXT, width, WordBreak::Normal);
        let slice = |l: &TextLayout| -> Vec<&str> {
            l.lines.iter().map(|l| &TEXT[l.range.clone()]).collect()
        };
        normal_splits += usize::from(splits_a_word(&slice(&normal)));
        let keep = plain(&b, TEXT, width, WordBreak::KeepAll);
        let lines = slice(&keep);
        assert_eq!(lines.concat(), TEXT, "every byte is on one line");
        assert!(!splits_a_word(&lines), "{width}: {lines:?}");
        assert!(keep.lines.iter().all(|l| l.width <= width + 0.01));
        // Greedy: the next word would not have fitted.
        for w in lines.windows(2) {
            let word = w[1].split(' ').next().unwrap();
            let longer = plain(&b, &format!("{}{word}", w[0]), 1e4, WordBreak::Normal);
            assert!(longer.width > width, "{width}: {w:?} could be one line");
        }
        let para = rich(&b, TEXT, Direction::Ltr, width, WordBreak::KeepAll);
        let same: Vec<&str> = para.lines.iter().map(|l| &TEXT[l.range.clone()]).collect();
        assert_eq!(same, lines);
    }
    assert!(normal_splits > 10, "the default policy does split words");
}

#[test]
fn carets_and_selection_cover_the_space_a_line_broke_at() {
    let b = bundled::book().unwrap();
    let para = rich(&b, TEXT, Direction::Ltr, 110., WordBreak::KeepAll);
    assert!(para.lines.len() > 2);
    for l in &para.lines[..para.lines.len() - 1] {
        let space = l.range.end - 1;
        assert_eq!(&TEXT[space..space + 1], " ");
        let g = para
            .graphemes
            .iter()
            .find(|g| g.range.start == space)
            .unwrap();
        assert!(g.x1 - g.x0 > 1. && !g.newline, "the space has its width");
        assert!((g.x0 - (l.left + l.width)).abs() < 0.01);
        let rect = para.selection_rects(space..space + 1);
        assert!((rect[0].2 - (g.x1 - g.x0)).abs() < 0.01);
    }
    let end = para.lines[0].range.end;
    assert_eq!(para.caret(Caret::downstream(end)).unwrap().offset, end);
    assert_eq!(para.hit(Point(0., para.lines[1].baseline)).offset, end);
}

#[test]
fn a_long_word_breaks_and_other_text_is_untouched() {
    let b = bundled::book().unwrap();
    let long = "가나다라마바사아자차카타파하";
    let l = plain(&b, long, 60., WordBreak::KeepAll);
    assert!(l.lines.len() > 1 && l.lines.iter().all(|l| l.width <= 60.01));
    let l = plain(&b, &format!("노래 {long} 온"), 60., WordBreak::KeepAll);
    assert_eq!(l.lines[0].range, 0..7, "a long word starts on its own line");
    for (text, base) in [
        ("Sing it once more with feeling", Direction::Ltr),
        ("שלום עולם שלום עולם", Direction::Rtl),
        ("두 줄\n노래 ", Direction::Ltr),
    ] {
        assert_eq!(
            rich(&b, text, base, 90., WordBreak::KeepAll),
            rich(&b, text, base, 90., WordBreak::Normal),
            "{text}"
        );
    }
    assert_eq!(
        plain(&b, "", 90., WordBreak::KeepAll),
        plain(&b, "", 90., WordBreak::Normal)
    );
}

#[test]
fn runs_keep_their_direction_around_broken_spaces() {
    let b = bundled::book().unwrap();
    let text = "שלום 안녕하세요 반갑습니다 עולם مرحبا abc 노래합니다 찬양합니다 שלום def مرحبا";
    let mut broken = 0;
    for base in [Direction::Rtl, Direction::Ltr] {
        for step in 0..60 {
            let width = 100. + f64::from(step) * 5.;
            let para = rich(&b, text, base, width, WordBreak::KeepAll);
            broken += usize::from(para != rich(&b, text, base, width, WordBreak::Normal));
            let mut seen = [0, 0];
            for run in para.lines.iter().flat_map(|l| &l.runs) {
                let at = run.glyphs[0].cluster;
                let first = text[at..].chars().next().unwrap();
                // A space takes its direction from what is around it.
                if first == ' ' {
                    continue;
                }
                let rtl = matches!(first, '\u{590}'..='\u{6ff}');
                seen[usize::from(rtl)] += 1;
                let what = format!("{base:?} at {width}, {first} at byte {at}");
                assert_eq!(run.direction == Direction::Rtl, rtl, "{what}");
            }
            assert!(seen[0] > 2 && seen[1] > 2, "both directions: {seen:?}");
        }
    }
    assert!(broken > 20, "spaces were broken at: {broken}");
}
