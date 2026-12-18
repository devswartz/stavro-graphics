#![forbid(unsafe_code)]
//! One display list for screen and vector destinations. Units are 1/64 point.
use ab_glyph_rasterizer::{point, Point, Rasterizer};
use std::fmt::Write;
use ttf_parser::{Face, OutlineBuilder};

pub mod animation;
mod bitmap;
pub mod damage;
mod layers;
pub mod nodes;
pub mod text;
pub use layers::{Batch, Composite, Layers, Texture};
mod pdf;
mod vector;
pub mod viewport;
#[derive(Debug, PartialEq)]
pub enum Error {
    Invalid,
    Font,
    MissingGlyph,
}
type Result<T> = std::result::Result<T, Error>;
pub type Command = [u32; 8];
type Rect = [f32; 4];

#[derive(Default)]
pub struct Fonts(Vec<Vec<u8>>);
impl Fonts {
    pub fn insert(&mut self, bytes: &[u8]) -> Result<u32> {
        if self.0.len() >= 16 || bytes.len() > 32 * 1024 * 1024 {
            return Err(Error::Invalid);
        }
        Face::parse(bytes, 0).map_err(|_| Error::Font)?;
        self.0.push(bytes.to_vec());
        Ok(self.0.len() as u32)
    }
    fn face(&self, id: u32) -> Result<Face<'_>> {
        let raw = self.0.get(id.wrapping_sub(1) as usize).ok_or(Error::Font)?;
        Face::parse(raw, 0).map_err(|_| Error::Font)
    }
    pub fn advance(&self, id: u32, scalar: u32, size: u32) -> Result<u32> {
        if !(1..=32768).contains(&size) {
            return Err(Error::Invalid);
        }
        let f = self.face(id)?;
        let g = f
            .glyph_index(char::from_u32(scalar).ok_or(Error::Invalid)?)
            .ok_or(Error::MissingGlyph)?;
        let em = u32::from(f.units_per_em());
        Ok((u32::from(f.glyph_hor_advance(g).ok_or(Error::MissingGlyph)?) * size + em / 2) / em)
    }
}

