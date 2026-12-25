use std::rc::Rc;

use brul_gpu::GpuColor;
use brul_gpu::effect::EffectPhase;
use brul_gui::{Atlas, Dirty, Scene, TextEngine, Texture};

use crate::frame::{FrameStages, Mark, Stage};
use crate::gpu_frame::{CLIP, DECOR, GLYPH, IMAGE, SHAPE, Upload};
use crate::surface::FrameContext;

use super::effects::EffectRange;
use super::textures::Resources;
use super::{Gpu, Target};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameStage {
    ClearBackdrop,
    ClearWidgets,
    LoadWidgets,
    CopyBackdrop,
    AdvanceHistory,
    LoadOverlay,
}

fn frame_stages(ranges: &[EffectRange]) -> Vec<FrameStage> {
    let mut stages = Vec::new();
    if ranges
        .iter()
        .any(|range| range.phase == EffectPhase::Backdrop)
    {
        stages.push(FrameStage::ClearBackdrop);
        stages.push(FrameStage::LoadWidgets);
    } else {
        stages.push(FrameStage::ClearWidgets);
    }
    if !ranges.is_empty() {
        stages.push(FrameStage::CopyBackdrop);
        stages.push(FrameStage::AdvanceHistory);
        stages.push(FrameStage::LoadOverlay);
    }
    stages
}

