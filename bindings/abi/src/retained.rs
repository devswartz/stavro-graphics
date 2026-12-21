//! Exclusive presenter cache. No readback or presentation here.
use super::*;
use crate::{Command, Context};
use std::rc::Rc;
#[cfg(feature = "diagnostics")]
use std::time::Instant;
#[cfg(feature = "diagnostics")]
fn micros(t: Instant) -> u32 {
    t.elapsed().as_micros().min(u32::MAX as u128) as u32
}
pub(crate) fn retained(c: &mut Context, ops: &[Command], i: usize, size: Size) -> bool {
    let Some(t) = c.target.as_mut() else {
        diagnostic!("retained rejected reason=no-target");
        return false;
    };
    if i == 0
        || t.size != size
        || t.drawn
        || !matches!(&t.device,backend::Device::Native(g) if g.supports_mesh())
        || ops.get(i + 1).map(|v| v[0]) != Some(38)
    {
        diagnostic!("retained rejected reason=ineligible-target-or-nonmesh-tail");
        return false;
    }
    let [2, 0, 0, x, y, 0, 0, 0] = ops[i] else {
        diagnostic!("retained rejected reason=unsupported-clip");
        return false;
    };
    let (w, h) = size;
    let clip = [(x + 31) / 64, (y + 31) / 64];
    if clip[0] == 0 || clip[1] == 0 || clip[0] > w || clip[1] > h {
        diagnostic!("retained rejected reason=clip-out-of-range");
        return false;
    }
    let base = &ops[..i];
    #[cfg(feature = "diagnostics")]
    let start = Instant::now();
    let mut layers = c.layers.clone();
    let warm = t.scene.as_deref() == Some(base);
    let pixels = if warm {
        vec![]
    } else {
        let Ok(data) = layers.render(base, &c.fonts, w as usize, h as usize, false) else {
            diagnostic!("retained rejected reason=base-render");
            return false;
        };
        if data.chunks_exact(4).any(|p| p[3] != 255) {
            diagnostic!("retained rejected reason=nonopaque-base");
            return false;
        }
        data
    };
    #[cfg(feature = "diagnostics")]
    let paint = micros(start);
    #[cfg(feature = "diagnostics")]
    let prepare = Instant::now();
    let Ok(jobs) = layers.mesh_tail(
        &ops[i + 1..],
        w as usize,
        h as usize,
        [0., 0., clip[0] as f32, clip[1] as f32],
    ) else {
        diagnostic!("retained rejected reason=mesh-validation");
        return false;
    };
    let mut sources: Vec<Rc<stavro_drawing::Texture>> = vec![];
    let mut keys = vec![];
    let mut bytes = 4 * w * h;
    for batch in &jobs {
        let src = &batch.texture;
        let index = sources
            .iter()
            .position(|s| Rc::ptr_eq(s, src))
            .unwrap_or_else(|| {
                bytes = bytes.saturating_add(src.pixels().len() as u32);
                sources.push(src.clone());
                sources.len() - 1
            });
        keys.push(2 + index as u32);
    }
    if sources.len() >= CAP || bytes > t.stats[10] {
        diagnostic!("retained rejected reason=texture-budget");
        return false;
    }
    let hit = warm
        && t.sources.len() == sources.len()
        && sources
            .iter()
            .zip(&t.sources)
            .all(|(a, b)| b.ptr_eq(&Rc::downgrade(a)));
    #[cfg(feature = "diagnostics")]
    let prep = micros(prepare);
    #[cfg(feature = "diagnostics")]
    let transfer = Instant::now();
    if !hit {
        // A different subset of faces may be visible even if the base is identical.
        while t.layers.len() > usize::from(warm) {
            if !t.remove(t.layers.len() - 1, 4) {
                c.target = None;
                diagnostic!("retained rejected reason=eviction");
                return false;
            }
        }
        if !warm {
            if !t.device.store(1, size, &pixels) {
                c.target = None;
                diagnostic!("retained rejected reason=base-upload");
                return false;
            }
            t.layers.push((1, size));
        }
        for (j, src) in sources.iter().enumerate() {
            let (sw, sh) = src.size();
            let s = (sw as u32, sh as u32);
            let key = j as u32 + 2;
            if !t.device.store(key, s, src.pixels()) {
                c.target = None;
                diagnostic!("retained rejected reason=source-upload");
                return false;
            }
            t.layers.push((key, s));
        }
        t.sources = sources.iter().map(Rc::downgrade).collect();
        t.scene = Some(base.to_vec());
        t.mirror = None;
    }
    t.stats[6] = bytes;
    t.stats[7] = t.layers.len() as u32;
    t.stats[11] = if hit {
        0
    } else {
        bytes - if warm { 4 * w * h } else { 0 }
    };
    t.stats[12] = if hit { 0 } else { t.stats[7] - u32::from(warm) };
    t.stats[1] = t.stats[1].saturating_add(t.stats[12]);
    t.stats[5] = t.stats[5].saturating_add(t.stats[11]);
    t.stats[15] = t.stats[7] - t.stats[12];
    t.stats[16] = jobs.iter().map(|b| b.vertices.len() as u32).sum();
    #[cfg(feature = "diagnostics")]
    {
        t.stats[17] = paint;
    }
    #[cfg(feature = "diagnostics")]
    {
        t.stats[18] = micros(transfer);
    }
    #[cfg(feature = "diagnostics")]
    let draw = Instant::now();
    let backend::Device::Native(g) = &mut t.device else {
        diagnostic!("retained rejected reason=native-device");
        return false;
    };
    if !native::guard(|| {
        g.draw(1, [0., 0., w as f32, h as f32], true) && g.mesh(clip, &jobs, &keys)
    }) {
        c.target = None;
        diagnostic!("retained rejected reason=draw-failed");
        return false;
    }
    #[cfg(feature = "diagnostics")]
    {
        t.stats[21] = g.gpu_ns.swap(0, std::sync::atomic::Ordering::AcqRel);
    }
    #[cfg(feature = "diagnostics")]
    {
        t.stats[19] = micros(draw);
    }
    #[cfg(feature = "diagnostics")]
    {
        t.stats[20] = prep;
    }
    #[cfg(all(feature = "gpu-overlay", not(target_arch = "wasm32")))]
    {
        g.overlay.mesh(clip, &jobs, &keys, warm, hit, [0, 0, w, h]);
        if !native::guard(|| g.outlines()) {
            c.target = None;
            return false;
        }
    }
    t.stats[2] = t.stats[2].saturating_add(1);
    diagnostic!("path=retained vertices={} hits={} resident_bytes={} upload_bytes={} base_us={} enqueue_us={} submit_us={} validate_us={} latest_mesh_ns={} (0=unavailable)",t.stats[16],t.stats[15],t.stats[6],t.stats[11],t.stats[17],t.stats[18],t.stats[19],t.stats[20],t.stats[21]);
    t.drawn = true;
    c.layers = layers;
    c.output.clear();
    c.rgba = None;
    c.regional = 0;
    c.nodes.committed(vec![]);
    c.renderer.active = 0;
    true
}
