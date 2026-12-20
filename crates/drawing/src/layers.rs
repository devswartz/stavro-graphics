mod mesh;
use super::{Command, Error::Invalid, Fonts, Painter, Result, Surface, View};
use std::rc::Rc;
type Image = Texture;
impl Texture {
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }
}
pub struct Batch {
    pub texture: Rc<Texture>,
    // Validated x,y,u,v in pixel units followed by light and opacity in 0..255.
    pub vertices: Vec<[f32; 6]>,
}
pub trait Composite {
    fn enabled(&self) -> bool {
        false
    }
    // Return a replacement only on success. Input, clip and textures are borrowed.
    fn compose(
        &mut self,
        _size: (usize, usize),
        _rgba: &[u8],
        _clip: [f32; 4],
        _batches: &[Batch],
    ) -> Option<Vec<u8>> {
        None
    }
}
impl Composite for () {}

pub struct Texture {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
    opaque: bool,
}
#[derive(Default, Clone)]
pub struct Layers {
    slots: [Option<Rc<Image>>; 16],
}
impl Layers {
    /// Validate a final mesh pass with the portable coverage rules, without shading.
    pub fn mesh_tail(
        &self,
        ops: &[Command],
        width: usize,
        height: usize,
        clip: [f32; 4],
    ) -> Result<Vec<Batch>> {
        if ops.is_empty() || ops.len() > 8192 || width > 4096 || height > 4096 {
            return Err(Invalid);
        }
        let mut batches: Vec<Batch> = Vec::new();
        let mut surface = Surface::Pixels {
            width,
            height,
            rgba: Vec::new(),
        };
        let mut budget = 32_000_000;
        for chunk in ops.chunks(4) {
            let [[38, slot, 1, 0, 0, 0, 0, 0], a, b, c] = chunk else {
                return Err(Invalid);
            };
            let img = self.slots[index(*slot)?].as_ref().ok_or(Invalid)?;
            if !img.opaque {
                return Err(Invalid);
            }
            let tri = [
                mesh::vertex(img, *a)?,
                mesh::vertex(img, *b)?,
                mesh::vertex(img, *c)?,
            ];
            mesh::triangle(&mut surface, clip, img, tri, &mut budget, false)?;
            if !batches.last().is_some_and(|b| Rc::ptr_eq(&b.texture, img)) {
                batches.push(Batch {
                    texture: img.clone(),
                    vertices: vec![],
                })
            }
            for v in tri {
                batches
                    .last_mut()
                    .unwrap()
                    .vertices
                    .push(std::array::from_fn(|k| {
                        v[k] as f32 / if k < 4 { 64. } else { 1. }
                    }));
            }
        }
        Ok(batches)
    }