impl Gpu {
    pub(crate) fn clear_surface(&self, surface: &dyn crate::surface::Surface) -> bool {
        let Target::Surface(target) = &self.target else {
            return true;
        };
        let frame = match target.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                target.configure(&self.device, &self.config);
                surface.redraw();
                return false;
            }
            _ => return false,
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("brul-window"),
            });
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("brul-clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(GpuColor(self.background).into()),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }

        self.queue.submit(Some(encoder.finish()));
        surface.pre_present_notify();
        self.queue.present(frame);
        true
    }

    pub(crate) fn render(
        &mut self,
        surface: &dyn crate::surface::Surface,
        snapshot: &Scene,
        engine: &mut TextEngine,
        dirty: &Dirty,
        context: FrameContext<'_>,
        mut stages: Option<&mut FrameStages>,
    ) -> bool {
        let (width, height) = surface.size();
        let atlas;
        let shape_count;
        let decor_count;
        let glyph_count;
        let image_ranges;
        {
            let _mark = Mark::new(stages.as_deref_mut(), Stage::GpuBuffers);
            let uploads = self.frame.update(snapshot, engine, dirty, context.scale);
            atlas = engine.atlas();
            let clip_len = self.frame.buffer(CLIP).len();
            let shape_len = self.frame.buffer(SHAPE).len();
            let decor_len = self.frame.buffer(DECOR).len();
            let glyph_len = self.frame.buffer(GLYPH).len();
            let image_len = self.frame.buffer(IMAGE).len();
            let instance_len = shape_len + decor_len;
            let quad_len = glyph_len + image_len;
            let clip_grown = ensure_buffer(
                &self.device,
                &mut self.clip_buffer,
                &mut self.clip_capacity,
                clip_len,
                "brul-clips",
            );
            let instance_grown = ensure_buffer(
                &self.device,
                &mut self.instance_buffer,
                &mut self.instance_capacity,
                instance_len,
                "brul-shape-instances",
            );
            let quad_grown = ensure_buffer(
                &self.device,
                &mut self.quad_buffer,
                &mut self.quad_capacity,
                quad_len,
                "brul-quad-instances",
            );
            if clip_grown || quad_grown {
                self.textures.invalidate();
            }
            if clip_grown {
                self.queue
                    .write_buffer(&self.clip_buffer, 0, self.frame.buffer(CLIP));
            }
            if instance_grown {
                write_split(
                    &self.queue,
                    &self.instance_buffer,
                    self.frame.buffer(SHAPE),
                    self.frame.buffer(DECOR),
                    0,
                    instance_len,
                );
            }
            if quad_grown {
                write_split(
                    &self.queue,
                    &self.quad_buffer,
                    self.frame.buffer(GLYPH),
                    self.frame.buffer(IMAGE),
                    0,
                    quad_len,
                );
            }
            let grown = [clip_grown, instance_grown, quad_grown];
            let mut ranges: [Option<(usize, usize)>; 3] = [None; 3];
            for upload in &uploads {
                let (physical, offset, end) = physical_range(upload, shape_len, glyph_len);
                if !grown[physical] {
                    merge_range(&mut ranges[physical], offset, end);
                }
            }
            if let Some((offset, end)) = ranges[0] {
                self.queue.write_buffer(
                    &self.clip_buffer,
                    offset as u64,
                    &self.frame.buffer(CLIP)[offset..end],
                );
            }
            if let Some((offset, end)) = ranges[1] {
                write_split(
                    &self.queue,
                    &self.instance_buffer,
                    self.frame.buffer(SHAPE),
                    self.frame.buffer(DECOR),
                    offset,
                    end,
                );
            }
            if let Some((offset, end)) = ranges[2] {
                write_split(
                    &self.queue,
                    &self.quad_buffer,
                    self.frame.buffer(GLYPH),
                    self.frame.buffer(IMAGE),
                    offset,
                    end,
                );
            }
            if self.shape_bind_group.is_none() || clip_grown || instance_grown {
                self.shape_bind_group =
                    Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("brul-shape-bind-group"),
                        layout: &self.shape_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &self.viewport_buffer,
                                    offset: 0,
                                    size: None,
                                }),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &self.instance_buffer,
                                    offset: 0,
                                    size: None,
                                }),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &self.clip_buffer,
                                    offset: 0,
                                    size: None,
                                }),
                            },
                        ],
                    }));
            }
            let w = f32::to_ne_bytes(width as f32);
            let h = f32::to_ne_bytes(height as f32);
            let viewport = [w[0], w[1], w[2], w[3], h[0], h[1], h[2], h[3]];
            if self.viewport != viewport {
                self.queue.write_buffer(&self.viewport_buffer, 0, &viewport);
                self.viewport = viewport;
            }
            if self.effects_enabled {
                let mut effects_changed = dirty.is_full();
                if !effects_changed {
                    for id in dirty.ids() {
                        let active = snapshot.index.get(&id).is_some_and(|&i| {
                            let node = &snapshot.items[i];
                            node.effect.as_ref().is_some_and(|spec| {
                                node.width > 0
                                    && node.height > 0
                                    && context.effects.get(spec.name).is_some()
                            })
                        });
                        let was_present = self.effect_nodes.remove(&id);
                        effects_changed |= active || was_present;
                        if active {
                            self.effect_nodes.insert(id);
                        }
                    }
                }
                if effects_changed {
                    let (instances, ranges) = super::effects::instances(snapshot, context.effects);
                    self.effect_nodes = snapshot
                        .items
                        .iter()
                        .filter(|node| {
                            node.effect.as_ref().is_some_and(|spec| {
                                node.width > 0
                                    && node.height > 0
                                    && context.effects.get(spec.name).is_some()
                            })
                        })
                        .map(|node| node.id)
                        .collect();
                    self.effect_instances = instances;
                    self.effect_ranges = ranges;
                }
                let mut writer = super::effects::EffectWriter::new(
                    &self.device,
                    &self.queue,
                    &self.effect_uniform_buffer,
                    &mut self.effect_buffer,
                    &mut self.effect_capacity,
                );
                self.effect_uploads.sync(
                    &mut writer,
                    context.clock,
                    [width as f32, height as f32, 0.0, 0.0],
                    &self.effect_instances,
                );
                self.effect_ranges.retain(|range| {
                    let Some(def) = context.effects.get(range.name) else {
                        return false;
                    };
                    if self.effect_pipelines.contains_key(range.name) {
                        return true;
                    }
                    match super::effects::pipeline(
                        &self.device,
                        &self.effect_empty_layout,
                        &self.effect_layout,
                        def,
                        self.config.format,
                    ) {
                        Ok(pipeline) => {
                            self.effect_pipelines.insert(range.name, pipeline);
                            true
                        }
                        Err(error) => {
                            log::warn!(
                                "effect shader rejected: effect={}, error={error:?}",
                                range.name
                            );
                            false
                        }
                    }
                });
            }
            shape_count = shape_len / brul_gpu::INSTANCE_SIZE as usize;
            decor_count = decor_len / brul_gpu::INSTANCE_SIZE as usize;
            glyph_count = glyph_len / brul_gpu::TEXTURE_INSTANCE_SIZE as usize;
            image_ranges = self
                .frame
                .images()
                .iter()
                .map(|(start, count, texture)| {
                    (*start + glyph_count as u32, *count, Rc::clone(texture))
                })
                .collect();
        }
        let _mark = Mark::new(stages, Stage::Submit);
        let effect_ranges = self.effect_ranges.clone();
        self.present_frame(
            surface,
            (width.max(1), height.max(1)),
            atlas,
            (shape_count, decor_count, glyph_count),
            image_ranges,
            &effect_ranges,
        )
    }

    fn draw_widgets<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        (shape_count, decor_count, glyph_count): (usize, usize, usize),
        shape_bind_group: &'a wgpu::BindGroup,
        glyph_bind_group: Option<&'a wgpu::BindGroup>,
        image_ranges: &'a [(u32, u32, Rc<Texture>)],
        image_bind_groups: &'a [wgpu::BindGroup],
    ) {
        if shape_count > 0 {
            pass.set_pipeline(&self.shape_pipeline);
            pass.set_bind_group(0, shape_bind_group, &[]);
            pass.draw(0..6, 0..shape_count as u32);
        }
        if decor_count > 0 {
            pass.set_pipeline(&self.shape_pipeline);
            pass.set_bind_group(0, shape_bind_group, &[]);
            pass.draw(0..6, shape_count as u32..(shape_count + decor_count) as u32);
        }
        if glyph_count > 0 || image_ranges.iter().any(|(_, count, _)| *count > 0) {
            pass.set_pipeline(&self.quad_pipeline);
            if let Some(group) = glyph_bind_group {
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..6, 0..glyph_count as u32);
            }
            for ((start, count, _), group) in image_ranges.iter().zip(image_bind_groups) {
                if *count == 0 {
                    continue;
                }
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..6, *start..*start + *count);
            }
        }
    }

    fn draw_effects<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        ranges: &[EffectRange],
        history: &'a wgpu::TextureView,
    ) {
        for range in ranges {
            let Some(pipeline) = self.effect_pipelines.get(range.name) else {
                continue;
            };
            let group = super::effects::bind_group(
                &self.device,
                &self.effect_layout,
                &self.effect_uniform_buffer,
                &self.effect_buffer,
                &self.effect_backdrop_view,
                history,
                &self.effect_sampler,
            );
            pass.set_pipeline(&pipeline.main);
            pass.set_bind_group(0, &self.effect_empty_group, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.draw(0..6, range.start..range.start + range.count);
        }
    }

    fn present_frame(
        &mut self,
        surface: &dyn crate::surface::Surface,
        (width, height): (u32, u32),
        atlas: &Atlas,
        (shape_count, decor_count, glyph_count): (usize, usize, usize),
        image_ranges: Vec<(u32, u32, Rc<Texture>)>,
        effect_ranges: &[EffectRange],
    ) -> bool {
        self.textures.tick();
        let glyph_bind_group = (glyph_count > 0).then(|| {
            self.textures
                .atlas(
                    atlas,
                    &Resources {
                        device: &self.device,
                        queue: &self.queue,
                        viewport: &self.viewport_buffer,
                        clips: &self.clip_buffer,
                        instances: &self.quad_buffer,
                    },
                )
                .clone()
        });
        let mut image_bind_groups = Vec::with_capacity(image_ranges.len());
        for (_, _, texture) in &image_ranges {
            image_bind_groups.push(
                self.textures
                    .image(
                        texture,
                        &Resources {
                            device: &self.device,
                            queue: &self.queue,
                            viewport: &self.viewport_buffer,
                            clips: &self.clip_buffer,
                            instances: &self.quad_buffer,
                        },
                    )
                    .clone(),
            );
        }

        let shape_bind_group = self.shape_bind_group.as_ref().expect("shape bind group");
        let target_frame = match &self.target {
            Target::Surface(target) => {
                let frame = match target.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(frame)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
                    wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                        target.configure(&self.device, &self.config);
                        surface.redraw();
                        return false;
                    }
                    _ => return false,
                };
                FrameTarget::Surface(frame)
            }
            Target::Offscreen(texture) => FrameTarget::Offscreen(texture),
        };
        let texture = target_frame.texture();
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let stages = frame_stages(effect_ranges);
        let has_effects = !effect_ranges.is_empty();
        let backdrop = stages.contains(&FrameStage::ClearBackdrop);
        let load_widgets = stages.contains(&FrameStage::LoadWidgets);
        let read = self.effect_history_write;
        let write = 1 - read;
        let backdrop_ranges: Vec<_> = effect_ranges
            .iter()
            .filter(|range| range.phase == EffectPhase::Backdrop)
            .copied()
            .collect();
        let overlay_ranges: Vec<_> = effect_ranges
            .iter()
            .filter(|range| range.phase == EffectPhase::Overlay)
            .copied()
            .collect();
        let load_op = |clear: bool| {
            if clear {
                wgpu::LoadOp::Clear(GpuColor(self.background).into())
            } else {
                wgpu::LoadOp::Load
            }
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("brul-present"),
            });
        if backdrop {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("brul-effect-backdrop"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: load_op(true),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.draw_effects(
                &mut pass,
                &backdrop_ranges,
                &self.effect_history_views[read],
            );
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("brul-present"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: load_op(!load_widgets),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.draw_widgets(
                &mut pass,
                (shape_count, decor_count, glyph_count),
                shape_bind_group,
                glyph_bind_group.as_ref(),
                &image_ranges,
                &image_bind_groups,
            );
        }

        if has_effects {
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &self.effect_backdrop,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            let advancing: Vec<_> = effect_ranges
                .iter()
                .filter(|range| {
                    self.effect_pipelines
                        .get(range.name)
                        .and_then(|pipeline| pipeline.advance.as_ref())
                        .is_some()
                })
                .collect();
            if !advancing.is_empty() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("brul-effect-advance"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.effect_history_views[write],
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                for range in advancing {
                    let Some(pipeline) = self.effect_pipelines.get(range.name) else {
                        continue;
                    };
                    let Some(advance) = pipeline.advance.as_ref() else {
                        continue;
                    };
                    let group = super::effects::bind_group(
                        &self.device,
                        &self.effect_layout,
                        &self.effect_uniform_buffer,
                        &self.effect_buffer,
                        &self.effect_backdrop_view,
                        &self.effect_history_views[read],
                        &self.effect_sampler,
                    );
                    pass.set_pipeline(advance);
                    pass.set_bind_group(0, &self.effect_empty_group, &[]);
                    pass.set_bind_group(1, &group, &[]);
                    pass.draw(0..6, range.start..range.start + range.count);
                }
            }
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("brul-effect-overlay"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                self.draw_effects(
                    &mut pass,
                    &overlay_ranges,
                    &self.effect_history_views[write],
                );
            }
            self.effect_history_write = write;
        }

        self.queue.submit(Some(encoder.finish()));
        if self.capture && self.captured.is_none() {
            self.captured = self.readback(texture, width, height);
        }
        target_frame.present(surface, &self.queue);
        true
    }
}

