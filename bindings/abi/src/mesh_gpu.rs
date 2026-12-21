use super::*;
use stavro_drawing::Batch;
impl Gpu {
    pub(crate) fn supports_mesh(&self) -> bool {
        !self.config.format.is_srgb() && self.ok()
    }
    fn mesh_pipeline(&self) -> w::RenderPipeline {
        trace!("creating retained shader");
        let shader = self
            .device
            .create_shader_module(w::include_wgsl!("native.wgsl"));
        trace!("creating retained pipeline");
        self.device
            .create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some("Stavro retained mesh"),
                layout: None,
                vertex: w::VertexState {
                    module: &shader,
                    entry_point: Some("project"),
                    buffers: &[w::VertexBufferLayout {
                        array_stride: 24,
                        step_mode: w::VertexStepMode::Vertex,
                        attributes: &w::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x2],
                    }],
                    compilation_options: Default::default(),
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(w::FragmentState {
                    module: &shader,
                    entry_point: Some("shade_mesh"),
                    targets: &[Some(w::ColorTargetState {
                        format: self.config.format,
                        blend: Some(w::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: w::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                multiview: None,
                cache: None,
            })
    }
    pub(crate) fn mesh(&mut self, clip: [u32; 2], jobs: &[Batch], keys: &[u32]) -> bool {
        if self.mesh_pipeline.is_none() {
            self.mesh_pipeline = Some(self.mesh_pipeline())
        }
        let pipeline = self.mesh_pipeline.as_ref().unwrap();
        let mut vertices = Vec::new();
        let mut groups = HashMap::new();
        let (w, h) = (self.config.width as f32, self.config.height as f32);
        for (&key, job) in keys.iter().zip(jobs) {
            let Some((texture, _)) = self.layers.get(&key) else {
                return false;
            };
            groups.entry(key).or_insert_with(|| {
                let view = texture.create_view(&Default::default());
                self.device.create_bind_group(&w::BindGroupDescriptor {
                    label: None,
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[
                        w::BindGroupEntry {
                            binding: 0,
                            resource: w::BindingResource::TextureView(&view),
                        },
                        w::BindGroupEntry {
                            binding: 1,
                            resource: w::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                })
            });
            let (tw, th) = job.texture.size();
            for &[x, y, u, v, l, a] in &job.vertices {
                for f in [
                    x * 2. / w - 1.,
                    1. - y * 2. / h,
                    u / tw as f32,
                    v / th as f32,
                    l / 255.,
                    a / 255.,
                ] {
                    vertices.extend_from_slice(&f.to_le_bytes())
                }
            }
        }
        let buffer = self.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: vertices.len() as u64,
            usage: w::BufferUsages::VERTEX,
            mapped_at_creation: true,
        });
        buffer
            .slice(..)
            .get_mapped_range_mut()
            .copy_from_slice(&vertices);
        buffer.unmap();
        let Some(frame) = &self.frame else {
            return false;
        };
        let view = frame.texture.create_view(&Default::default());
        #[cfg(feature = "diagnostics")]
        let query = (crate::diagnostics::enabled()
            && self
                .device
                .features()
                .contains(w::Features::TIMESTAMP_QUERY))
        .then(|| {
            self.device.create_query_set(&w::QuerySetDescriptor {
                label: None,
                ty: w::QueryType::Timestamp,
                count: 2,
            })
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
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
                #[cfg(not(feature = "diagnostics"))]
                timestamp_writes: None,
                #[cfg(feature = "diagnostics")]
                timestamp_writes: query.as_ref().map(|q| w::RenderPassTimestampWrites {
                    query_set: q,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_scissor_rect(0, 0, clip[0], clip[1]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            let mut first = 0;
            for (&key, job) in keys.iter().zip(jobs) {
                let end = first + job.vertices.len() as u32;
                pass.set_bind_group(0, &groups[&key], &[]);
                pass.draw(first..end, 0..1);
                first = end
            }
        }
        #[cfg(feature = "diagnostics")]
        let timing = query.map(|q| {
            let buf = |usage| {
                self.device.create_buffer(&w::BufferDescriptor {
                    label: None,
                    size: 16,
                    usage,
                    mapped_at_creation: false,
                })
            };
            let resolve = buf(w::BufferUsages::QUERY_RESOLVE | w::BufferUsages::COPY_SRC);
            let read = buf(w::BufferUsages::MAP_READ | w::BufferUsages::COPY_DST);
            encoder.resolve_query_set(&q, 0..2, &resolve, 0);
            encoder.copy_buffer_to_buffer(&resolve, 0, &read, 0, 16);
            Arc::new(read)
        });
        trace!("submitting retained triangles");
        self.queue.submit([encoder.finish()]);
        trace!("mesh submission returned");
        #[cfg(feature = "diagnostics")]
        if let Some(read) = timing {
            let data = read.clone();
            let ns = self.gpu_ns.clone();
            let period = self.queue.get_timestamp_period();
            read.slice(..).map_async(w::MapMode::Read, move |result| {
                if result.is_ok() {
                    let bytes = data.slice(..).get_mapped_range();
                    let start = u64::from_le_bytes(bytes[..8].try_into().unwrap());
                    let end = u64::from_le_bytes(bytes[8..].try_into().unwrap());
                    ns.store(
                        (end.saturating_sub(start) as f32 * period) as u32,
                        Ordering::Release,
                    );
                }
            });
            let _ = self.device.poll(w::Maintain::Poll);
        }
        self.ok()
    }
}