    // Each disjoint pass starts from the same immutable layer handles.
    // Commit only after every region succeeds, including clip resets.
    pub fn repaint(
        &mut self,
        ops: &[Command],
        fonts: &Fonts,
        width: usize,
        height: usize,
        pixels: Vec<u8>,
        regions: &[super::damage::Region],
    ) -> Result<Vec<u8>> {
        if ops.is_empty()
            || ops.len() > 8192
            || width > 4096
            || height > 4096
            || pixels.len() != 4 * width * height
        {
            return Err(Invalid);
        }
        let mut surface = Surface::Pixels {
            width,
            height,
            rgba: pixels,
        };
        let mut completed = None;
        for &[l, t, r, b] in regions {
            if r > width as u32 || b > height as u32 || l >= r || t >= b {
                return Err(Invalid);
            }
            if let Surface::Pixels { rgba, .. } = &mut surface {
                for y in t as usize..b as usize {
                    rgba[4 * (y * width + l as usize)..4 * (y * width + r as usize)].fill(255)
                }
            }
            let limit = [l as f32, t as f32, r as f32, b as f32];
            let mut staged = self.clone();
            ops.draw(&mut Painter {
                surface: &mut surface,
                fonts,
                clip: limit,
                limit,
                layers: &mut staged,
                child: false,
                mesh_budget: &mut 32_000_000,
                backend: &mut (),
            })?;
            completed = Some(staged);
        }
        if let Some(layers) = completed {
            *self = layers
        }
        Ok(surface.finish())
    }
    pub fn render(
        &mut self,
        view: &[Command],
        fonts: &Fonts,
        width: usize,
        height: usize,
        vector: bool,
    ) -> Result<Vec<u8>> {
        self.render_with(view, fonts, width, height, vector, &mut ())
    }
    pub fn render_with(
        &mut self,
        view: &[Command],
        fonts: &Fonts,
        width: usize,
        height: usize,
        vector: bool,
        backend: &mut dyn Composite,
    ) -> Result<Vec<u8>> {
        if view.is_empty() || view.len() > 8192 {
            return Err(Invalid);
        }
        let mut surface = Surface::new(width, height, vector)?;
        // Copy only handles. The underlying immutable allocations survive moves.
        let mut staged = self.clone();
        view.draw(&mut Painter {
            surface: &mut surface,
            fonts,
            limit: [-1e9, -1e9, 1e9, 1e9],
            clip: [0., 0., width as f32, height as f32],
            layers: &mut staged,
            child: false,
            mesh_budget: &mut 32_000_000,
            backend,
        })?;
        *self = staged;
        Ok(surface.finish())
    }
}
fn index(id: u32) -> Result<usize> {
    if !(1..=16).contains(&id) {
        return Err(Invalid);
    }
    Ok(id as usize - 1)
}
impl Painter<'_> {
    pub(super) fn layer<'a>(
        &mut self,
        cmd: Command,
        commands: &mut std::iter::Peekable<impl Iterator<Item = &'a Command>>,
    ) -> Result<()> {
        if !matches!(self.surface, Surface::Pixels { .. }) {
            return Err(Invalid);
        }
        match cmd {
            [30 | 31, slot, w, h, n, transparent, 0, 0]
                if !self.child && (1..=4096).contains(&w) && (1..=4096).contains(&h) =>
            {
                let id = index(slot)?;
                let (w, h) = (w as usize, h as usize);
                let bytes: usize = self
                    .layers
                    .slots
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| {
                        if i == id {
                            None
                        } else {
                            v.as_ref().map(|v| v.pixels.len())
                        }
                    })
                    .sum();
                if bytes + 4 * w * h > 64 * 1024 * 1024 {
                    return Err(Invalid);
                }
                let pixels = if cmd[0] == 30 {
                    if n != 0 || transparent != 0 || w * h > 65528 {
                        return Err(Invalid);
                    }
                    let mut v = Vec::with_capacity(4 * w * h);
                    for _ in 0..(w * h).div_ceil(8) {
                        for &c in commands.next().ok_or(Invalid)? {
                            if v.len() == 4 * w * h {
                                if c != 0 {
                                    return Err(Invalid);
                                }
                                continue;
                            }
                            let [r, g, b, a] = c.to_be_bytes();
                            let pm = |v: u8| ((v as u32 * a as u32 + 127) / 255) as u8;
                            v.extend_from_slice(&[pm(r), pm(g), pm(b), a]);
                        }
                    }
                    v
                } else {
                    if !(1..=8191).contains(&n) || transparent > 1 {
                        return Err(Invalid);
                    }
                    let ops: Vec<_> = commands.take(n as usize).copied().collect();
                    if ops.len() != n as usize {
                        return Err(Invalid);
                    }
                    let mut surface = Surface::new(w, h, false)?;
                    if transparent == 1 {
                        if let Surface::Pixels { rgba, .. } = &mut surface {
                            rgba.fill(0)
                        }
                    }
                    ops.draw(&mut Painter {
                        surface: &mut surface,
                        fonts: self.fonts,
                        limit: [-1e9, -1e9, 1e9, 1e9],
                        clip: [0., 0., w as f32, h as f32],
                        layers: self.layers,
                        child: true,
                        mesh_budget: self.mesh_budget,
                        backend: &mut (),
                    })?;
                    surface.finish()
                };
                self.layers.slots[id] = Some(Rc::new(Texture {
                    w,
                    h,
                    opaque: pixels.chunks_exact(4).all(|p| p[3] == 255),
                    pixels,
                }));
                Ok(())
            }
            [34, slot, 0, 0, 0, 0, 0, 0] if !self.child => {
                self.layers.slots[index(slot)?] = None;
                Ok(())
            }
            [32, x, y, w, h, 0, 0, 0] => {
                self.composite(*commands.next().ok_or(Invalid)?, Some([x, y, w, h]))
            }
            [38, slot, count, 0, 0, 0, 0, 0] if (1..=2730).contains(&count) => {
                let mut batches = Vec::new();
                let (mut slot, mut count) = (slot, count);
                let accelerate = self.backend.enabled();
                loop {
                    let img = self.layers.slots[index(slot)?].as_ref().ok_or(Invalid)?;
                    let mut next = || mesh::vertex(img, *commands.next().ok_or(Invalid)?);
                    let mut vertices = Vec::new();
                    for _ in 0..count {
                        let tri = [next()?, next()?, next()?];
                        // Check exact covered-pixel cost even if a backend draws the batch.
                        mesh::triangle(
                            self.surface,
                            self.clip,
                            img,
                            tri,
                            self.mesh_budget,
                            !accelerate,
                        )?;
                        if accelerate {
                            vertices.extend(tri.map(|v| {
                                std::array::from_fn(|k| v[k] as f32 / if k < 4 { 64. } else { 1. })
                            }));
                        }
                    }
                    if !accelerate {
                        return Ok(());
                    }
                    batches.push(Batch {
                        texture: img.clone(),
                        vertices,
                    });
                    if let Some(&&[38, s, n @ 1..=2730, 0, 0, 0, 0, 0]) = commands.peek() {
                        commands.next();
                        slot = s;
                        count = n;
                    } else {
                        break;
                    }
                }
                if let Surface::Pixels {
                    width,
                    height,
                    rgba,
                } = self.surface
                {
                    if let Some(out) = self
                        .backend
                        .compose((*width, *height), rgba, self.clip, &batches)
                        .filter(|v| v.len() == rgba.len())
                    {
                        *rgba = out;
                        return Ok(());
                    }
                }
                // No partial output on device loss. Replay validated fixed-point data.
                let mut checked = usize::MAX;
                for batch in batches {
                    for v in batch.vertices.chunks_exact(3) {
                        let tri = std::array::from_fn(|i| {
                            std::array::from_fn(|k| (v[i][k] * if k < 4 { 64. } else { 1. }) as i64)
                        });
                        mesh::triangle(
                            self.surface,
                            self.clip,
                            &batch.texture,
                            tri,
                            &mut checked,
                            true,
                        )?;
                    }
                }
                Ok(())
            }
            [33, ..] | [35..=37, ..] => self.composite(cmd, None),
            _ => Err(Invalid),
        }
    }
    fn composite(
        &mut self,
        [op, id, x, y, w, h, alpha, radius]: Command,
        crop: Option<[u32; 4]>,
    ) -> Result<()> {
        if !(1..=8192).contains(&w)
            || !(1..=8192).contains(&h)
            || radius > w.min(h) / 2
            || alpha > 255
        {
            return Err(Invalid);
        }
        let shadow = op == 35 || op == 37;
        let src = if shadow && crop.is_none() && id <= 128 {
            None
        } else if op == 33 || op == 36 {
            Some(self.layers.slots[index(id)?].as_ref().ok_or(Invalid)?)
        } else {
            return Err(Invalid);
        };
        let [sx, sy, sw, sh] = if let Some(img) = src {
            let rect = crop.unwrap_or([0, 0, img.w as u32, img.h as u32]);
            let [a, b, c, d] = rect;
            if c == 0
                || d == 0
                || a.saturating_add(c) > img.w as u32
                || b.saturating_add(d) > img.h as u32
            {
                return Err(Invalid);
            }
            rect
        } else {
            [0; 4]
        };
        let Surface::Pixels {
            width,
            height,
            rgba,
        } = self.surface
        else {
            return Err(Invalid);
        };
        let unit = if op >= 36 { 64. } else { 1. };
        let (x, y, w, h) = (
            x as i32 as f64 / unit,
            y as i32 as f64 / unit,
            w as f64,
            h as f64,
        );
        let [l, t, right, bottom] = self.clip.map(f64::from);
        if let Some(img) = src {
            if self.backend.enabled()
                && crop.is_none()
                && img.opaque
                && alpha == 255
                && radius == 0
                && (w != sw as f64 || h != sh as f64)
                && x.fract() == 0.
                && y.fract() == 0.
            {
                let vertices = [(0., 0.), (1., 0.), (0., 1.), (0., 1.), (1., 0.), (1., 1.)]
                    .map(|(a, b)| {
                        [
                            (x + w * a) as f32,
                            (y + h * b) as f32,
                            sw as f32 * a as f32,
                            sh as f32 * b as f32,
                            255.,
                            255.,
                        ]
                    })
                    .to_vec();
                let batch = Batch {
                    texture: img.clone(),
                    vertices,
                };
                if let Some(out) = self
                    .backend
                    .compose((*width, *height), rgba, self.clip, &[batch])
                    .filter(|v| v.len() == rgba.len())
                {
                    *rgba = out;
                    return Ok(());
                }
            }
        }
        // One-to-one opaque translations can copy entire scanlines. Interpolate
        // only horizontal neighbors for fractional motion, including both edges.
        if let Some(img) = src {
            if img.opaque
                && alpha == 255
                && radius == 0
                && w == sw as f64
                && h == sh as f64
                && y.fract() == 0.
                && x >= l.max(0.)
                && y >= t.max(0.)
                && x + w <= right.min(*width as f64)
                && y + h <= bottom.min(*height as f64)
            {
                let frac = (x.fract() * 64.) as u32;
                let len = sw as usize * 4;
                for row in 0..sh as usize {
                    let a = ((sy as usize + row) * img.w + sx as usize) * 4;
                    let b = ((y as usize + row) * *width + x as usize) * 4;
                    let input = &img.pixels[a..a + len];
                    let dst = &mut rgba[b..];
                    if frac == 0 {
                        dst[..len].copy_from_slice(input);
                        continue;
                    }
                    let mix =
                        |a: u8, b: u8| ((a as u32 * frac + b as u32 * (64 - frac) + 32) >> 6) as u8;
                    for c in 0..4 {
                        dst[c] = mix(dst[c], input[c]);
                        dst[len + c] = mix(input[len - 4 + c], dst[len + c]);
                    }
                    for ((out, &a), &b) in dst[4..len].iter_mut().zip(input).zip(&input[4..]) {
                        *out = mix(a, b)
                    }
                }
                return Ok(());
            }

            // Integer-aligned rectangles have full coverage at every included
            // pixel center. Reuse the horizontal filter across clipped rows.
            if img.opaque && alpha == 255 && radius == 0 && x.fract() == 0. && y.fract() == 0. {
                let first = x.max((l - 0.5).ceil()) as usize;
                let end = ((x + w).min((right - 0.5).ceil()) as usize).min(*width);
                let top = y.max((t - 0.5).ceil()) as usize;
                let limit = ((y + h).min((bottom - 0.5).ceil()) as usize).min(*height);
                if first >= end || top >= limit {
                    return Ok(());
                }
                let taps = |i: usize, origin: f64, size: f64, offset: u32, len: u32| {
                    let p = ((i as f64 + 0.5 - origin) * len as f64 / size - 0.5)
                        .clamp(0., (len - 1) as f64)
                        + offset as f64;
                    let a = p as usize;
                    (a, (a + 1).min((offset + len - 1) as usize), p - a as f64)
                };
                let columns: Vec<_> = (first..end).map(|i| taps(i, x, w, sx, sw)).collect();
                let pixels = img.pixels.as_chunks::<4>().0;
                let row = |j: usize| &pixels[j * img.w..(j + 1) * img.w];
                for j in top..limit {
                    let (b, d, g) = taps(j, y, h, sy, sh);
                    let (upper, lower) = (row(b), row(d));
                    let out = &mut rgba[4 * (j * *width + first)..4 * (j * *width + end)];
                    for (pixel, &(a, c, f)) in out.chunks_exact_mut(4).zip(&columns) {
                        // A constant neighborhood is invariant under bilinear sampling.
                        let (tl, tr, bl, br) = (upper[a], upper[c], lower[a], lower[c]);
                        if tl == tr && tl == bl && tl == br {
                            pixel.copy_from_slice(&tl);
                            continue;
                        }
                        let filter = |n: usize| {
                            let mix =
                                |left: u8, right: u8| left as f64 * (1. - f) + right as f64 * f;
                            mix(tl[n], tr[n]) * (1. - g) + mix(bl[n], br[n]) * g
                        };
                        // Keep even the tiny floating-point alpha residue at half ties.
                        let remain = 1. - filter(3) / 255.;
                        for n in 0..3 {
                            pixel[n] = byte(filter(n) + pixel[n] as f64 * remain)
                        }
                        pixel[3] = 255;
                    }
                }
                return Ok(());
            }
        }
        let blur = if shadow { id as f64 } else { 0. };
        let radius = radius as f64;
        for j in (y - blur).max(t).floor() as usize
            ..((y + h + blur).min(bottom).ceil() as usize).min(*height)
        {
            let v = j as f64 + 0.5 - y;
            if j as f64 + 0.5 < t || j as f64 + 0.5 >= bottom {
                continue;
            }
            let dy = (v - h * 0.5).abs() - h * 0.5 + radius;
            let start = (x - blur).floor().max((l - 0.5).ceil()) as usize;
            let stop = (((x + w + blur).ceil().min((right - 0.5).ceil())) as usize).min(*width);
            if start >= stop {
                continue;
            }
            // Batch only the fully covered interior. Keep the distance filter
            // for every pixel in the penumbra and around rounded corners.
            let inset = radius + blur.max(0.5);
            let left = start.max((x + inset - 0.5).ceil() as usize);
            let right = stop.min((x + w - inset + 0.5).floor() as usize);
            let (a, b) = if shadow && dy <= -blur.max(0.5) && left < right {
                darken(
                    &mut rgba[4 * (j * *width + left)..4 * (j * *width + right)],
                    alpha,
                );
                (left, right)
            } else {
                (stop, stop)
            };
            for i in (start..a).chain(b..stop) {
                let u = i as f64 + 0.5 - x;
                let dx = (u - w * 0.5).abs() - w * 0.5 + radius;
                let dist =
                    dx.max(dy).min(0.) + (dx.max(0.).powi(2) + dy.max(0.).powi(2)).sqrt() - radius;
                let mask = if blur > 0. {
                    let f = (0.5 - dist / (2. * blur)).clamp(0., 1.);
                    f * f * (3. - 2. * f)
                } else {
                    (0.5 - dist).clamp(0., 1.)
                };
                if mask == 0. {
                    continue;
                }
                let mut sample = [0., 0., 0., 255.];
                if let Some(img) = src {
                    let px = (u * sw as f64 / w - 0.5).clamp(0., (sw - 1) as f64) + sx as f64;
                    let py = (v * sh as f64 / h - 0.5).clamp(0., (sh - 1) as f64) + sy as f64;
                    let (a, b) = (px as usize, py as usize);
                    let (f, g) = (px.fract(), py.fract());
                    let c = (a + 1).min((sx + sw - 1) as usize);
                    let d = (b + 1).min((sy + sh - 1) as usize);
                    for (n, val) in sample.iter_mut().enumerate() {
                        let at = |x: usize, y: usize| img.pixels[4 * (y * img.w + x) + n] as f64;
                        *val = (at(a, b) * (1. - f) + at(c, b) * f) * (1. - g)
                            + (at(a, d) * (1. - f) + at(c, d) * f) * g;
                    }
                }
                let k = mask * alpha as f64 / 255.;
                let remain = 1. - k * sample[3] / 255.;
                for n in 0..4 {
                    let dst = &mut rgba[4 * (j * *width + i) + n];
                    *dst = byte(sample[n] * k + *dst as f64 * remain);
                }
            }
        }
        Ok(())
    }
}