enum FrameTarget<'a> {
    Surface(wgpu::SurfaceTexture),
    Offscreen(&'a wgpu::Texture),
}

impl FrameTarget<'_> {
    fn texture(&self) -> &wgpu::Texture {
        match self {
            Self::Surface(frame) => &frame.texture,
            Self::Offscreen(texture) => texture,
        }
    }

    fn present(self, surface: &dyn crate::surface::Surface, queue: &wgpu::Queue) {
        if let Self::Surface(frame) = self {
            surface.pre_present_notify();
            queue.present(frame);
        }
    }
}

fn ensure_buffer(
    device: &wgpu::Device,
    buffer: &mut wgpu::Buffer,
    capacity: &mut usize,
    len: usize,
    label: &'static str,
) -> bool {
    if len <= *capacity {
        return false;
    }
    *buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: len as u64,
        usage: brul_gpu::instance_usage(),
        mapped_at_creation: false,
    });
    *capacity = len;
    true
}

fn physical_range(upload: &Upload, shape_len: usize, glyph_len: usize) -> (usize, usize, usize) {
    let base = match upload.buffer {
        DECOR => shape_len,
        IMAGE => glyph_len,
        _ => 0,
    };
    let physical = match upload.buffer {
        CLIP => 0,
        SHAPE | DECOR => 1,
        _ => 2,
    };
    (
        physical,
        base + upload.offset,
        base + upload.offset + upload.len,
    )
}

