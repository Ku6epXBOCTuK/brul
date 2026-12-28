use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use brul_frame::GpuContext;
use brul_gpu::GpuColor;
use brul_gui::Color;

#[cfg(debug_assertions)]
use crate::capture::PixelFormat;
use crate::surface::Surface;
use crate::window::{RawDraw, WindowError};

use super::GpuDevice;
use super::device::size_change;

pub(crate) struct OffscreenTarget {
    pub(crate) texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
}

impl OffscreenTarget {
    fn new(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> Self {
        let texture = super::device::offscreen_texture(device, width, height, format, usage);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view }
    }
}

pub(crate) enum Target {
    Surface(wgpu::Surface<'static>),
    Offscreen(OffscreenTarget),
}

pub(super) enum FrameTarget<'a> {
    Surface(wgpu::SurfaceTexture),
    Offscreen(&'a OffscreenTarget),
}

impl FrameTarget<'_> {
    pub(super) fn texture(&self) -> &wgpu::Texture {
        match self {
            Self::Surface(frame) => &frame.texture,
            Self::Offscreen(target) => &target.texture,
        }
    }

    pub(super) fn view(&self) -> Cow<'_, wgpu::TextureView> {
        match self {
            Self::Surface(frame) => Cow::Owned(
                frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default()),
            ),
            Self::Offscreen(target) => Cow::Borrowed(&target.view),
        }
    }

    pub(super) fn present(self, surface: &dyn Surface, queue: &wgpu::Queue) {
        if let Self::Surface(frame) = self {
            surface.pre_present_notify();
            queue.present(frame);
        }
    }
}

pub(crate) struct GpuTarget {
    pub(crate) background: Color,
    pub(crate) target: Target,
    pub(crate) context: GpuContext,
    _instance: wgpu::Instance,
    pub(crate) config: wgpu::SurfaceConfiguration,
    #[cfg(debug_assertions)]
    capture_format: PixelFormat,
    #[cfg(debug_assertions)]
    capture_premultiplied: bool,
    pub(crate) effects_enabled: bool,
    pub(crate) capture: bool,
    pub(crate) captured: Option<Vec<u8>>,
}

impl GpuTarget {
    pub(crate) fn context(&self) -> &GpuContext {
        &self.context
    }

    pub(crate) fn device(&self) -> &wgpu::Device {
        self.context.device()
    }

    pub(crate) fn queue(&self) -> &wgpu::Queue {
        self.context.queue()
    }

