use std::time::Duration;

use brul_gpu::effect::{EffectClock, Effects};
use brul_gui::{Cursor, Size, TextEngine, WidgetTree};
use wgpu::DeviceType;

use crate::capture::straight_rgba;
use crate::frame::{FrameBuffers, FramePolicy, FrameRequest, PresentState};
use crate::gpu::{Gpu, GpuDevice, GpuTarget};
use crate::perf;
use crate::surface::{Renderer, Surface};
use crate::window::{Backend, RawDraw, WindowConfig, WindowError};

pub use crate::frame::{FrameStages, Stage};

pub struct Headless {
    size: Size,
    engine: Option<TextEngine>,
    surface: HeadlessSurface,
    renderer: Renderer,
    frame: FrameBuffers,
    present: PresentState,
    stages: FrameStages,
    effects: Effects,
    elapsed: Duration,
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
            engine: Some(TextEngine::new()),
            surface: HeadlessSurface { width, height },
            renderer: Renderer::Gpu(Box::new(gpu)),
            frame: FrameBuffers::default(),
            present: PresentState::default(),
            stages: FrameStages::default(),
            effects: config.effects,
            elapsed: Duration::ZERO,
        })
    }

    pub fn raw(config: WindowConfig, size: Size) -> Result<Self, WindowError> {
        perf::start();
        if config.settings.backend != Backend::Gpu {
            return Err(WindowError::RawBackend);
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
        let target = GpuTarget::offscreen(&shared, width, height, config.background())?;
        Ok(Self {
            size,
            engine: None,
            surface: HeadlessSurface { width, height },
            renderer: Renderer::RawGpu(target),
            frame: FrameBuffers::default(),
            present: PresentState::default(),
            stages: FrameStages::default(),
            effects: Effects::default(),
            elapsed: Duration::ZERO,
        })
    }

    pub fn render_raw(&mut self, draw: &mut dyn RawDraw) -> Result<(), WindowError> {
        self.renderer.render_raw(&self.surface, 1.0, draw)?;
        perf::startup(Backend::Gpu, 1.0, self.size.width, self.size.height);
        Ok(())
    }

    pub fn layout(&mut self, tree: &mut WidgetTree) -> Result<(), WindowError> {
        let Some(engine) = self.engine.as_mut() else {
            return Err(WindowError::Headless(
                "headless capture has no widget tree".to_owned(),
            ));
        };
        tree.layout(engine, self.size, 1.0)
            .map_err(WindowError::Widgets)
    }

    pub fn sync(&mut self, tree: &mut WidgetTree, advance: Duration) -> Result<(), WindowError> {
        self.elapsed += advance;
        let Some(engine) = self.engine.as_mut() else {
            return Err(WindowError::Headless(
                "headless capture has no widget tree".to_owned(),
            ));
        };
        self.frame
            .sync(tree, engine, &self.surface, advance, Some(&mut self.stages))
    }

    pub fn render(&mut self, tree: &mut WidgetTree, advance: Duration) -> Result<(), WindowError> {
        self.render_with_policy(tree, advance, FramePolicy::Forced)?;
        Ok(())
    }

    pub fn render_if_dirty(
        &mut self,
        tree: &mut WidgetTree,
        advance: Duration,
    ) -> Result<bool, WindowError> {
        self.render_with_policy(tree, advance, FramePolicy::Incremental)
    }

    fn render_with_policy(
        &mut self,
        tree: &mut WidgetTree,
        advance: Duration,
        policy: FramePolicy,
    ) -> Result<bool, WindowError> {
        self.elapsed += advance;
        let Some(engine) = self.engine.as_mut() else {
            return Err(WindowError::Headless(
                "headless capture has no widget tree".to_owned(),
            ));
        };
        let Some(frame) = self.frame.begin(
            tree,
            engine,
            &self.surface,
            FrameRequest {
                advance,
                clock: EffectClock {
                    time: self.elapsed.as_secs_f32(),
                },
                effects: &self.effects,
                scale: 1.0,
                policy,
            },
            Some(&mut self.stages),
            self.present.presented(),
        )?
        else {
            return Ok(false);
        };
        self.present.present(
            &frame,
            &self.surface,
            &mut self.renderer,
            engine,
            Backend::Gpu,
            Some(&mut self.stages),
        );
        perf::startup(Backend::Gpu, 1.0, self.size.width, self.size.height);
        Ok(true)
    }

    pub fn take_stages(&mut self) -> FrameStages {
        std::mem::take(&mut self.stages)
    }

    pub fn pixels(&self) -> Option<Vec<u8>> {
        let pixels = match &self.renderer {
            Renderer::Gpu(gpu) => gpu.readback_target()?,
            Renderer::RawGpu(target) => target.readback_target()?,
            _ => return None,
        };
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
