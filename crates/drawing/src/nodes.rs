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
    hidden: bool,
    outset: u32,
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
    pending: Vec<[f64; 4]>,
    full: bool,
    last: Vec<crate::damage::Region>,
    capture: Option<(u32, usize)>,
}
impl Nodes {
    fn mark(&mut self, r: [f64; 4]) {
        if self.full || r[0] >= r[2] || r[1] >= r[3] {
            return;
        }
        if self.pending.len() >= 64 {
            self.full = true;
            self.pending.clear()
        } else {
            self.pending.push(r)
        }
    }
    fn mark_node(&mut self, i: usize) {
        if i == 0 || self.nodes[i].k == 0. {
            return;
        }
        let b = self.bounds(i);
        let p = self.bounds(self.nodes[i].parent).clip;
        let k = b.k * self.nodes[i].outset as f64;
        let [l, t, r, h] = b.clip;
        if l < r && t < h {
            self.mark([
                (l - k).max(p[0]),
                (t - k).max(p[1]),
                (r + k).min(p[2]),
                (h + k).min(p[3]),
            ])
        }
    }
    pub fn regions(&self, w: u32, h: u32, d: u32, force: bool) -> Vec<crate::damage::Region> {
        if force || self.full {
            return vec![[0, 0, w, h]];
        }
        let mut out = vec![];
        for &[l, t, r, b] in &self.pending {
            let k = d as f64;
            crate::damage::merge(
                &mut out,
                [
                    (l * k).floor() as u32,
                    (t * k).floor() as u32,
                    ((r * k).ceil() as u32).min(w),
                    ((b * k).ceil() as u32).min(h),
                ],
                w,
                h,
            );
        }
        out
    }
    pub fn committed(&mut self, regions: Vec<crate::damage::Region>) {
        self.full = false;
        self.pending.clear();
        self.last = regions;
    }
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
            clip: if n.hidden {
                [0.; 4]
            } else {
                [
                    x.max(l),
                    y.max(t),
                    (x + k * n.w).min(r),
                    (y + k * n.h).min(b),
                ]
            },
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
                self.full = true;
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
                    ..old
                };
                for j in i..self.nodes.len() {
                    if self.nodes[j].k > 0. && !(0.001..=1024.).contains(&self.bounds(j).k) {
                        self.nodes[i] = old;
                        return f64::NAN;
                    }
                }
                let new = self.nodes[i];
                self.nodes[i] = old;
                self.mark_node(i);
                self.nodes[i] = new;
                self.mark_node(i);
                id as f64
            }
            2 => self.hit(x, y) as f64,
            3 => {
                if self.capture.is_some() {
                    return 0.;
                }
                self.mark_node(self.focus);
                self.focus = self.hit(x, y);
                self.mark_node(self.focus);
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
                self.mark_node(self.focus);
                self.focus = i;
                self.mark_node(i);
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
                if op == 19 {
                    self.mark_node(i)
                }
                if op != 20 {
                    self.nodes[i].dirty = op == 19
                }
                if self.nodes[i].dirty {
                    1.
                } else {
                    0.
                }
            }
            22 if valid && w > 0. && h > 0. => {
                let b = self.bounds(i);
                let [l, t, r, bottom] = b.clip;
                let pad = self.nodes[i].outset as f64;
                if pad > 0. {
                    self.mark_node(i)
                } else {
                    self.mark([
                        (b.x + b.k * x).max(l),
                        (b.y + b.k * y).max(t),
                        (b.x + b.k * (x + w)).min(r),
                        (b.y + b.k * (y + h)).min(bottom),
                    ])
                }
                self.nodes[i].dirty = true;
                1.
            }
            23 | 24 if valid && arg <= 1 => {
                self.mark_node(i);
                let mut affected = [false; 17];
                affected[i] = true;
                for j in i..17 {
                    if affected[self.nodes[j].parent] {
                        affected[j] = true
                    }
                    if affected[j] && (op == 24 || arg == 1) {
                        if self.focus == j {
                            self.focus = 0
                        }
                        if self.capture.is_some_and(|v| v.1 == j) {
                            self.capture = None
                        }
                        if op == 24 {
                            self.nodes[j] = Node::default()
                        }
                    }
                }
                if op == 23 {
                    self.nodes[i].hidden = arg == 1;
                    self.mark_node(i)
                }
                1.
            }
            25 => {
                self.full = true;
                1.
            }
            26 if valid && arg <= 4096 => {
                self.mark_node(i);
                self.nodes[i].outset = arg;
                self.mark_node(i);
                1.
            }
            27 => self
                .last
                .iter()
                .copied()
                .map(crate::damage::area)
                .sum::<u32>() as f64,
            28 => self.last.len() as f64,
            29..=32 => self
                .last
                .get(arg as usize)
                .map_or(f64::NAN, |r| r[op as usize - 29] as f64),
            33 if w > 0. && h > 0. => {
                self.mark([x, y, x + w, y + h]);
                1.
            }
            34 => {
                if self.full || !self.pending.is_empty() {
                    1.
                } else {
                    0.
                }
            }
            _ => f64::NAN,
        }
    }
}