fn merge_range(range: &mut Option<(usize, usize)>, offset: usize, end: usize) {
    *range = Some(match *range {
        Some((start, previous_end)) => (start.min(offset), previous_end.max(end)),
        None => (offset, end),
    });
}

fn write_split(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    left: &[u8],
    right: &[u8],
    offset: usize,
    end: usize,
) {
    if end <= left.len() {
        queue.write_buffer(buffer, offset as u64, &left[offset..end]);
    } else if offset >= left.len() {
        let split = left.len();
        queue.write_buffer(buffer, offset as u64, &right[offset - split..end - split]);
    } else {
        let split = left.len();
        let mut bytes = left[offset..].to_vec();
        bytes.extend_from_slice(&right[..end - split]);
        queue.write_buffer(buffer, offset as u64, &bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_ranges_render_before_widgets() {
        let backdrop = EffectRange {
            name: "sky",
            phase: EffectPhase::Backdrop,
            start: 0,
            count: 1,
        };
        let overlay = EffectRange {
            name: "glow",
            phase: EffectPhase::Overlay,
            start: 1,
            count: 1,
        };
        assert_eq!(
            frame_stages(&[backdrop, overlay]),
            vec![
                FrameStage::ClearBackdrop,
                FrameStage::LoadWidgets,
                FrameStage::CopyBackdrop,
                FrameStage::AdvanceHistory,
                FrameStage::LoadOverlay,
            ]
        );
        assert_eq!(
            frame_stages(&[overlay]),
            vec![
                FrameStage::ClearWidgets,
                FrameStage::CopyBackdrop,
                FrameStage::AdvanceHistory,
                FrameStage::LoadOverlay,
            ]
        );
        assert_eq!(frame_stages(&[]), vec![FrameStage::ClearWidgets]);
    }
}