pub enum Surface {
    Pixels {
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
    Letter(String),
}
impl Surface {
    pub fn new(width: usize, height: usize, vector: bool) -> Result<Self> {
        if vector {
            if (width, height) != (612, 792) {
                return Err(Error::Invalid);
            }
            Ok(Self::Letter(String::new()))
        } else if (1..=4096).contains(&width) && (1..=4096).contains(&height) {
            Ok(Self::Pixels {
                width,
                height,
                rgba: vec![255; width * height * 4],
            })
        } else {
            Err(Error::Invalid)
        }
    }
    pub fn finish(self) -> Vec<u8> {
        match self {
            Self::Letter(content) => pdf::document(content),
            Self::Pixels { rgba, .. } => rgba,
        }
    }
}

pub struct Painter<'a> {
    surface: &'a mut Surface,
    fonts: &'a Fonts,
    clip: Rect,
    limit: Rect,
    layers: &'a mut Layers,
    child: bool,
    mesh_budget: &'a mut usize,
    backend: &'a mut dyn Composite,
}
pub trait View {
    fn draw(&self, p: &mut Painter<'_>) -> Result<()>;
}
impl View for [Command] {
    fn draw(&self, p: &mut Painter<'_>) -> Result<()> {
        let mut commands = self.iter().peekable();
        while let Some(&[op, x, y, w, h, color, extra, reserved]) = commands.next() {
            if (30..=38).contains(&op) {
                p.layer([op, x, y, w, h, color, extra, reserved], &mut commands)?;
                continue;
            }
            if op == 39 {
                p.bitmap([op, x, y, w, h, color, extra, reserved], &mut commands)?;
                continue;
            }
            if op == 10 {
                vector::block([op, x, y, w, h, color, extra, reserved], &mut commands, p)?;
                continue;
            }
            if reserved != 0
                || (x as i32).unsigned_abs() > 524288
                || (y as i32).unsigned_abs() > 524288
            {
                return Err(Error::Invalid);
            }
            let (x, y) = (x as i32 as f32 / 64., y as i32 as f32 / 64.);
            match op {
                1 | 2 if w <= 524288 && h <= 524288 && extra == 0 => {
                    let r = [x, y, x + w as f32 / 64., y + h as f32 / 64.];
                    if op == 1 {
                        p.fill(r, color, None)
                    } else {
                        let [a, b, c, d] = p.limit;
                        p.clip = [r[0].max(a), r[1].max(b), r[2].min(c), r[3].min(d)];
                    }
                }
                4 => {
                    let mut parts = Vec::new();
                    let mut edge = [op, 0, 0, w, h, color, extra, 0];
                    let (mut sx, mut sy) = (x, y);
                    loop {
                        let [_, _, _, ex, ey, _, diameter, _] = edge;
                        if !(1..=8192).contains(&diameter)
                            || (ex as i32).unsigned_abs() > 524288
                            || (ey as i32).unsigned_abs() > 524288
                        {
                            return Err(Error::Invalid);
                        }
                        let (u, v) = (ex as i32 as f32 / 64., ey as i32 as f32 / 64.);
                        parts.push(Painter::segment(sx, sy, u, v, diameter as f32 / 128.)?);
                        let Some(&&next) = commands.peek() else { break };
                        if next[0] != 5 {
                            break;
                        }
                        if next[1] != ex || next[2] != ey || next[5] != color || next[7] != 0 {
                            return Err(Error::Invalid);
                        }
                        commands.next();
                        edge = next;
                        (sx, sy) = (u, v);
                    }
                    p.paint(parts[0].0, color, parts);
                }
                6 if (1..=32768).contains(&w) && extra > 0 && extra <= 65535 => p.outlined(
                    x,
                    y,
                    w as f32 / 64.,
                    {
                        let mut f = p.fonts.face(h)?;
                        text::regular(&mut f);
                        f
                    },
                    ttf_parser::GlyphId(extra as u16),
                    color,
                )?,
                3 if (1..=32768).contains(&w) => p.glyph(x, y, w as f32 / 64., h, extra, color)?,
                _ => return Err(Error::Invalid),
            }
        }
        Ok(())
    }
}
pub fn render(
    view: &[Command],
    fonts: &Fonts,
    width: usize,
    height: usize,
    vector: bool,
) -> Result<Vec<u8>> {
    Layers::default().render(view, fonts, width, height, vector)
}
#[derive(Default)]
struct Path {
    segments: Vec<Segment>,
    cursor: Point,
    start: Point,
    x: f32,
    y: f32,
    k: f32,
}
enum Segment {
    M(Point),
    L(Point, Point),
    C(Point, Point, Point, Point),
    Close(Point, Point),
}
impl Path {
    fn raster(self, [x, y, right, bottom]: Rect, mut emit: impl FnMut(usize, usize, f32)) {
        let mut mask = Rasterizer::new((right - x) as usize, (bottom - y) as usize);
        let local = |p: Point| point(p.x - x, p.y - y);
        for op in self.segments {
            match op {
                Segment::M(_) => (),
                Segment::L(a, b) | Segment::Close(a, b) => mask.draw_line(local(a), local(b)),
                Segment::C(a, b, c, d) => mask.draw_cubic(local(a), local(b), local(c), local(d)),
            }
        }
        mask.for_each_pixel_2d(|i, j, cov| {
            let (i, j) = (i as i32 + x as i32, j as i32 + y as i32);
            if i >= 0 && j >= 0 {
                emit(i as usize, j as usize, cov)
            }
        });
    }

