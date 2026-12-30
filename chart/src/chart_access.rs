//! The chart's accessibility tree (M11): what the demo shows, described as
//! plain [AccessTree] data a native host maps onto its platform's API.
//!
//! Reading order, root first:
//!
//! - **Document** (id 1): the song title; Increment and Decrement zoom by
//!   one step about the view's centre (the `+` and `-` keys).
//! - The chart's text in reading order: the title as a level-1 heading,
//!   subtitles as static text, section labels as level-2 headings, italic
//!   and bold paragraphs as static text.
//! - One **Group** per visual lyric line, labelled with its text and
//!   described by the chords over it (`"G on We, C on voices"`); its
//!   children are the line's words as **Buttons** (Click selects the word
//!   and toggles its highlight, as a tap does; a word under a chord is
//!   described as `"chord G"`).
//! - The staff as a **Figure** described by the demo (two notes, their
//!   durations, stems and positions), and the M0 swatches as a Figure.
//! - One **Group** per card below the chart (gallery, board, desk, book,
//!   text, page) with ScrollIntoView. The M8 text card's blocks are
//!   **TextInputs** carrying the value, caret and selection, with Focus.
//!
//! While the 100-page document or the print preview is open (both modal),
//! the tree is only its root.
//!
//! Bounds are view units under the displayed transform, so they follow
//! zoom, pan and rewrap. Ids are stable for the same content: fixed for the
//! root, figures and cards, `TEXT + i` for the i-th text element,
//! `LINE + i` for the i-th visual lyric line, `WORD + i` for the i-th word
//! and `BLOCK + i` for the i-th text block.

use crate::chart::{FixtureChart, TextRole};
use crate::commands::Card;
use stavro_application::access::{
    AccessAction, AccessActions, AccessId, AccessNode, AccessRole, AccessText, AccessTextRun,
    AccessTree,
};
use stavro_application::Reply;
use stavro_graphics::{Affine, Point, Rect, Transform};
use std::time::Duration;

pub const ROOT: AccessId = AccessId(1);
pub const STAFF: AccessId = AccessId(2);
pub const SWATCHES: AccessId = AccessId(3);
/// Card groups: `CARDS + index in` [CARD_NODES].
pub const CARDS: u64 = 10;
pub const BLOCK: u64 = 100;
pub const TEXT: u64 = 1_000;
pub const LINE: u64 = 10_000;
pub const WORD: u64 = 100_000;

/// The cards with a group node, in page order, and their labels.
pub const CARD_NODES: [(Card, &str, &str); 6] = [
    (
        Card::Gallery,
        "Paths gallery",
        "Vector paths, strokes, gradients and clips",
    ),
    (
        Card::Board,
        "Images board",
        "A photo, a mask and cached image tiles",
    ),
    (
        Card::Desk,
        "Nested views desk",
        "A small chart, a drawing pad, a preview and a note, each its own view",
    ),
    (Card::Book, "Page curl book", "Pages that turn with a curl"),
    (
        Card::Text,
        "Rich text",
        "Two editable paragraphs, left-to-right and right-to-left",
    ),
    (
        Card::Page,
        "Annotated page",
        "A printable page with annotations",
    ),
];

/// What the staff shows, in words.
pub const STAFF_DESCRIPTION: &str = "Five-line staff with two notes: a quarter note on the bottom \
     space with its stem up, then a half note on the top space with its stem down";
const SWATCHES_DESCRIPTION: &str = "Four lines of increasing width, two overlapping translucent \
     rectangles, and a thick line cut by a clip";

/// A page-unit rect in view units under `t`.
fn to_view(t: Transform, r: Rect) -> Rect {
    let a = t.to_view(Point(r.0, r.1));
    Rect(a.0, a.1, r.2 * t.scale, r.3 * t.scale)
}

fn union(a: Rect, b: Rect) -> Rect {
    let (l, t) = (a.0.min(b.0), a.1.min(b.1));
    let (r, bt) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
    Rect(l, t, r - l, bt - t)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '\''
}

/// The word of `text` at or after `byte` (`"We"` for a chord at byte 0).
fn word_at(text: &str, byte: usize) -> &str {
    let Some(rest) = text.get(byte..) else {
        return "";
    };
    let rest = rest.trim_start_matches(|c: char| !is_word_char(c));
    let end = rest.find(|c: char| !is_word_char(c)).unwrap_or(rest.len());
    &rest[..end]
}

/// `"G on We"` for each chord, in order.
pub fn chord_labels(chart: &FixtureChart) -> Vec<String> {
    chart
        .chords()
        .iter()
        .map(|c| {
            let text = chart
                .lyric_lines()
                .get(c.line)
                .map_or("", |l| l.text.as_str());
            match word_at(text, c.byte) {
                "" => c.name.clone(),
                w => format!("{} on {w}", c.name),
            }
        })
        .collect()
}

fn title(chart: &FixtureChart) -> String {
    let t: Vec<_> = chart
        .text_elements()
        .iter()
        .filter(|e| e.role == TextRole::Title)
        .map(|e| e.text.as_str())
        .collect();
    if t.is_empty() {
        "Chart".to_owned()
    } else {
        t.join(" ")
    }
}

