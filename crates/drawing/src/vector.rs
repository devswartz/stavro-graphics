use super::{Command, Error::Invalid, Painter, Result, Surface};
use std::fmt::Write;
#[derive(Clone, Copy, Default, PartialEq)]
struct P(f64, f64);
impl P {
    fn add(self, b: P) -> P {
        P(self.0 + b.0, self.1 + b.1)
    }
    fn sub(self, b: P) -> P {
        P(self.0 - b.0, self.1 - b.1)
    }
    fn mul(self, k: f64) -> P {
        P(self.0 * k, self.1 * k)
    }
    fn perp(self) -> P {
        P(-self.1, self.0)
    }
    fn dot(self, b: P) -> f64 {
        self.0 * b.0 + self.1 * b.1
    }
    fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    fn apply(self, b: P) -> P {
        self.mul(b.0).add(self.perp().mul(b.1))
    }
}
type Paths = Vec<Vec<P>>;
fn arc(c: P, r: P, a: f64, sweep: f64, scale: f64) -> Vec<P> {
    let n = (sweep.abs() * (r.0.max(r.1) * scale * 3.).sqrt())
        .ceil()
        .clamp(4., 1024.) as usize;
    (0..=n)
        .map(|i| {
            let t = a + sweep * i as f64 / n as f64;
            c.add(P(r.0 * t.cos(), r.1 * t.sin()))
        })
        .collect()
}
fn disk(out: &mut Paths, c: P, r: f64) {
    out.push(arc(c, P(r, r), 0., std::f64::consts::TAU, 1.))
}
fn polygon(out: &mut Paths, mut v: Vec<P>) {
    if v.windows(2).map(|p| p[0].perp().dot(p[1])).sum::<f64>() + v.last().unwrap().perp().dot(v[0])
        < 0.
    {
        v.reverse()
    }
    out.push(v)
}
fn stroke(paths: Paths, r: f64, cap: u32, join: u32, on: f64, off: f64) -> Result<Paths> {
    let mut out = vec![];
    for mut line in paths {
        line.dedup();
        if line.len() < 2 {
            continue;
        }
        let closed = line.first() == line.last();
        let mut runs = vec![];
        if on > 0. {
            let mut phase = 0.;
            let mut run = vec![];
            for edge in line.windows(2) {
                let v = edge[1].sub(edge[0]);
                let n = v.len();
                let mut t = 0.;
                while t < n {
                    let painting = phase < on;
                    let stop = if painting { on } else { on + off };
                    let d = (stop - phase).min(n - t);
                    if painting {
                        if run.is_empty() {
                            run.push(edge[0].add(v.mul(t / n)))
                        }
                        run.push(if t + d >= n {
                            edge[1]
                        } else {
                            edge[0].add(v.mul((t + d) / n))
                        });
                    }
                    t += d;
                    phase += d;
                    if phase >= stop - 1e-9 {
                        if painting {
                            runs.push(std::mem::take(&mut run));
                            phase = on
                        } else {
                            phase = 0.
                        }
                    }
                    if runs.len() > 8192 {
                        return Err(Invalid);
                    }
                }
            }
            if !run.is_empty() {
                runs.push(run)
            }
            if closed && runs.len() > 1 && runs.last().unwrap().last() == runs[0].first() {
                let mut tail = runs.pop().unwrap();
                tail.pop();
                tail.append(&mut runs[0]);
                runs[0] = tail;
            }
        } else {
            runs.push(line)
        }
        for mut run in runs {
            run.dedup();
            if run.len() < 2 {
                continue;
            }
            let closed = run.first() == run.last();
            let last = run.len() - 1;
            let unit = |a: P, b: P| {
                let v = b.sub(a);
                v.mul(r / v.len())
            };
            for i in 0..last {
                let (a, b) = (run[i], run[i + 1]);
                let d = unit(a, b);
                let h = d.perp();
                let start = if !closed && i == 0 && cap == 2 {
                    a.sub(d)
                } else {
                    a
                };
                let end = if !closed && i + 1 == last && cap == 2 {
                    b.add(d)
                } else {
                    b
                };
                polygon(
                    &mut out,
                    vec![start.add(h), start.sub(h), end.sub(h), end.add(h)],
                );
                if !closed && cap == 1 {
                    if i == 0 {
                        disk(&mut out, a, r)
                    }
                    if i + 1 == last {
                        disk(&mut out, b, r)
                    }
                }
                if i > 0 || closed {
                    let prev = unit(run[if i == 0 { last - 1 } else { i - 1 }], a).perp();
                    if join == 1 {
                        disk(&mut out, a, r)
                    } else {
                        let side = if prev.perp().dot(h) > 0. { -1. } else { 1. };
                        let mut v = vec![a, a.add(prev.mul(side))];
                        let sum = prev.add(h);
                        if join == 0 && sum.len() >= r / 2. {
                            v.push(a.add(sum.mul(side * 2. * r * r / sum.dot(sum))))
                        }
                        v.push(a.add(h.mul(side)));
                        polygon(&mut out, v)
                    }
                }
                if out.len() > 32768 {
                    return Err(Invalid);
                }
            }
        }
    }
    Ok(out)
}
type Box4 = [f64; 4];
type Gradient = (P, P, u32);
fn rgb(c: u32) -> [f64; 3] {
    [24, 16, 8].map(|n| ((c >> n) & 255u32) as f64)
}
fn paint(
    surface: &mut Surface,
    paths: Paths,
    clip: Box4,
    odd: bool,
    color: u32,
    gradient: Option<Gradient>,
) -> Result<()> {
    let [l, t, r, b] = clip;
    if l >= r || t >= b {
        return Ok(());
    }
    let base = rgb(color);
    if let Surface::Letter(s) = surface {
        writeln!(
            s,
            "q {l} {t} {} {} re W n /A{} gs",
            r - l,
            b - t,
            color & 255
        )
        .unwrap();
        for path in paths {
            for (i, P(x, y)) in path.iter().enumerate() {
                writeln!(s, "{x:.5} {y:.5} {}", if i == 0 { "m" } else { "l" }).unwrap()
            }
            s.push_str("h\n");
        }
        let [red, g, blue] = base.map(|x| x / 255.);
        if let Some((P(x, y), P(u, v), end)) = gradient {
            let [a, b, c] = rgb(end).map(|x| x / 255.);
            let id = s.len();
            writeln!(s,"{} n\n%shade /G{id} << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [{x:.6} {y:.6} {u:.6} {v:.6}] /Function << /FunctionType 2 /Domain [0 1] /C0 [{red} {g} {blue}] /C1 [{a} {b} {c}] /N 1 >> /Extend [true true] >>\n/G{id} sh Q",if odd{"W*"}else{"W"}).unwrap()
        } else {
            writeln!(s, "{red} {g} {blue} rg {} Q", if odd { "f*" } else { "f" }).unwrap()
        }
        return Ok(());
    }
    let Surface::Pixels {
        width,
        height,
        rgba,
    } = surface
    else {
        unreachable!()
    };
    let mut edges = vec![];
    let mut top = b.min(*height as f64);
    let mut bottom = t.max(0.);
    for path in paths {
        if path.len() < 3 {
            continue;
        }
        let mut a = *path.last().unwrap();
        for p in path {
            if a.1 != p.1 {
                top = top.min(p.1);
                bottom = bottom.max(p.1);
                edges.push((a, p));
            }
            a = p;
        }
    }
    let mut row = vec![0.; *width];
    let mut crossings = Vec::new();
    for j in top.max(t).floor() as usize..(bottom.min(b).ceil() as usize).min(*height) {
        row.fill(0.);
        for k in 0..8 {
            let y = j as f64 + (k as f64 + 0.5) / 8.;
            if y < t || y >= b {
                continue;
            }
            crossings.clear();
            for &(a, c) in &edges {
                if (a.1 <= y) != (c.1 <= y) {
                    crossings.push((
                        a.0 + (y - a.1) * (c.0 - a.0) / (c.1 - a.1),
                        if c.1 > a.1 { 1 } else { -1 },
                    ));
                }
            }
            crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            let mut start = 0_f64;
            for &(x, step) in &crossings {
                if if odd { winding % 2 != 0 } else { winding != 0 } {
                    let left = start.max(l);
                    let right = x.min(r);
                    for i in left.floor() as usize..(right.ceil() as usize).min(*width) {
                        row[i] += (right.min(i as f64 + 1.) - left.max(i as f64)).max(0.) / 8.;
                    }
                }
                start = x;
                winding += step;
            }
        }
        for (i, &cov) in row.iter().enumerate() {
            if cov <= 0. {
                continue;
            }
            let alpha = cov.min(1.) * (color & 255) as f64 / 255.;
            let mut src = base;
            if let Some((a, c, end)) = gradient {
                let v = c.sub(a);
                let f = (P(i as f64 + 0.5, j as f64 + 0.5).sub(a).dot(v) / v.dot(v)).clamp(0., 1.);
                for (x, z) in src.iter_mut().zip(rgb(end)) {
                    *x += (z - *x) * f;
                }
            }
            for (n, value) in src.into_iter().chain([255.]).enumerate() {
                let dst = &mut rgba[4 * (j * *width + i) + n];
                *dst = (*dst as f64 * (1. - alpha) + value * alpha).round() as u8;
            }
        }
    }
    Ok(())
}