// Saturating round-to-nearest for nonnegative channels. Guard the one
// predecessor of 0.5 that would round up when adding 0.5 in binary64.
fn byte(value: f64) -> u8 {
    if value < 0.5 {
        0
    } else {
        (value + 0.5) as u8
    }
}

fn darken(span: &mut [u8], alpha: u32) {
    for px in span.chunks_exact_mut(4) {
        for ch in px.iter_mut() {
            *ch = ((*ch as u32 * (255 - alpha) + 127) / 255) as u8
        }
        px[3] += alpha as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optimized_spans_match_general_sampler() {
        let draw = |ops: &[Command], opaque: bool| {
            let mut layers = Layers::default();
            layers.slots[0] = Some(Rc::new(Texture {
                w: 16,
                h: 12,
                opaque,
                pixels: (0u32..192)
                    .flat_map(|i| [i as u8, (i * 73) as u8, (i * 47) as u8, 255])
                    .collect(),
            }));
            layers
                .render(ops, &Fonts::default(), 24, 20, false)
                .unwrap()
        };
        let compare = |ops: &[Command]| assert_eq!(draw(ops, true), draw(ops, false));
        for (w, h) in [(20, 15), (7, 9), (23, 17), (1, 1)] {
            compare(&[[33, 1, 0, 0, w, h, 255, 0]]);
            compare(&[
                [2, 96, 70, 520, 604, 0, 0, 0],
                [32, 1, 2, 12, 8, 0, 0, 0],
                [33, 1, (-3i32) as u32, 1, w, h, 255, 0],
            ]);
        }
        // Non-translated triangle reaching the clamped texture boundaries.
        compare(&[
            [38, 1, 1, 0, 0, 0, 0, 0],
            [0, 0, 1024, 768, 255, 255, 0, 0],
            [19, 1190, 1024, 0, 255, 255, 0, 0],
            [1450, 8, 0, 768, 255, 255, 0, 0],
        ]);
        for (light, alpha) in [(0, 52), (255, 255), (180, 42)] {
            compare(&[
                [38, 1, 1, 0, 0, 0, 0, 0],
                [64, 64, 0, 0, light, alpha, 0, 0],
                [64, 832, 0, 768, light, alpha, 0, 0],
                [1088, 64, 1024, 0, light, alpha, 0, 0],
            ]);
        }
    }
    #[test]
    fn shadow_rounding() {
        for a in 0..=255u32 {
            for c in 0..=255u8 {
                let mut px = [c; 4];
                darken(&mut px, a);
                let k = a as f64 / 255.;
                let dst = c as f64 * (1. - k * 255. / 255.);
                assert_eq!(px[0], dst.round() as u8);
                assert_eq!(px[3], (k * 255. + dst).round() as u8);
                assert_eq!(byte(dst), dst.round() as u8);
            }
        }
    }
}