/// Build the chart's tree into `tree` (appending; see the module docs).
pub fn build(chart: &FixtureChart, tree: &mut AccessTree) {
    let t = chart.transform();
    let (w, h) = chart.page_size();
    let zoom = AccessActions::of(&[AccessAction::Increment, AccessAction::Decrement]);
    if let Some(d) = chart.document().filter(|_| chart.document_open()) {
        let mut root = AccessNode::new(
            ROOT,
            None,
            AccessRole::Document,
            "100-page document",
            d.view(),
        );
        root.description = format!("Page {} of {}", d.current() + 1, d.pages().len());
        root.actions = zoom;
        tree.push(root);
        return;
    }
    if chart.preview_open() {
        let mut root = AccessNode::new(
            ROOT,
            None,
            AccessRole::Document,
            "Print preview",
            to_view(t, Rect(0., 0., w, h)),
        );
        root.actions = zoom;
        tree.push(root);
        return;
    }
    let mut root = AccessNode::new(
        ROOT,
        None,
        AccessRole::Document,
        title(chart),
        to_view(t, Rect(0., 0., w, h)),
    );
    root.description = format!("Chord chart, zoom {}%", (t.scale * 100.).round());
    root.actions = zoom;
    tree.push(root);

    let labels = chord_labels(chart);
    let selected = chart.selected_word_index();
    // Each word belongs to the visual line its first rect sits on.
    let mut word_line: Vec<Option<u64>> = vec![None; chart.words().len()];
    let mut chord = 0;
    let mut line = 0u64;
    let mut pending: Vec<usize> = Vec::new();
    for (i, e) in chart.text_elements().iter().enumerate() {
        let id = AccessId(TEXT + i as u64);
        let bounds = to_view(t, e.bounds);
        let node = |role| AccessNode::new(id, Some(ROOT), role, e.text.clone(), bounds);
        match e.role {
            TextRole::Title => {
                tree.push(node(AccessRole::Heading { level: 1 }));
            }
            TextRole::Section => {
                tree.push(node(AccessRole::Heading { level: 2 }));
            }
            TextRole::Subtitle | TextRole::Paragraph => {
                tree.push(node(AccessRole::StaticText));
            }
            TextRole::Chord => {
                // Read with the lyric line below it.
                pending.push(chord);
                chord += 1;
            }
            TextRole::Lyric => {
                let group = AccessId(LINE + line);
                line += 1;
                let mut g =
                    AccessNode::new(group, Some(ROOT), AccessRole::Group, e.text.clone(), bounds);
                g.description = pending
                    .iter()
                    .filter_map(|&c| labels.get(c).cloned())
                    .collect::<Vec<_>>()
                    .join(", ");
                tree.push(g);
                let chords: Vec<_> = pending
                    .drain(..)
                    .filter_map(|c| chart.chords().get(c))
                    .collect();
                for (wi, word) in chart.words().iter().enumerate() {
                    let Some(first) = word.rects.first() else {
                        continue;
                    };
                    let mid = first.1 + first.3 / 2.;
                    let on_line = word_line[wi].is_none()
                        && mid >= e.bounds.1 - first.3 / 2.
                        && mid <= e.bounds.1 + e.bounds.3 + first.3 / 2.
                        && first.0 >= e.bounds.0 - 1.
                        && first.0 <= e.bounds.0 + e.bounds.2 + 1.;
                    if !on_line {
                        continue;
                    }
                    word_line[wi] = Some(group.0);
                    let rect = word.rects.iter().copied().reduce(union).unwrap_or(*first);
                    let mut b = AccessNode::new(
                        AccessId(WORD + wi as u64),
                        Some(group),
                        AccessRole::Button,
                        word.text.clone(),
                        to_view(t, rect),
                    );
                    b.actions = AccessActions::of(&[AccessAction::Click]);
                    b.selected = selected == Some(wi);
                    let over: Vec<_> = chords
                        .iter()
                        .filter(|c| {
                            c.at.0 >= first.0 - 1. && c.at.0 < first.0 + first.2
                                || word_at(
                                    chart
                                        .lyric_lines()
                                        .get(c.line)
                                        .map_or("", |l| l.text.as_str()),
                                    c.byte,
                                ) == word.text
                                    && c.at.0 <= first.0 + first.2
                                    && c.at.0 >= first.0 - first.3
                        })
                        .map(|c| format!("chord {}", c.name))
                        .collect();
                    b.description = over.join(", ");
                    tree.push(b);
                }
            }
            TextRole::Staff => {
                let mut f = AccessNode::new(STAFF, Some(ROOT), AccessRole::Figure, "Staff", bounds);
                f.description = STAFF_DESCRIPTION.to_owned();
                tree.push(f);
            }
        }
    }
    let s = chart.swatches();
    let mut r = s.clip;
    for (a, b, w) in &s.lines {
        r = union(r, Rect(a.0, a.1 - w / 2., b.0 - a.0, *w));
    }
    for (rect, _) in &s.rects {
        r = union(r, *rect);
    }
    let mut f = AccessNode::new(
        SWATCHES,
        Some(ROOT),
        AccessRole::Figure,
        "Swatches",
        to_view(t, r),
    );
    f.description = SWATCHES_DESCRIPTION.to_owned();
    tree.push(f);

    let desk_focus = chart.desk().and_then(|d| d.focus());
    for (i, (card, label, description)) in CARD_NODES.iter().enumerate() {
        let Some(bounds) = card_bounds(chart, *card) else {
            continue;
        };
        let id = AccessId(CARDS + i as u64);
        let mut g = AccessNode::new(
            id,
            Some(ROOT),
            AccessRole::Group,
            *label,
            to_view(t, bounds),
        );
        g.description = (*description).to_owned();
        g.actions = AccessActions::of(&[AccessAction::ScrollIntoView]);
        if *card == Card::Desk {
            if let Some(kid) = desk_focus {
                g.focused = true;
                g.description = format!("{description}; focused: {}", kid.name());
            }
        }
        tree.push(g);
        if *card == Card::Text {
            text_blocks(chart, id, tree);
        }
    }
}

