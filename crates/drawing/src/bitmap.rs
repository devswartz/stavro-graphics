//! Inline opaque images share source order and pixel-center coverage across outputs.
use super::{Command, Error::Invalid, Painter, Result, Surface};
use std::fmt::Write;
impl Painter<'_> {
    pub(super) fn bitmap<'a>(
        &mut self,
        [_, x, y, w, h, cols, rows, pad]: Command,
        commands: &mut impl Iterator<Item = &'a Command>,
    ) -> Result<()> {
        if pad != 0
            || [x, y].iter().any(|&v| (v as i32).unsigned_abs() > 8192)
            || [w, h, cols, rows].iter().any(|&v| !(1..=8192).contains(&v))
            || cols * rows > 65528
        {
            return Err(Invalid);
        }
        let n = (cols * rows) as usize;
        let mut data = Vec::with_capacity(n);
        for _ in 0..n.div_ceil(8) {
            for &pixel in commands.next().ok_or(Invalid)? {
                if data.len() == n {
                    if pixel != 0 {
                        return Err(Invalid);
                    }
                } else {
                    if pixel & 255 != 255 {
                        return Err(Invalid);
                    }
                    data.push(pixel.to_be_bytes());
                }
            }
        }
        let (x, y) = (x as i32, y as i32);
        let [l, t, r, b] = self.clip;
        match self.surface {
            Surface::Letter(s) => {
                // Cancel the PDF image's bottom-up default inside the page's top-down CTM.
                writeln!(
                    s,
                    "q {l} {t} {} {} re W n {w} 0 0 -{h} {x} {} cm",
                    r - l,
                    b - t,
                    y + h as i32
                )
                .unwrap();
                writeln!(
                    s,
                    "BI /W {cols} /H {rows} /CS /RGB /BPC 8 /I false /F /AHx ID"
                )
                .unwrap();
                for [red, green, blue, _] in data {
                    write!(s, "{red:02x}{green:02x}{blue:02x}").unwrap()
                }
                s.push_str(">\nEI\nQ\n");
            }
            Surface::Pixels {
                width,
                height,
                rgba,
            } => {
                let [left, top, right, bottom] = self.clip.map(|v| (v - 0.5).ceil() as i32);
                let sample =
                    |v: i32, dest: u32, src: u32| ((2 * v as u32 + 1) * src / (2 * dest)) as usize;
                for j in y.max(top).max(0)..(y + h as i32).min(bottom).min(*height as i32) {
                    let row = sample(j - y, h, rows) * cols as usize;
                    for i in x.max(left).max(0)..(x + w as i32).min(right).min(*width as i32) {
                        let k = 4 * (j as usize * *width + i as usize);
                        rgba[k..k + 4].copy_from_slice(&data[row + sample(i - x, w, cols)]);
                    }
                }
            }
        }
        Ok(())
    }
}
#[test]
fn rejects_bad_payloads_and_clips() {
    use super::{render, Fonts};
    let mut head = [39, 0, 0, 2, 1, 1, 1, 0];
    let mut data = [0; 8];
    data[0] = 0xff;
    let fonts = Fonts::default();
    let result = render(
        &[[2, 64, 0, 64, 64, 0, 0, 0], head, data],
        &fonts,
        2,
        1,
        false,
    )
    .unwrap();
    assert_eq!(result, [255, 255, 255, 255, 0, 0, 0, 255]);
    data[1] = 1;
    assert!(render(&[head, data], &fonts, 2, 1, false).is_err());
    data[1] = 0;
    data[0] = 0x11223380;
    assert!(render(&[head, data], &fonts, 612, 792, true).is_err());
    head[5] = u32::MAX;
    assert!(render(&[head, data], &fonts, 2, 1, false).is_err());
}
