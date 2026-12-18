//! A bounded, single-paragraph layout. Offsets count Unicode scalars.
//! Glyphs and visual caret cells share a single positioned shaping result.
use super::{
    Error::{Font, Invalid, MissingGlyph},
    Fonts, Result,
};
use rustybuzz::{Direction, Face, UnicodeBuffer};
use unicode_bidi::{BidiInfo, Level};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default, Clone)]
pub struct Layout {
    source: String,
    styles: Vec<[i32; 3]>,
    pub cells: Vec<[i32; 8]>,
    pub glyphs: Vec<[i32; 8]>,
}
struct Piece {
    level: Level,
    space: bool,
    width: i32,
    stops: Vec<(i32, i32)>,
    glyphs: Vec<[i32; 8]>,
    font: i32,
}
#[derive(Clone, Copy)]
struct Span {
    start: usize,
    end: usize,
    level: Level,
    space: bool,
    style: [i32; 3],
}
impl Layout {
    pub fn push(&mut self, scalar: u32, font: u32, size: u32, color: u32) -> Result<()> {
        let ch = char::from_u32(scalar).ok_or(Invalid)?;
        if self.styles.len() >= 4096
            || ch.is_control()
            || matches!(scalar, 0x2028 | 0x2029)
            || !(1..=16).contains(&font)
            || !(64..=16384).contains(&size)
        {
            return Err(Invalid);
        }
        self.source.push(ch);
        self.styles.push([font as i32, size as i32, color as i32]);
        self.cells.clear();
        self.glyphs.clear();
        Ok(())
    }
    pub fn build(&mut self, fonts: &Fonts, width: i32) -> Result<()> {
        self.cells.clear();
        self.glyphs.clear();
        if self.source.is_empty() || !(64..=524288).contains(&width) {
            return Err(Invalid);
        }
        let mut faces = fonts
            .0
            .iter()
            .map(|f| Face::from_slice(f, 0).ok_or(Font))
            .collect::<Result<Vec<_>>>()?;
        for face in &mut faces {
            regular(face);
        }
        let bidi = BidiInfo::new(&self.source, None);
        if bidi.paragraphs.len() != 1 {
            return Err(Invalid);
        }
        let chars: Vec<_> = self.source.chars().collect();
        let mut spans = Vec::new();
        let mut pos = 0;
        for (byte, g) in self.source.grapheme_indices(true) {
            let mut style = self.styles[pos];
            let supports = |f: &Face| g.chars().all(|ch| f.glyph_index(ch).is_some());
            if !supports(faces.get(style[0] as usize - 1).ok_or(Font)?) {
                style[0] = faces.iter().position(supports).ok_or(MissingGlyph)? as i32 + 1;
            }
            let end = pos + g.chars().count();
            spans.push(Span {
                start: pos,
                end,
                level: bidi.levels[byte],
                space: g.chars().all(char::is_whitespace),
                style,
            });
            pos = end;
        }
        let mut pieces = Vec::new();
        let mut start = 0;
        while start < spans.len() {
            let first = spans[start];
            let mut end = start + 1;
            while end < spans.len()
                && !first.space
                && !spans[end].space
                && spans[end].style == first.style
                && spans[end].level == first.level
            {
                end += 1
            }
            let [font, size, color] = first.style;
            let face = &faces[font as usize - 1];
            let mut buffer = UnicodeBuffer::new();
            for s in &spans[start..end] {
                for &ch in &chars[s.start..s.end] {
                    buffer.add(ch, s.start as u32)
                }
            }
            buffer.set_direction(if first.level.is_rtl() {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            });
            buffer.guess_segment_properties();
            let shaped = rustybuzz::shape(face, &[], buffer);
            let units = face.units_per_em() as i64;
            let scale = |v: i32| -> Result<i32> {
                let px = (v as i64 * size as i64 + units / 2).div_euclid(units);
                if px.abs() > 524288 {
                    return Err(Invalid);
                }
                Ok(px as i32)
            };
            let mut groups = std::collections::BTreeMap::<usize, Piece>::new();
            for (info, p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                if info.glyph_id == 0 {
                    return Err(MissingGlyph);
                }
                let k = info.cluster as usize;
                let part = groups.entry(k).or_insert_with(|| Piece {
                    level: first.level,
                    space: first.space,
                    width: 0,
                    stops: vec![],
                    glyphs: vec![],
                    font,
                });
                if !first.space {
                    part.glyphs.push([
                        font,
                        info.glyph_id as i32,
                        part.width + scale(p.x_offset)?,
                        -scale(p.y_offset)?,
                        size,
                        color,
                        0,
                        k as i32,
                    ]);
                }
                part.width = part
                    .width
                    .checked_add(scale(p.x_advance)?)
                    .filter(|n| n.abs() <= 524288)
                    .ok_or(Invalid)?;
            }
            for span in &spans[start..end] {
                let part = &mut groups
                    .range_mut(..=span.start)
                    .next_back()
                    .ok_or(Invalid)?
                    .1;
                part.stops.push((span.start as i32, span.end as i32));
            }
            for p in groups.into_values() {
                if p.stops.is_empty() || p.width < p.stops.len() as i32 {
                    return Err(Invalid);
                }
                pieces.push(p)
            }
            start = end;
        }
        let mut left = 0;
        let mut line = 0;
        while left < pieces.len() {
            let mut end = left;
            let mut br = left;
            let mut used = 0;
            while end < pieces.len() {
                let p = &pieces[end];
                if used + p.width > width && end > left {
                    if br > left {
                        end = br
                    }
                    break;
                }
                used += p.width;
                end += 1;
                if p.space {
                    br = end
                }
            }
            let mut levels: Vec<_> = pieces[left..end].iter().map(|p| p.level).collect();
            for i in (0..levels.len()).rev() {
                if !pieces[left + i].space {
                    break;
                }
                levels[i] = bidi.paragraphs[0].level
            }
            let mut x = 0;
            for i in BidiInfo::reorder_visual(&levels) {
                let piece = &pieces[left + i];
                for mut glyph in piece.glyphs.iter().copied() {
                    glyph[2] += x;
                    glyph[6] = line;
                    self.glyphs.push(glyph)
                }
                // Share an indivisible glyph's advance between its graphemes.
                let count = piece.stops.len();
                let rtl = levels[i].is_rtl();
                for j in 0..count {
                    let (a, b) = piece.stops[if rtl { count - 1 - j } else { j }];
                    let at = |n: usize| (piece.width as i64 * n as i64 / count as i64) as i32;
                    self.cells.push([
                        a,
                        b,
                        x + at(j),
                        at(j + 1) - at(j),
                        line,
                        rtl as i32,
                        piece.font,
                        (left + i) as i32,
                    ]);
                }
                x += piece.width;
            }
            left = end;
            line += 1;
        }
        Ok(())
    }
    pub fn hit(&self, line: i32, x: i32, side: i32) -> Option<usize> {
        if !(0..=1).contains(&side) {
            return None;
        }
        self.cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c[4] == line)
            .flat_map(|(i, c)| {
                [0, 1].map(|s| ((x.abs_diff(c[2] + s * c[3]), s != side), 2 * i + s as usize))
            })
            .min()
            .map(|v| v.1)
    }
    pub fn caret(&self, index: i32, trailing: i32) -> Option<usize> {
        if !(0..=1).contains(&trailing) {
            return None;
        }
        self.cells
            .iter()
            .enumerate()
            .find(|(_, c)| c[trailing as usize] == index)
            .map(|(i, c)| 2 * i + (trailing ^ c[5]) as usize)
    }
}

// Use a common regular weight even when the source defaults to Thin.
// Legacy scalar rendering retains the original default instance.
pub(super) fn regular(face: &mut ttf_parser::Face<'_>) {
    let _ = face.set_variation(ttf_parser::Tag::from_bytes(b"wght"), 400.);
}