fn card_bounds(chart: &FixtureChart, card: Card) -> Option<Rect> {
    chart.card_top(card)?;
    Some(match card {
        Card::Gallery => chart.gallery_bounds(),
        Card::Board => chart.board_bounds(),
        Card::Desk => chart.desk_bounds(),
        Card::Book => chart.book_bounds(),
        Card::Text => chart.text_bounds(),
        Card::Page => chart.page_bounds(),
        Card::Chart | Card::Document => return None,
    })
}

fn text_blocks(chart: &FixtureChart, parent: AccessId, tree: &mut AccessTree) {
    let Some(card) = chart.text() else { return };
    let m = chart.text_to_view();
    for (i, b) in card.blocks.iter().enumerate() {
        let r = b.bounds();
        let a = m.apply(Point(r.0, r.1));
        let c = m.apply(Point(r.0 + r.2, r.1 + r.3));
        let bounds = Rect(
            a.0.min(c.0),
            a.1.min(c.1),
            (c.0 - a.0).abs(),
            (c.1 - a.1).abs(),
        );
        let focused = card.focus == Some(i) && chart.text_focused();
        let mut node = AccessNode::new(
            AccessId(BLOCK + i as u64),
            Some(parent),
            AccessRole::TextInput,
            format!("Text block {}", i + 1),
            bounds,
        );
        node.actions = AccessActions::of(&[AccessAction::Focus]);
        node.focused = focused;
        let sel = card.selection();
        node.text = Some(AccessText {
            value: b.doc.text.clone(),
            caret: if focused { card.caret.offset } else { 0 },
            selection: (focused && !sel.is_empty()).then_some((sel.start, sel.end)),
        });
        node.text_runs =
            AccessTextRun::of(&b.para, Affine::translate(b.origin.0, b.origin.1).then(m));
        tree.push(node);
    }
}

/// Run an assistive technology's request (see the module docs).
pub fn action(
    chart: &mut FixtureChart,
    id: AccessId,
    action: AccessAction,
    now: Duration,
) -> Reply {
    match (id, action) {
        (ROOT, AccessAction::Increment) => chart.view_key("+", now),
        (ROOT, AccessAction::Decrement) => chart.view_key("-", now),
        (AccessId(n), AccessAction::Click) if (WORD..LINE * 100).contains(&n) => {
            let Some(r) = chart
                .words()
                .get((n - WORD) as usize)
                .and_then(|w| w.rects.first().copied())
            else {
                return Reply::default();
            };
            if chart.document_open() || chart.preview_open() {
                return Reply::default();
            }
            let at = chart
                .transform()
                .to_view(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.));
            stavro_application::dispatch(chart, stavro_application::Event::Click(at), now)
        }
        (AccessId(n), AccessAction::ScrollIntoView)
            if (CARDS..CARDS + CARD_NODES.len() as u64).contains(&n) =>
        {
            chart.show_card(CARD_NODES[(n - CARDS) as usize].0, now)
        }
        (AccessId(n), AccessAction::Focus) if (BLOCK..TEXT).contains(&n) => {
            let b = (n - BLOCK) as usize;
            if !chart.text().is_some_and(|t| b < t.blocks.len())
                || chart.text_focused() && chart.text().is_some_and(|t| t.focus == Some(b))
            {
                return Reply::default();
            }
            match chart.text_mut() {
                Some(t) => {
                    t.select(b, 0..0);
                    Reply {
                        handled: true,
                        redraw: true,
                        ..Reply::default()
                    }
                }
                None => Reply::default(),
            }
        }
        _ => Reply::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_after_a_byte() {
        assert_eq!(word_at("We lift our voices", 0), "We");
        assert_eq!(word_at("We lift our voices", 12), "voices");
        assert_eq!(word_at("We lift our voices", 2), "lift");
        assert_eq!(word_at("We", 9), "");
    }
}