pub(super) fn block<'a>(
    first: Command,
    commands: &mut impl Iterator<Item = &'a Command>,
    p: &mut Painter<'_>,
) -> Result<()> {
    let mut stack = vec![];
    let mut state = (P(0., 0.), P(1., 0.), p.clip.map(f64::from));
    let mut paths: Paths = vec![];
    let mut gradient: Option<Gradient> = None;
    let mut count = 0;
    let mut next = Some(first);
    while let Some([op, x, y, w, h, c, e, z]) = next.take().or_else(|| commands.next().copied()) {
        let (origin, m, [l, t, right, bottom]) = state;
        let coord = |v: u32| v as i32 as f64 / 64.;
        let raw = P(coord(x), coord(y));
        let map = |q: P| origin.add(m.apply(q));
        let a = map(raw);
        let size = P(coord(w), coord(h));
        let scale = m.len();
        let clean = paths.is_empty() && gradient.is_none();
        if z != 0 || count > 65536 {
            return Err(Invalid);
        }
        match op {
            10 if clean && stack.len() < 32 && c == 0 && e == 0 => {
                let mat = m.apply(size.mul(1. / 1024.));
                if !(0.01..=128.).contains(&mat.len()) || a.len() > 1e6 {
                    return Err(Invalid);
                }
                stack.push(state);
                state = (a, mat, state.2)
            }
            11 if clean && [x, y, w, h, c, e] == [0; 6] => {
                state = stack.pop().ok_or(Invalid)?;
                if stack.is_empty() {
                    return Ok(());
                }
            }
            12 if clean
                && m.1 == 0.
                && m.0 > 0.
                && w <= 524288
                && h <= 524288
                && c == 0
                && e == 0 =>
            {
                let b = map(raw.add(size));
                state.2 = [a.0.max(l), a.1.max(t), b.0.min(right), b.1.min(bottom)]
            }
            13 if [w, h, c, e] == [0; 4] => {
                paths.push(vec![a]);
                count += 1
            }
            14 if [w, h, c, e] == [0; 4] => {
                paths.last_mut().ok_or(Invalid)?.push(a);
                count += 1
            }
            15 => {
                let path = paths.last_mut().ok_or(Invalid)?;
                let start = *path.last().ok_or(Invalid)?;
                let b = map(size);
                let end = map(P(coord(c), coord(e)));
                let n = ((a.sub(start).len() + b.sub(a).len() + end.sub(b).len()).sqrt() * 4.)
                    .ceil()
                    .clamp(4., 1024.) as usize;
                for i in 1..=n {
                    let f = i as f64 / n as f64;
                    let g = 1. - f;
                    path.push(
                        start
                            .mul(g * g * g)
                            .add(a.mul(3. * g * g * f))
                            .add(b.mul(3. * g * f * f))
                            .add(end.mul(f * f * f)),
                    )
                }
                count += n;
            }
            16 if [x, y, w, h, c, e] == [0; 6] => {
                let v = paths.last_mut().ok_or(Invalid)?;
                v.push(v[0]);
                count += 1
            }
            17 | 18 if !paths.is_empty() => {
                let mut v = std::mem::take(&mut paths);
                if op == 18 {
                    if !(1..=8192).contains(&x)
                        || y > 2
                        || w > 2
                        || h > 524288
                        || e > 524288
                        || (h == 0) != (e == 0)
                        || gradient.is_some()
                    {
                        return Err(Invalid);
                    }
                    v = stroke(
                        v,
                        coord(x) * scale / 2.,
                        y,
                        w,
                        coord(h) * scale,
                        coord(e) * scale,
                    )?;
                } else if x > 1 || [y, w, h, e] != [0; 4] {
                    return Err(Invalid);
                }
                if let Some((_, _, end)) = gradient {
                    if end & 255 != c & 255 {
                        return Err(Invalid);
                    }
                }
                paint(
                    p.surface,
                    v,
                    state.2,
                    op == 17 && x == 1,
                    c,
                    gradient.take(),
                )?;
            }
            19 if w > 0
                && h > 0
                && w <= 524288
                && h <= 524288
                && e != 0
                && (e as i32).unsigned_abs() <= 360 * 64 =>
            {
                let mut v: Vec<_> = arc(
                    raw,
                    size,
                    coord(c).to_radians(),
                    coord(e).to_radians(),
                    scale,
                )
                .into_iter()
                .map(map)
                .collect();
                if (e as i32).unsigned_abs() == 360 * 64 {
                    let a = v[0];
                    *v.last_mut().unwrap() = a
                }
                count += v.len();
                paths.push(v)
            }
            20 if w > 0 && h > 0 && w <= 524288 && h <= 524288 && c <= w.min(h) / 2 && e == 0 => {
                let r = coord(c);
                let mut v = vec![];
                for (i, corner) in [
                    P(r, r),
                    P(size.0 - r, r),
                    P(size.0 - r, size.1 - r),
                    P(r, size.1 - r),
                ]
                .into_iter()
                .enumerate()
                {
                    if r > 0. {
                        v.extend(
                            arc(
                                raw.add(corner),
                                P(r, r),
                                (i as f64 + 2.) * std::f64::consts::FRAC_PI_2,
                                std::f64::consts::FRAC_PI_2,
                                scale,
                            )
                            .into_iter()
                            .map(map),
                        )
                    } else {
                        v.push(map(raw.add(corner)))
                    }
                }
                v.push(v[0]);
                count += v.len();
                paths.push(v)
            }
            21 if gradient.is_none() && raw != size && e == 0 => gradient = Some((a, map(size), c)),
            _ => return Err(Invalid),
        }
    }
    Err(Invalid)
}
