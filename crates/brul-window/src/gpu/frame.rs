use brul_gpu::GpuColor;
use brul_gpu::effect::EffectPhase;
use brul_gui::{Atlas, Dirty, Scene, TextEngine};

use crate::frame::{FrameStages, Mark, Stage};
use crate::gpu_frame::{Buffer, DrawCounts, ImageRange};
use crate::surface::FrameContext;

use super::effects::EffectRange;
use super::textures::Resources;
use super::{Gpu, Target};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrameStage {
    ClearBackdrop,
    ClearWidgets,
    LoadWidgets,
    CopyBackdrop,
    AdvanceHistory,
    LoadOverlay,
}

#[derive(Default)]
pub(super) struct FrameScratch {
    pub(super) image_ranges: Vec<ImageRange>,
    image_bind_groups: Vec<wgpu::BindGroup>,
    stages: Vec<FrameStage>,
    backdrop_ranges: Vec<EffectRange>,
    overlay_ranges: Vec<EffectRange>,
    advancing: Vec<usize>,
    effect_bind_groups: [Option<wgpu::BindGroup>; 2],
}

fn frame_stages(ranges: &[EffectRange], out: &mut Vec<FrameStage>) {
    out.clear();
    if ranges
        .iter()
        .any(|range| range.phase == EffectPhase::Backdrop)
    {
        out.push(FrameStage::ClearBackdrop);
        out.push(FrameStage::LoadWidgets);
    } else {
        out.push(FrameStage::ClearWidgets);
    }
    if !ranges.is_empty() {
        out.push(FrameStage::CopyBackdrop);
        out.push(FrameStage::AdvanceHistory);
        out.push(FrameStage::LoadOverlay);
    }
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
        let counts: DrawCounts;
        {
            let _mark = Mark::new(stages.as_deref_mut(), Stage::GpuBuffers);
            self.frame.update(snapshot, engine, dirty, context.scale);
            atlas = engine.atlas();
            let mut grown = [false; Buffer::ALL.len()];
            for buffer in Buffer::ALL {
                grown[buffer as usize] = self.ensure_frame_buffer(buffer);
            }
            if grown[Buffer::Clip as usize]
                || grown[Buffer::Instance as usize]
                || grown[Buffer::Quad as usize]
                || grown[Buffer::QuadIndex as usize]
            {
                self.textures.invalidate();
            }
            for buffer in Buffer::ALL {
                if grown[buffer as usize] {
                    let len = self.frame.length(buffer);
                    if len > 0 {
                        self.write_frame_buffer(buffer, 0, &self.frame.buffer(buffer)[..len]);
                    }
                }
            }
            for upload in self.frame.uploads() {
                if !grown[upload.buffer as usize] {
                    self.write_frame_buffer(
                        upload.buffer,
                        upload.offset,
                        &self.frame.buffer(upload.buffer)
                            [upload.offset..upload.offset + upload.len],
                    );
                }
            }
            if self.shape_bind_group.is_none()
                || grown[Buffer::Clip as usize]
                || grown[Buffer::Instance as usize]
                || grown[Buffer::ShapeIndex as usize]
            {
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
                            wgpu::BindGroupEntry {
                                binding: 3,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &self.shape_index_buffer,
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
                    for id in dirty {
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
                let effect_capacity = self.effect_capacity;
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
                if self.effect_capacity != effect_capacity {
                    self.scratch.effect_bind_groups = [None, None];
                }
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
            counts = self.frame.counts();
            self.scratch.image_ranges.clear();
            self.scratch
                .image_ranges
                .extend_from_slice(self.frame.images());
        }
        let _mark = Mark::new(stages, Stage::Submit);
        let effect_ranges = std::mem::take(&mut self.effect_ranges);
        let presented = self.present_frame(
            surface,
            (width.max(1), height.max(1)),
            atlas,
            counts,
            &effect_ranges,
        );
        self.effect_ranges = effect_ranges;
        presented
    }

    fn draw_widgets<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        counts: DrawCounts,
        shape_bind_group: &'a wgpu::BindGroup,
        glyph_bind_group: Option<&'a wgpu::BindGroup>,
        image_ranges: &'a [ImageRange],
        image_bind_groups: &'a [wgpu::BindGroup],
    ) {
        if counts.shapes > 0 {
            pass.set_pipeline(&self.shape_pipeline);
            pass.set_bind_group(0, shape_bind_group, &[]);
            pass.draw(0..6, 0..counts.shapes as u32);
        }
        if counts.glyphs > 0 || image_ranges.iter().any(|image| image.count > 0) {
            pass.set_pipeline(&self.quad_pipeline);
            if let Some(group) = glyph_bind_group {
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..6, 0..counts.glyphs as u32);
            }
            for (image, group) in image_ranges.iter().zip(image_bind_groups) {
                if image.count == 0 {
                    continue;
                }
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..6, image.start..image.start + image.count);
            }
        }
    }

    fn draw_effects<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        ranges: &[EffectRange],
        group: &'a wgpu::BindGroup,
    ) {
        for range in ranges {
            let Some(pipeline) = self.effect_pipelines.get(range.name) else {
                continue;
            };
            pass.set_pipeline(&pipeline.main);
            pass.set_bind_group(0, &self.effect_empty_group, &[]);
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..6, range.start..range.start + range.count);
        }
    }

    fn present_frame(
        &mut self,
        surface: &dyn crate::surface::Surface,
        size: (u32, u32),
        atlas: &Atlas,
        counts: DrawCounts,
        effect_ranges: &[EffectRange],
    ) -> bool {
        let mut scratch = std::mem::take(&mut self.scratch);
        let presented =
            self.present_frame_with(surface, size, atlas, counts, effect_ranges, &mut scratch);
        self.scratch = scratch;
        presented
    }

    fn present_frame_with(
        &mut self,
        surface: &dyn crate::surface::Surface,
        (width, height): (u32, u32),
        atlas: &Atlas,
        counts: DrawCounts,
        effect_ranges: &[EffectRange],
        scratch: &mut FrameScratch,
    ) -> bool {
        let FrameScratch {
            image_ranges,
            image_bind_groups,
            stages,
            backdrop_ranges,
            overlay_ranges,
            advancing,
            effect_bind_groups,
        } = scratch;
        self.textures.tick();
        let res = Resources {
            device: &self.device,
            queue: &self.queue,
            viewport: &self.viewport_buffer,
            clips: &self.clip_buffer,
            instances: &self.quad_buffer,
            quad_index: &self.quad_index_buffer,
        };
        let glyph_bind_group =
            (counts.glyphs > 0).then(|| self.textures.atlas(atlas, &res).clone());
        image_bind_groups.clear();
        image_bind_groups.reserve(image_ranges.len());
        for image in &*image_ranges {
            image_bind_groups.push(self.textures.image(&image.texture, &res).clone());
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
        frame_stages(effect_ranges, stages);
        let has_effects = !effect_ranges.is_empty();
        let backdrop = stages.contains(&FrameStage::ClearBackdrop);
        let load_widgets = stages.contains(&FrameStage::LoadWidgets);
        let read = self.effect_history_write;
        let write = 1 - read;
        backdrop_ranges.clear();
        backdrop_ranges.extend(
            effect_ranges
                .iter()
                .filter(|range| range.phase == EffectPhase::Backdrop)
                .copied(),
        );
        overlay_ranges.clear();
        overlay_ranges.extend(
            effect_ranges
                .iter()
                .filter(|range| range.phase == EffectPhase::Overlay)
                .copied(),
        );
        for (at, group) in effect_bind_groups.iter_mut().enumerate() {
            if group.is_none() {
                *group = Some(super::effects::bind_group(
                    &self.device,
                    &self.effect_layout,
                    &self.effect_uniform_buffer,
                    &self.effect_buffer,
                    &self.effect_backdrop_view,
                    &self.effect_history_views[at],
                    &self.effect_sampler,
                ));
            }
        }
        let effect_group = |at: usize| effect_bind_groups[at].as_ref().expect("effect bind group");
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
            self.draw_effects(&mut pass, backdrop_ranges, effect_group(read));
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
                counts,
                shape_bind_group,
                glyph_bind_group.as_ref(),
                image_ranges,
                image_bind_groups,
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
            advancing.clear();
            advancing.extend(
                effect_ranges
                    .iter()
                    .enumerate()
                    .filter(|(_, range)| {
                        self.effect_pipelines
                            .get(range.name)
                            .and_then(|pipeline| pipeline.advance.as_ref())
                            .is_some()
                    })
                    .map(|(at, _)| at),
            );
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
                for &at in &*advancing {
                    let range = &effect_ranges[at];
                    let Some(pipeline) = self.effect_pipelines.get(range.name) else {
                        continue;
                    };
                    let Some(advance) = pipeline.advance.as_ref() else {
                        continue;
                    };
                    pass.set_pipeline(advance);
                    pass.set_bind_group(0, &self.effect_empty_group, &[]);
                    pass.set_bind_group(1, effect_group(read), &[]);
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
                self.draw_effects(&mut pass, overlay_ranges, effect_group(write));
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

    fn ensure_frame_buffer(&mut self, buffer: Buffer) -> bool {
        let (target, capacity, label) = match buffer {
            Buffer::Clip => (&mut self.clip_buffer, &mut self.clip_capacity, "brul-clips"),
            Buffer::Instance => (
                &mut self.instance_buffer,
                &mut self.instance_capacity,
                "brul-shape-instances",
            ),
            Buffer::Quad => (
                &mut self.quad_buffer,
                &mut self.quad_capacity,
                "brul-quad-instances",
            ),
            Buffer::ShapeIndex => (
                &mut self.shape_index_buffer,
                &mut self.shape_index_capacity,
                "brul-shape-index",
            ),
            Buffer::QuadIndex => (
                &mut self.quad_index_buffer,
                &mut self.quad_index_capacity,
                "brul-quad-index",
            ),
        };
        ensure_buffer(
            &self.device,
            target,
            capacity,
            self.frame.length(buffer),
            label,
        )
    }

    fn write_frame_buffer(&self, buffer: Buffer, offset: usize, bytes: &[u8]) {
        let target = match buffer {
            Buffer::Clip => &self.clip_buffer,
            Buffer::Instance => &self.instance_buffer,
            Buffer::Quad => &self.quad_buffer,
            Buffer::ShapeIndex => &self.shape_index_buffer,
            Buffer::QuadIndex => &self.quad_index_buffer,
        };
        self.queue.write_buffer(target, offset as u64, bytes);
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
        let stages = |ranges: &[EffectRange]| {
            let mut out = Vec::new();
            frame_stages(ranges, &mut out);
            out
        };
        assert_eq!(
            stages(&[backdrop, overlay]),
            vec![
                FrameStage::ClearBackdrop,
                FrameStage::LoadWidgets,
                FrameStage::CopyBackdrop,
                FrameStage::AdvanceHistory,
                FrameStage::LoadOverlay,
            ]
        );
        assert_eq!(
            stages(&[overlay]),
            vec![
                FrameStage::ClearWidgets,
                FrameStage::CopyBackdrop,
                FrameStage::AdvanceHistory,
                FrameStage::LoadOverlay,
            ]
        );
        assert_eq!(stages(&[]), vec![FrameStage::ClearWidgets]);
    }
}
