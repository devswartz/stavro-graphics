//! Diagnostic-only final pass. The swapchain receives the outlines. No
//! changes to the app's command stream, retained sources or CPU mirror.
use super::*;
use stavro_drawing::{damage::Region, Batch};
use std::collections::BTreeMap;

#[no_mangle]
pub extern "C" fn sg_overlay_v1(id: u32, mask: u32) -> i32 {
    with(id, -1, |c| {
        if mask > 7 || c.pass.is_some() {
            return -3;
        }
        let Some(t) = c.target.as_mut() else {
            return -2;
        };
        let Device::Native(g) = &mut t.device else {
            return -2;
        };
        if t.drawn {
            return -3;
        }
        if g.overlay.mask != mask {
            g.overlay = Overlay {
                mask,
                ..Default::default()
            };
        }
        0
    })
}

// Match identical triangles regardless of batch splits or insertion order.
// Include UVs, shading, opacity and texture keys, and retain multiplicity.
type Key = (u32, [[u32; 6]; 3]);
type Mesh = BTreeMap<Key, (Region, usize)>;
#[derive(Default)]
pub(crate) struct Overlay {
    mask: u32,
    prior: Mesh,
    boxes: [Vec<Region>; 3],
    pipeline: Option<w::RenderPipeline>,
}
fn add(out: &mut Vec<Region>, mut r: Region) {
    if r[0] >= r[2] || r[1] >= r[3] {
        return;
    }
    let mut i = 0;
    while i < out.len() {
        let q = out[i];
        if (r[0] <= q[2] + 2 && r[2] + 2 >= q[0] && r[1] <= q[3] + 2 && r[3] + 2 >= q[1])
            || out.len() >= 128
        {
            out.swap_remove(i);
            r = [
                r[0].min(q[0]),
                r[1].min(q[1]),
                r[2].max(q[2]),
                r[3].max(q[3]),
            ];
        } else {
            i += 1
        }
    }
    out.push(r);
}
fn changed(old: &Mesh, new: &Mesh) -> Vec<Region> {
    let mut out = vec![];
    for (a, b) in [(old, new), (new, old)] {
        for (key, &(r, count)) in a {
            if b.get(key) != Some(&(r, count)) {
                add(&mut out, r)
            }
        }
    }
    out
}
impl Overlay {
    pub(crate) fn cpu(&mut self, regions: &[Region]) {
        if self.mask == 0 {
            return;
        }
        self.prior.clear();
        self.boxes = Default::default();
        if self.mask & 1 != 0 {
            self.boxes[0].extend_from_slice(regions)
        }
    }
    pub(crate) fn uploads(&mut self, regions: &[Region]) {
        if self.mask & 2 != 0 {
            self.boxes[1] = regions.to_vec()
        }
    }
    pub(crate) fn mesh(
        &mut self,
        clip: [u32; 2],
        jobs: &[Batch],
        keys: &[u32],
        warm: bool,
        hit: bool,
        full: Region,
    ) {
        if self.mask == 0 {
            return;
        }
        self.boxes = Default::default();
        if !warm {
            if self.mask & 1 != 0 {
                self.boxes[0].push(full)
            }
            if self.mask & 2 != 0 {
                self.boxes[1].push(full)
            }
        }
        let mut next = Mesh::new();
        for (&key, batch) in keys.iter().zip(jobs) {
            for tri in batch.vertices.chunks_exact(3) {
                let mut r = [clip[0], clip[1], 0, 0];
                for v in tri {
                    for axis in 0..2 {
                        r[axis] = r[axis].min(v[axis].floor() as u32);
                        r[axis + 2] = r[axis + 2].max((v[axis].ceil() as u32).min(clip[axis]));
                    }
                }
                if r[0] >= r[2] || r[1] >= r[3] {
                    continue;
                }
                if !hit && warm && self.mask & 2 != 0 {
                    add(&mut self.boxes[1], r)
                }
                if self.mask & 4 != 0 {
                    let k = (key, std::array::from_fn(|i| tri[i].map(f32::to_bits)));
                    next.entry(k).or_insert((r, 0)).1 += 1;
                }
            }
        }
        if self.mask & 4 != 0 {
            self.boxes[2] = changed(&self.prior, &next);
            self.prior = next;
        }
    }
}
impl Gpu {
    pub(crate) fn outlines(&mut self) -> bool {
        if self.overlay.boxes.iter().all(Vec::is_empty) {
            return true;
        }
        let Some(frame) = &self.frame else {
            return false;
        };
        let (w, h) = (self.config.width as f32, self.config.height as f32);
        let mut data = Vec::<u8>::new();
        for (kind, boxes) in self.overlay.boxes.iter().enumerate() {
            for &[l, t, r, b] in boxes {
                // Separate coincident borders only. A single tiny moving mark
                // needs a little breathing room so its outline stays hollow.
                let coincident = self.overlay.boxes[..kind]
                    .iter()
                    .filter(|earlier| earlier.contains(&[l, t, r, b]))
                    .count();
                let inset = if coincident > 0 && (r - l).min(b - t) > 20 {
                    3. * coincident as f32
                } else if kind == 2 {
                    -3.
                } else {
                    0.
                };
                let (x, y, u, v) = (
                    (l as f32 + inset).max(0.),
                    (t as f32 + inset).max(0.),
                    (r as f32 - inset).min(w),
                    (b as f32 - inset).min(h),
                );
                for [left, top, right, bottom] in [
                    [x, y, u, (y + 2.).min(v)],
                    [x, (v - 2.).max(y), u, v],
                    [x, y, (x + 2.).min(u), v],
                    [(u - 2.).max(x), y, u, v],
                ] {
                    for [px, py] in [
                        [left, top],
                        [right, top],
                        [left, bottom],
                        [left, bottom],
                        [right, top],
                        [right, bottom],
                    ] {
                        for f in [2. * px / w - 1., 1. - 2. * py / h, kind as f32] {
                            data.extend_from_slice(&f.to_le_bytes());
                        }
                    }
                }
            }
        }
        if self.overlay.pipeline.is_none() {
            let shader = self.device.create_shader_module(w::ShaderModuleDescriptor {
                label: Some("StavroOverlay-v1"),
                source: w::ShaderSource::Wgsl(
                    r#"
struct Out { @builtin(position) p:vec4<f32>, @location(0) color:vec3<f32> }
@vertex fn overlay_vertex(@location(0) v:vec3<f32>)->Out {
 var color=vec3<f32>(1.0,0.12,0.18);
 if v.z>0.5 { color=vec3<f32>(1.0,0.55,0.0); }
 if v.z>1.5 { color=vec3<f32>(0.0,0.95,0.35); }
 return Out(vec4<f32>(v.xy,0.0,1.0),color);
}
@fragment fn overlay_pixel(v:Out)->@location(0) vec4<f32> {return vec4<f32>(v.color,1.0);}
"#
                    .into(),
                ),
            });
            self.overlay.pipeline = Some(self.device.create_render_pipeline(
                &w::RenderPipelineDescriptor {
                    label: Some("StavroOverlay-v1"),
                    layout: None,
                    vertex: w::VertexState {
                        module: &shader,
                        entry_point: Some("overlay_vertex"),
                        buffers: &[w::VertexBufferLayout {
                            array_stride: 12,
                            step_mode: w::VertexStepMode::Vertex,
                            attributes: &w::vertex_attr_array![0=>Float32x3],
                        }],
                        compilation_options: Default::default(),
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(w::FragmentState {
                        module: &shader,
                        entry_point: Some("overlay_pixel"),
                        targets: &[Some(w::ColorTargetState {
                            format: self.config.format,
                            blend: None,
                            write_mask: w::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    multiview: None,
                    cache: None,
                },
            ));
        }
        let buf = self.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: data.len() as u64,
            usage: w::BufferUsages::VERTEX,
            mapped_at_creation: true,
        });
        buf.slice(..).get_mapped_range_mut().copy_from_slice(&data);
        buf.unmap();
        let view = frame.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&w::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Load,
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(self.overlay.pipeline.as_ref().unwrap());
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..(data.len() / 12) as u32, 0..1);
        }
        self.queue.submit([enc.finish()]);
        self.ok()
    }
}
#[test]
fn unchanged_geometry_is_quiet_and_moves_cover_both_poses() {
    let mut old = Mesh::new();
    old.insert((2, [[0; 6]; 3]), ([1, 1, 9, 9], 1));
    assert!(changed(&old, &old).is_empty());
    let mut new = Mesh::new();
    new.insert((2, [[1; 6]; 3]), ([20, 1, 28, 9], 1));
    assert_eq!(changed(&old, &new), vec![[1, 1, 9, 9], [20, 1, 28, 9]]);
}
