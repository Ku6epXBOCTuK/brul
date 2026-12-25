use std::time::{Duration, Instant};

use brul_gpu::effect::{EffectClock, Effects};
use brul_gui::{Cursor, Dirty, Size, TextEngine, WidgetTree};
use wgpu::DeviceType;

use crate::capture::straight_rgba;
use crate::gpu::{Gpu, GpuDevice};
use crate::perf;
use crate::surface::{FrameContext, Renderer, Surface};
use crate::window::{Backend, WindowConfig, WindowError};

pub struct Headless {
    size: Size,
    engine: TextEngine,
    surface: HeadlessSurface,
    renderer: Renderer,
    elapsed: Duration,
    frames: u32,
    pending: Dirty,
}

impl Headless {
    pub fn new(config: WindowConfig, size: Size) -> Result<Self, WindowError> {
        perf::start();
        if config.settings.backend != Backend::Gpu {
            return Err(WindowError::Headless(
                "headless capture requires the gpu backend".to_owned(),
            ));
        }
        let width = size.width.max(1);
        let height = size.height.max(1);
        let instance = GpuDevice::instance();
        let shared = GpuDevice::new(instance, None)?;
        if shared.adapter.get_info().device_type == DeviceType::Cpu {
            return Err(WindowError::Headless(
                "hardware GPU adapter required for headless capture".to_owned(),
            ));
        }
        let gpu = Gpu::offscreen(&shared, width, height, config.background())?;
        Ok(Self {
            size,
            engine: TextEngine::new(),
            surface: HeadlessSurface { width, height },
            renderer: Renderer::Gpu(Box::new(gpu)),
            elapsed: Duration::ZERO,
            frames: 0,
            pending: Dirty::default(),
        })
    }

    pub fn layout(&mut self, tree: &mut WidgetTree) -> Result<(), WindowError> {
        tree.layout(&mut self.engine, self.size, 1.0)
            .map_err(WindowError::Widgets)
    }

    pub fn sync(&mut self, tree: &mut WidgetTree, advance: Duration) -> Result<(), WindowError> {
        self.elapsed += advance;
        tree.advance(advance);
        if !tree.has_layout() || tree.layout_dirty() {
            self.layout(tree)?;
        }
        self.pending += tree.take_dirty();
        Ok(())
    }

    pub fn render(&mut self, tree: &mut WidgetTree, advance: Duration) -> Result<(), WindowError> {
        self.sync(tree, advance)?;
        let snapshot = tree.snapshot().map_err(WindowError::Widgets)?;
        let effects = Effects::default();
        let context = FrameContext {
            clock: EffectClock {
                time: self.elapsed.as_secs_f32(),
            },
            effects: &effects,
            scale: 1.0,
        };
        let pending = std::mem::take(&mut self.pending);
        let paint = if self.frames == 0 {
            Dirty::all()
        } else {
            pending
        };
        let started = Instant::now();
        self.renderer
            .render(&self.surface, snapshot, &mut self.engine, &paint, context);
        perf::raster(Backend::Gpu, started.elapsed());
        self.frames += 1;
        perf::startup(Backend::Gpu, 1.0, self.size.width, self.size.height);
        if self.frames == 1 {
            perf::first_frame();
        }
        Ok(())
    }

    pub fn pixels(&self) -> Option<Vec<u8>> {
        let Renderer::Gpu(gpu) = &self.renderer else {
            return None;
        };
        let pixels = gpu.readback_target()?;
        Some(straight_rgba(&pixels, true))
    }
}

struct HeadlessSurface {
    width: u32,
    height: u32,
}

impl Surface for HeadlessSurface {
    fn scale_factor(&self) -> f64 {
        1.0
    }

    fn position(&self) -> Result<(i32, i32), WindowError> {
        Ok((0, 0))
    }

    fn set_position(&self, _: i32, _: i32) {}

    fn capture(&self) {}

    fn release_capture(&self) {}

    fn redraw(&self) {}

    fn set_visible(&self, _: bool) {}

    fn focus(&self) {}

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn pre_present_notify(&self) {}

    fn set_always_on_top(&self, _: bool) {}

    fn set_cursor(&self, _: Cursor) {}
}