    pub(crate) fn surface(
        shared: &GpuDevice,
        surface: wgpu::Surface<'static>,
        size: (u32, u32),
        background: Color,
    ) -> Result<Self, WindowError> {
        let capabilities = surface.get_capabilities(&shared.adapter);
        let mut config = surface
            .get_default_config(&shared.adapter, size.0.max(1), size.1.max(1))
            .ok_or(WindowError::NoSurfaceConfig)?;
        config.alpha_mode = super::device::alpha_mode(&capabilities);
        let unorm = super::device::unorm_format(config.format);
        if capabilities.formats.contains(&unorm) {
            config.format = unorm;
        }
        config.desired_maximum_frame_latency = 1;
        if capabilities.usages.contains(wgpu::TextureUsages::COPY_SRC) {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        Self::new(shared, Target::Surface(surface), config, background)
    }

    pub(crate) fn offscreen(
        shared: &GpuDevice,
        width: u32,
        height: u32,
        background: Color,
    ) -> Result<Self, WindowError> {
        let width = width.max(1);
        let height = height.max(1);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST;
        let offscreen = OffscreenTarget::new(shared.context.device(), width, height, format, usage);
        let config = wgpu::SurfaceConfiguration {
            usage,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            desired_maximum_frame_latency: 1,
            view_formats: vec![],
        };
        Self::new(shared, Target::Offscreen(offscreen), config, background)
    }

    fn new(
        shared: &GpuDevice,
        target: Target,
        config: wgpu::SurfaceConfiguration,
        background: Color,
    ) -> Result<Self, WindowError> {
        let surface_copy = match &target {
            Target::Surface(surface) => surface
                .get_capabilities(&shared.adapter)
                .usages
                .contains(wgpu::TextureUsages::COPY_SRC),
            Target::Offscreen(_) => true,
        };
        let wants_capture = crate::perf::dump_path().is_some();
        let capture = wants_capture && surface_copy;
        if wants_capture && !surface_copy {
            log::warn!("surface cannot be read back, frame dump is disabled");
        }
        let effects_enabled = surface_copy;
        if !effects_enabled {
            log::warn!("surface cannot be copied, GPU effects are disabled");
        }
        #[cfg(debug_assertions)]
        let capture_format = match config.format {
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => {
                PixelFormat::Bgra8
            }
            _ => PixelFormat::Rgba8,
        };
        #[cfg(debug_assertions)]
        let capture_premultiplied = matches!(target, Target::Offscreen(_))
            || config.alpha_mode == wgpu::CompositeAlphaMode::PreMultiplied;
        if let Target::Surface(surface) = &target {
            let started = Instant::now();
            surface.configure(shared.context.device(), &config);
            crate::perf::gpu_window(started.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(Self {
            background,
            target,
            context: shared.context.clone(),
            _instance: shared.instance.clone(),
            config,
            #[cfg(debug_assertions)]
            capture_format,
            #[cfg(debug_assertions)]
            capture_premultiplied,
            effects_enabled,
            capture,
            captured: None,
        })
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        let Some((width, height)) =
            size_change((self.config.width, self.config.height), width, height)
        else {
            return;
        };
        self.config.width = width;
        self.config.height = height;
        if let Target::Surface(surface) = &self.target {
            surface.configure(self.device(), &self.config);
        } else {
            self.target = Target::Offscreen(OffscreenTarget::new(
                self.device(),
                width,
                height,
                self.config.format,
                self.config.usage,
            ));
        }
    }

    pub(crate) fn clear_surface(&self, surface: &dyn Surface) -> bool {
        let Target::Surface(target) = &self.target else {
            return true;
        };
        let frame = match target.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                target.configure(self.device(), &self.config);
                surface.redraw();
                return false;
            }
            _ => return false,
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device()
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

        self.queue().submit(Some(encoder.finish()));
        surface.pre_present_notify();
        self.queue().present(frame);
        true
    }

    pub(crate) fn render_raw(
        &mut self,
        surface: &dyn Surface,
        scale_factor: f64,
        draw: &mut dyn RawDraw,
    ) -> Result<(), WindowError> {
        let target_frame = match &self.target {
            Target::Surface(target) => match target.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => FrameTarget::Surface(frame),
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    target.configure(self.device(), &self.config);
                    surface.redraw();
                    return Ok(());
                }
                _ => return Ok(()),
            },
            Target::Offscreen(offscreen) => FrameTarget::Offscreen(offscreen),
        };
        let texture = target_frame.texture();
        let view = target_frame.view();
        {
            let frame = crate::window::GpuFrame {
                device: self.device(),
                queue: self.queue(),
                texture,
                view: &view,
                format: self.config.format,
                width: texture.width(),
                height: texture.height(),
                scale_factor,
            };
            draw.draw(&frame)?;
        }
        #[cfg(debug_assertions)]
        if self.capture && self.captured.is_none() {
            self.captured = self.readback(texture, self.config.width, self.config.height);
        }
        target_frame.present(surface, self.queue());
        Ok(())
    }

    pub(crate) fn readback_target(&self) -> Option<Vec<u8>> {
        let Target::Offscreen(offscreen) = &self.target else {
            return None;
        };
        self.readback(&offscreen.texture, self.config.width, self.config.height)
    }

    #[cfg(debug_assertions)]
    pub(crate) fn arm_capture(&mut self) {
        self.captured = None;
        self.capture = true;
    }

    #[cfg(debug_assertions)]
    pub(crate) fn capture_format(&self) -> PixelFormat {
        self.capture_format
    }

    #[cfg(debug_assertions)]
    pub(crate) fn capture_premultiplied(&self) -> bool {
        self.capture_premultiplied
    }

    pub(crate) fn capture(&mut self) -> Option<Vec<u8>> {
        self.captured.take()
    }

    pub(super) fn readback(
        &self,
        texture: &wgpu::Texture,
        width: u32,
        height: u32,
    ) -> Option<Vec<u8>> {
        let stride = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("brul-frame-readback"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("brul-frame-readback"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue().submit(Some(encoder.finish()));
        let done = Arc::new(AtomicBool::new(false));
        buffer.map_async(wgpu::MapMode::Read, 0..buffer.size(), {
            let done = Arc::clone(&done);
            move |_| done.store(true, Ordering::SeqCst)
        });
        while !done.load(Ordering::SeqCst) {
            let _ = self.device().poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            });
        }
        let view = buffer.get_mapped_range(..).ok()?;
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        for row in view.chunks(stride as usize).take(height as usize) {
            pixels.extend_from_slice(&row[..width as usize * 4]);
        }
        drop(view);
        buffer.unmap();
        Some(pixels)
    }
}
