//! Context-local view geometry. No callbacks, event polling or platform handles.
#[derive(Clone, Copy, Default)]
struct Node {
    parent: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    k: f64,
    dirty: bool,
}
#[derive(Clone, Copy)]
struct Bounds {
    x: f64,
    y: f64,
    k: f64,
    clip: [f64; 4],
}
#[derive(Default)]
pub struct Nodes {
    nodes: [Node; 17],
    focus: usize,
    capture: Option<(u32, usize)>,
}
impl Nodes {
    fn bounds(&self, id: usize) -> Bounds {
        if id == 0 {
            return Bounds {
                x: 0.,
                y: 0.,
                k: 1.,
                clip: [-1e12, -1e12, 1e12, 1e12],
            };
        }
        let n = self.nodes[id];
        let p = self.bounds(n.parent);
        let (x, y, k) = (p.x + p.k * n.x, p.y + p.k * n.y, p.k * n.k);
        let [l, t, r, b] = p.clip;
        Bounds {
            x,
            y,
            k,
            clip: [
                x.max(l),
                y.max(t),
                (x + k * n.w).min(r),
                (y + k * n.h).min(b),
            ],
        }
    }
    fn hit(&self, x: f64, y: f64) -> usize {
        (1..self.nodes.len())
            .rev()
            .find(|&i| {
                if self.nodes[i].k == 0. {
                    return false;
                }
                let [l, t, r, b] = self.bounds(i).clip;
                x >= l && x < r && y >= t && y < b
            })
            .unwrap_or(0)
    }
    pub fn apply(
        &mut self,
        op: u32,
        id: u32,
        arg: u32,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        k: f64,
    ) -> f64 {
        let i = id as usize;
        if i >= self.nodes.len()
            || ![x, y, w, h, k]
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 1e6)
        {
            return f64::NAN;
        }
        let valid = i > 0 && self.nodes[i].k > 0.;
        let owner = self.capture.filter(|c| c.0 == arg).map_or(0, |c| c.1);
        match op {
            0 => {
                *self = Self::default();
                0.
            }
            1 if (arg as usize) < i
                && (arg == 0 || self.nodes[arg as usize].k > 0.)
                && w > 0.
                && h > 0.
                && (0.01..=100.).contains(&k) =>
            {
                let old = self.nodes[i];
                self.nodes[i] = Node {
                    parent: arg as usize,
                    x,
                    y,
                    w,
                    h,
                    k,
                    dirty: old.dirty || old.w != w || old.h != h,
                };
                for j in i..self.nodes.len() {
                    if self.nodes[j].k > 0. && !(0.001..=1024.).contains(&self.bounds(j).k) {
                        self.nodes[i] = old;
                        return f64::NAN;
                    }
                }
                id as f64
            }
            2 => self.hit(x, y) as f64,
            3 => {
                if self.capture.is_some() {
                    return 0.;
                }
                self.focus = self.hit(x, y);
                if self.focus != 0 {
                    self.capture = Some((arg, self.focus))
                }
                self.focus as f64
            }
            4 => owner as f64,
            5 | 6 => {
                if owner != 0 {
                    self.capture = None
                }
                owner as f64
            }
            7 if (valid || i == 0) && self.capture.is_none() => {
                self.focus = i;
                id as f64
            }
            8 => self.focus as f64,
            9 => self.capture.map_or(0, |c| c.1) as f64,
            10..=18 if valid => {
                let b = self.bounds(i);
                match op {
                    10 => (x - b.x) / b.k,
                    11 => (y - b.y) / b.k,
                    12 => b.x,
                    13 => b.y,
                    14 => b.k,
                    _ => b.clip[op as usize - 15],
                }
            }
            19..=21 if valid => {
                if op != 20 {
                    self.nodes[i].dirty = op == 19
                }
                if self.nodes[i].dirty {
                    1.
                } else {
                    0.
                }
            }
            _ => f64::NAN,
        }
    }
}
