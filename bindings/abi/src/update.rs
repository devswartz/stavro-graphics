//! One bounded comparison buffer per destination, invalidated on eviction.
use super::*;
use stavro_drawing::damage::{merge, Region};
pub(super) struct Mirror {
    pub key: u32,
    pixels: Vec<u8>,
    outlines: Vec<Region>,
}
fn changed(old: &[u8], new: &[u8], w: u32, h: u32) -> Vec<Region> {
    let mut result = vec![];
    // Compare complete rows first, then 32-pixel runs. Keep distant edits separate.
    for y in 0..h {
        let start = (y * w * 4) as usize;
        let end = start + (w * 4) as usize;
        if old[start..end] == new[start..end] {
            continue;
        }
        for x in (0..w).step_by(32) {
            let right = (x + 32).min(w);
            let span = start + 4 * x as usize..start + 4 * right as usize;
            if old[span.clone()] != new[span.clone()] {
                merge(&mut result, [x, y, right, y + 1], w, h);
                if result == [[0, 0, w, h]] {
                    return result;
                }
            }
        }
    }
    result
}
fn pack(src: &[u8], width: u32, [l, t, r, b]: Region, outlines: &[Region]) -> Vec<u8> {
    let mut data = Vec::with_capacity(((r - l) * (b - t) * 4) as usize);
    for y in t..b {
        data.extend_from_slice(&src[4 * (y * width + l) as usize..4 * (y * width + r) as usize]);
    }
    for &[x, y, end, bottom] in outlines {
        for row in t.max(y)..b.min(bottom) {
            for col in l.max(x)..r.min(end) {
                if col == x || row == y || col + 1 == end || row + 1 == bottom {
                    let i = 4 * ((row - t) * (r - l) + col - l) as usize;
                    data[i..i + 4].copy_from_slice(&[255, 47, 113, 255]);
                }
            }
        }
    }
    data
}
#[no_mangle]
pub extern "C" fn sg_surface_update(id: u32, key: u32, highlight: u32) -> i32 {
    with(id, -1, |c| {
        let (Some(t), Some((w, h)), None) = (&mut c.target, c.rgba, &c.pass) else {
            return -2;
        };
        if highlight > 1
            || !valid(w, h)
            || c.output.len() != (4 * w * h) as usize
            || 4 * w * h > t.stats[10]
            || c.output.chunks_exact(4).any(|p| p[3] != 255)
        {
            return -2;
        }
        #[cfg(feature = "diagnostics")]
        let start = crate::diagnostics::enabled().then(std::time::Instant::now);
        let full = [0, 0, w, h];
        let prior = t
            .mirror
            .take()
            .filter(|m| m.key == key && t.layers.contains(&(key, (w, h))));
        let fresh = prior
            .as_ref()
            .map_or_else(|| vec![full], |m| changed(&m.pixels, &c.output, w, h));
        let first = prior.is_none();
        let mut mirror = prior.unwrap_or_else(|| Mirror {
            key,
            pixels: vec![0; c.output.len()],
            outlines: vec![],
        });
        let mut regions = fresh.clone();
        for rect in mirror.outlines.drain(..) {
            merge(&mut regions, rect, w, h)
        }
        if highlight == 1 {
            mirror.outlines = fresh
        }
        if !regions.is_empty() && (first || !t.device.can_patch()) {
            if let Some(i) = t.index(key) {
                if !t.remove(i, 4) {
                    c.target = None;
                    return -5;
                }
            }
            if !t.trim(4 * w * h) {
                c.target = None;
                return -5;
            }
            let data;
            let pixels = if mirror.outlines.is_empty() {
                &c.output
            } else {
                data = pack(&c.output, w, full, &mirror.outlines);
                &data
            };
            if !t.device.store(key, (w, h), pixels) {
                c.target = None;
                return -5;
            }
            t.layers.push((key, (w, h)));
            t.stats[6] += 4 * w * h;
            t.stats[7] += 1;
            regions = vec![full];
        } else {
            for &rect in &regions {
                let data = pack(&c.output, w, rect, &mirror.outlines);
                if !t.device.patch(key, rect, &data) {
                    c.target = None;
                    return -5;
                }
            }
            if let Some(i) = t.index(key) {
                let layer = t.layers.remove(i);
                t.layers.push(layer)
            }
        }
        let bytes = regions
            .iter()
            .copied()
            .map(stavro_drawing::damage::area)
            .sum::<u32>()
            * 4;
        if bytes > 0 {
            t.stats[1] = t.stats[1].saturating_add(1);
            t.stats[5] = t.stats[5].saturating_add(bytes);
            mirror.pixels.copy_from_slice(&c.output);
        } else {
            t.stats[13] = t.stats[13].saturating_add(1)
        }
        #[cfg(all(feature = "gpu-overlay", not(target_arch = "wasm32")))]
        if let backend::Device::Native(g) = &mut t.device {
            g.overlay.uploads(&regions);
        }
        t.stats[11] = bytes;
        t.stats[12] = regions.len() as u32;
        t.stats[14] = t.stats[14].saturating_add(4 * w * h - bytes);
        diagnostic!(
            "texture_update_us={} upload_bytes={} regions={} resident_bytes={}",
            start.map_or(0, |v| v.elapsed().as_micros()),
            bytes,
            regions.len(),
            t.stats[6]
        );
        t.mirror = Some(mirror);
        t.drawn = false;
        0
    })
}
#[test]
fn runs_and_edges() {
    let old = vec![0; 129 * 32 * 4];
    let mut new = old.clone();
    assert!(changed(&old, &new, 129, 32).is_empty());
    new[0] = 1;
    new[4 * 128] = 2;
    assert_eq!(
        changed(&old, &new, 129, 32),
        [[0, 0, 32, 1], [128, 0, 129, 1]]
    );
    assert_eq!(pack(&new, 129, [128, 0, 129, 1], &[]), [2, 0, 0, 0]);
}