    fn pt(&self, x: f32, y: f32) -> Point {
        point(self.x + x * self.k, self.y - y * self.k)
    }
}
impl OutlineBuilder for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.cursor = self.pt(x, y);
        self.start = self.cursor;
        self.segments.push(Segment::M(self.cursor))
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let q = self.pt(x, y);
        self.segments.push(Segment::L(self.cursor, q));
        self.cursor = q;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let q = self.pt(x1, y1);
        let b = self.pt(x, y);
        let c = |a: Point| point((a.x + 2. * q.x) / 3., (a.y + 2. * q.y) / 3.);
        self.segments
            .push(Segment::C(self.cursor, c(self.cursor), c(b), b));
        self.cursor = b;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let b = self.pt(x, y);
        self.segments
            .push(Segment::C(self.cursor, self.pt(x1, y1), self.pt(x2, y2), b));
        self.cursor = b;
    }
    fn close(&mut self) {
        self.segments.push(Segment::Close(self.cursor, self.start));
        self.cursor = self.start;
    }
}
impl Painter<'_> {
    // One closed contour avoids a darker cap where a translucent line ends.
    fn segment(x: f32, y: f32, u: f32, v: f32, r: f32) -> Result<(Rect, Path)> {
        let (dx, dy) = (u - x, v - y);
        if dx.abs().max(dy.abs()) > 2048. {
            return Err(Error::Invalid);
        }
        let len = (dx * dx + dy * dy).sqrt();
        let (a, b) = if len == 0. {
            (r, 0.)
        } else {
            (dx * r / len, dy * r / len)
        };
        let mut path = Path::default();
        let start = point(x - b, y + a);
        let mut last = start;
        path.segments.push(Segment::M(start));
        for (cx, cy, i, j) in [(u, v, a, b), (x, y, -a, -b)] {
            let q = |l: f32, t: f32| point(cx + l * i - t * j, cy + l * j + t * i);
            let k = 0.5522848;
            path.segments.push(Segment::L(last, q(0., 1.)));
            path.segments
                .push(Segment::C(q(0., 1.), q(k, 1.), q(1., k), q(1., 0.)));
            last = q(0., -1.);
            path.segments
                .push(Segment::C(q(1., 0.), q(1., -k), q(k, -1.), last));
        }
        path.segments.push(Segment::Close(last, start));
        let bounds = [
            (x.min(u) - r).floor() - 1.,
            (y.min(v) - r).floor() - 1.,
            (x.max(u) + r).ceil() + 1.,
            (y.max(v) + r).ceil() + 1.,
        ];
        Ok((bounds, path))
    }
    fn glyph(&mut self, x: f32, y: f32, size: f32, id: u32, scalar: u32, color: u32) -> Result<()> {
        let font = self.fonts.face(id)?;
        let ch = char::from_u32(scalar).ok_or(Error::Invalid)?;
        let glyph = font.glyph_index(ch).ok_or(Error::MissingGlyph)?;
        if ch.is_whitespace() {
            return Ok(());
        }
        self.outlined(x, y, size, font, glyph, color)
    }
    fn outlined(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        font: Face<'_>,
        glyph: ttf_parser::GlyphId,
        color: u32,
    ) -> Result<()> {
        if glyph.0 >= font.number_of_glyphs() {
            return Err(Error::Invalid);
        }
        let k = size / font.units_per_em() as f32;
        let mut path = Path {
            x,
            y,
            k,
            ..Path::default()
        };
        let b = font
            .outline_glyph(glyph, &mut path)
            .ok_or(Error::MissingGlyph)?;
        let r = [
            (x + k * b.x_min as f32).floor() - 1.,
            (y - k * b.y_max as f32).floor() - 1.,
            (x + k * b.x_max as f32).ceil() + 1.,
            (y - k * b.y_min as f32).ceil() + 1.,
        ];
        if r[2] - r[0] > 2048. || r[3] - r[1] > 2048. {
            return Err(Error::Invalid);
        }
        self.fill(r, color, Some(path));
        Ok(())
    }
    fn fill(&mut self, r: Rect, color: u32, path: Option<Path>) {
        self.paint(r, color, path.into_iter().map(|path| (r, path)).collect())
    }
    fn paint(&mut self, r: Rect, color: u32, parts: Vec<(Rect, Path)>) {
        let [x, y, right, bottom] = r;
        let [l, t, h, v] = self.clip;
        let [red, green, blue, a] = color.to_be_bytes();
        if self.limit[0] >= 0.
            && matches!(self.surface, Surface::Pixels { .. })
            && (right.ceil() <= l || bottom.ceil() <= t || x.floor() >= h || y.floor() >= v)
        {
            return;
        }
        match self.surface {
            Surface::Letter(s) => {
                let _ = writeln!(
                    s,
                    "q {l} {t} {} {} re W n /A{a} gs {:.6} {:.6} {:.6} rg",
                    h - l,
                    v - t,
                    red as f32 / 255.,
                    green as f32 / 255.,
                    blue as f32 / 255.
                );
                // Same winding for every capsule, including reversals. Nonzero fill once.
                if !parts.is_empty() {
                    for op in parts.into_iter().flat_map(|(_, path)| path.segments) {
                        let _ = match op {
                            Segment::M(p) => writeln!(s, "{:.4} {:.4} m", p.x, p.y),
                            Segment::L(_, p) => writeln!(s, "{:.4} {:.4} l", p.x, p.y),
                            Segment::C(_, u, w, p) => writeln!(
                                s,
                                "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} c",
                                u.x, u.y, w.x, w.y, p.x, p.y
                            ),
                            Segment::Close(..) => writeln!(s, "h"),
                        };
                    }
                } else {
                    let _ = writeln!(s, "{x} {y} {} {} re", right - x, bottom - y);
                }
                s.push_str("f Q\n")
            }
            Surface::Pixels {
                width,
                height,
                rgba,
            } => {
                // Interior pixels of an opaque, aligned rectangle need no coverage calculation.
                if parts.is_empty()
                    && a == 255
                    && [x, y, right, bottom, l, t, h, v]
                        .iter()
                        .all(|q| q.fract() == 0.)
                {
                    let left = (x.max(l) as usize).min(*width);
                    let end = (right.min(h) as usize).min(*width);
                    if left < end {
                        for row in y.max(t) as usize..(bottom.min(v) as usize).min(*height) {
                            for px in rgba[(row * *width + left) * 4..(row * *width + end) * 4]
                                .chunks_exact_mut(4)
                            {
                                px.copy_from_slice(&color.to_be_bytes());
                            }
                        }
                    }
                    return;
                }
                let mut blend = |i: usize, j: usize, coverage: f32| {
                    if i >= *width || j >= *height {
                        return;
                    }
                    let (cx, cy) = (i as f32 + 0.5, j as f32 + 0.5);
                    if cx < l || cy < t || cx >= h || cy >= v {
                        return;
                    }
                    let alpha = (a as f32 * coverage.clamp(0., 1.)).round() as u32;
                    let offset = 4 * (j * *width + i);
                    for (ch, src) in [red, green, blue, 255].into_iter().enumerate() {
                        let dst = &mut rgba[offset + ch];
                        *dst =
                            ((src as u32 * alpha + *dst as u32 * (255 - alpha) + 127) / 255) as u8;
                    }
                };
                if parts.len() == 1 {
                    let (rect, path) = parts.into_iter().next().unwrap();
                    path.raster(rect, blend);
                } else if !parts.is_empty() {
                    // Resolve coverage before blending. Keep each segment's raster local,
                    // and bound the single-channel union by the visible stroke extent.
                    let (mut left, mut top, mut end, mut bottom) = (*width, *height, 0, 0);
                    for &([x, y, u, v], _) in &parts {
                        left = left.min(x as usize);
                        top = top.min(y as usize);
                        end = end.max((u as usize).min(*width));
                        bottom = bottom.max((v as usize).min(*height));
                    }
                    if left >= end || top >= bottom {
                        return;
                    }
                    let stride = end - left;
                    let mut union = vec![0u8; stride * (bottom - top)];
                    for (rect, path) in parts {
                        path.raster(rect, |i, j, cov| {
                            if i >= left && i < end && j >= top && j < bottom {
                                let slot = &mut union[(j - top) * stride + i - left];
                                *slot = (*slot).max((cov * 255.).round() as u8);
                            }
                        });
                    }
                    for (index, cov) in union.into_iter().enumerate() {
                        if cov > 0 {
                            blend(
                                left + index % stride,
                                top + index / stride,
                                cov as f32 / 255.,
                            )
                        }
                    }
                } else {
                    for j in y.floor() as usize..(bottom.ceil() as usize).min(*height) {
                        for i in x.floor() as usize..(right.ceil() as usize).min(*width) {
                            let overlap =
                                |i: usize, a: f32, b: f32| b.min(i as f32 + 1.) - a.max(i as f32);
                            blend(i, j, overlap(i, x, right) * overlap(j, y, bottom))
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RED: Command = [1, 0, 0, 128, 128, 0xff000080, 0, 0];
    #[test]
    fn clip_and_opacity() {
        let pixels = render(
            &[[2, 64, 0, 64, 64, 0, 0, 0], RED],
            &Fonts::default(),
            2,
            2,
            false,
        )
        .unwrap();
        assert_eq!(
            pixels,
            [255, 255, 255, 255, 255, 127, 127, 255, 255, 255, 255, 255, 255, 255, 255, 255]
        );
    }
    #[test]
    fn bad_inputs() {
        let mut f = Fonts::default();
        assert_eq!(f.insert(b"broken"), Err(Error::Font));
        assert_eq!(render(&[RED], &f, 0, 1, false), Err(Error::Invalid));
        assert_eq!(render(&[[9; 8]], &f, 1, 1, false), Err(Error::Invalid));
        assert_eq!(render(&[RED], &f, 1, 1, true), Err(Error::Invalid));
    }
    #[test]
    fn letter_vectors() {
        let data =
            String::from_utf8(render(&[RED], &Fonts::default(), 612, 792, true).unwrap()).unwrap();
        assert!(
            data.contains("0 0 2 2 re") && data.contains("612 792") && data.ends_with("%%EOF\n")
        )
    }
}

#[cfg(test)]
mod segment_contract {
    use super::*;

    #[test]
    fn public_round_segment_and_dot() {
        let line = [4, 128, 128, 640, 128, 0xff0000ff, 128, 0];
        let dot = [4, 384, 384, 384, 384, 0x0000ffff, 192, 0];
        let fonts = Fonts::default();
        let rgba = render(&[line, dot], &fonts, 12, 9, false).unwrap();
        for x in 2..10 {
            let i = (24 + x) * 4;
            assert_eq!(&rgba[i..i + 4], &[255, 0, 0, 255]);
        }
        assert_eq!(&rgba[312..316], &[0, 0, 255, 255]);
        assert_eq!(&rgba[..4], &[255; 4]);
        let pdf = render(&[line, dot], &fonts, 612, 792, true).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        for width in [0, 8193] {
            let mut bad = line;
            bad[6] = width;
            assert_eq!(render(&[bad], &fonts, 12, 9, false), Err(Error::Invalid));
        }
    }
}

#[cfg(test)]
mod translucent_contract {
    use super::*;
    #[test]
    fn continuous_marker_has_one_opacity() {
        let segment = |x: u32, end: u32| [4, x * 64, 384, end * 64, 384, 0xf39b0050, 384, 0];
        let mut batch = [
            segment(4, 15),
            segment(15, 16),
            segment(16, 26),
            segment(26, 9),
        ];
        let old = render(&batch, &Fonts::default(), 32, 12, false).unwrap();
        assert!(old[(6 * 32 + 15) * 4 + 2] < 175);
        for edge in &mut batch[1..] {
            edge[0] = 5;
        }
        let pixels = render(&batch, &Fonts::default(), 32, 12, false).unwrap();
        let pixel = |x: usize| &pixels[(6 * 32 + x) * 4..(6 * 32 + x + 1) * 4];
        assert_eq!(pixel(5), &[251, 224, 175, 255]);
        for x in 6..26 {
            assert_eq!(pixel(x), pixel(5), "dark spot at x={x}");
        }
        let pdf = render(&batch, &Fonts::default(), 612, 792, true).unwrap();
        assert_eq!(String::from_utf8_lossy(&pdf).matches("/A80 gs").count(), 1);
        let invalid = |list: &[Command]| {
            assert_eq!(
                render(list, &Fonts::default(), 32, 12, false),
                Err(Error::Invalid)
            )
        };
        invalid(&batch[1..]);
        for field in [1, 2, 5, 7] {
            let mut bad = batch;
            bad[1][field] += 1;
            invalid(&bad);
        }
        // Retracing the same fractional edge must also leave its antialiasing intact.
        let mut edge = segment(4, 26);
        edge[2] += 24;
        edge[4] += 24;
        let mut back = edge;
        back[0] = 5;
        back.swap(1, 3);
        let raster = |cmds: &[Command]| render(cmds, &Fonts::default(), 32, 12, false).unwrap();
        assert_eq!(raster(&[edge]), raster(&[edge, back]));
    }
}
