use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[cfg(windows)]
use std::ffi::c_void;

use brul_frame::GpuContext;
use brul_gpu::effect::{EffectClock, Effects};
use brul_gui::{Color, Cursor, Dirty, Scene, TextEngine};
#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use winit::cursor::{Cursor as WinitCursor, CursorIcon};
use winit::dpi::{PhysicalPosition, Position};
#[cfg(windows)]
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowLevel};

#[cfg(debug_assertions)]
use crate::capture::PixelFormat;
use crate::frame::FrameStages;
use crate::gpu::{Gpu, GpuDevice, GpuTarget};
use crate::software::SoftwareRenderer;
use crate::window::{Backend, WindowError};

pub(crate) trait Surface {
    fn scale_factor(&self) -> f64;
    fn position(&self) -> Result<(i32, i32), WindowError>;
    fn set_position(&self, x: i32, y: i32);
    fn capture(&self);
    fn release_capture(&self);
    fn redraw(&self);
    fn set_visible(&self, visible: bool);
    fn focus(&self);
    fn size(&self) -> (u32, u32);
    fn pre_present_notify(&self);
    fn set_always_on_top(&self, on_top: bool);
    fn set_cursor(&self, cursor: Cursor);
}

fn cursor_icon(cursor: Cursor) -> CursorIcon {
    match cursor {
        Cursor::Default => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::Move => CursorIcon::Move,
    }
}

impl Surface for Arc<dyn Window> {
    fn scale_factor(&self) -> f64 {
        Window::scale_factor(self.as_ref())
    }

    fn position(&self) -> Result<(i32, i32), WindowError> {
        let position = self.as_ref().outer_position()?;
        Ok((position.x, position.y))
    }

    fn set_position(&self, x: i32, y: i32) {
        self.as_ref()
            .set_outer_position(Position::Physical(PhysicalPosition::new(x, y)));
    }

    fn capture(&self) {
        #[cfg(windows)]
        {
            let Ok(handle) = self.as_ref().window_handle() else {
                return;
            };
            let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                return;
            };
            let _ = unsafe { SetCapture(HWND(handle.hwnd.get() as *mut c_void)) };
        }
    }

    fn release_capture(&self) {
        #[cfg(windows)]
        unsafe {
            let _ = ReleaseCapture();
        }
    }

    fn redraw(&self) {
        self.as_ref().request_redraw();
    }

    fn set_visible(&self, visible: bool) {
        self.as_ref().set_visible(visible);
        #[cfg(windows)]
        crate::layered::restore_layered_style(self);
    }

    fn focus(&self) {
        // NOTE: winit steals the foreground with a synthetic Alt via SendInput, which resets the system idle timer
        self.as_ref().focus_window();
    }

    fn size(&self) -> (u32, u32) {
        let size = self.as_ref().surface_size();
        (size.width, size.height)
    }

    fn pre_present_notify(&self) {
        self.as_ref().pre_present_notify();
    }

    fn set_always_on_top(&self, on_top: bool) {
        let level = if on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        self.as_ref().set_window_level(level);
    }

    fn set_cursor(&self, cursor: Cursor) {
        self.as_ref()
            .set_cursor(WinitCursor::Icon(cursor_icon(cursor)));
    }
}

pub(crate) struct DragState {
    pointer: (f64, f64),
    outer: (i32, i32),
}

impl DragState {
    pub(crate) fn start(surface: &dyn Surface, x: f64, y: f64) -> Result<Self, WindowError> {
        let outer = surface.position()?;
        surface.capture();
        Ok(Self {
            pointer: (x, y),
            outer,
        })
    }

    pub(crate) fn update(&mut self, surface: &dyn Surface, x: f64, y: f64) {
        let dx = (x - self.pointer.0).round() as i32;
        let dy = (y - self.pointer.1).round() as i32;
        if dx == 0 && dy == 0 {
            return;
        }
        let outer = (self.outer.0 + dx, self.outer.1 + dy);
        surface.set_position(outer.0, outer.1);
        self.pointer = (x, y);
        self.outer = outer;
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameContext<'a> {
    pub clock: EffectClock,
    pub effects: &'a Effects,
    pub scale: f32,
}

pub(crate) enum Renderer {
    Gpu(Box<Gpu>),
    RawGpu(GpuTarget),
    Software(SoftwareRenderer),
    #[cfg(test)]
    Test(Box<dyn TestRenderer>),
}

#[cfg(test)]
pub(crate) trait TestRenderer {
    fn resize(&mut self, width: u32, height: u32);
    fn clear(&mut self) -> bool;
    fn render(
        &mut self,
        snapshot: &Scene,
        engine: &mut TextEngine,
        dirty: &Dirty,
        context: FrameContext<'_>,
        stages: Option<&mut FrameStages>,
    ) -> bool;
    fn capture(&mut self) -> Option<Vec<u8>>;
}

impl Renderer {
    pub(crate) fn gpu(&self) -> Option<&GpuContext> {
        match self {
            Self::Gpu(gpu) => Some(gpu.target.context()),
            Self::RawGpu(target) => Some(target.context()),
            Self::Software(_) => None,
            #[cfg(test)]
            Self::Test(_) => None,
        }
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        match self {
            Self::Gpu(gpu) => gpu.resize(width, height),
            Self::RawGpu(target) => target.resize(width, height),
            Self::Software(software) => software.resize(width, height),
            #[cfg(test)]
            Self::Test(renderer) => renderer.resize(width, height),
        }
    }

    pub(crate) fn clear(&mut self, surface: &dyn Surface) -> bool {
        match self {
            Self::Gpu(gpu) => gpu.target.clear_surface(surface),
            Self::RawGpu(target) => target.clear_surface(surface),
            Self::Software(software) => software.clear_buffer(),
            #[cfg(test)]
            Self::Test(renderer) => renderer.clear(),
        }
    }

    pub(crate) fn render_raw(
        &mut self,
        surface: &dyn Surface,
        scale_factor: f64,
        draw: &mut dyn crate::window::RawDraw,
    ) -> Result<(), WindowError> {
        match self {
            Self::RawGpu(target) => target.render_raw(surface, scale_factor, draw),
            _ => Err(WindowError::RawBackend),
        }
    }

    pub(crate) fn render(
        &mut self,
        surface: &dyn Surface,
        snapshot: &Scene,
        engine: &mut TextEngine,
        dirty: &Dirty,
        context: FrameContext<'_>,
        stages: Option<&mut FrameStages>,
    ) -> Result<bool, WindowError> {
        match self {
            Self::Gpu(gpu) => Ok(gpu.render(surface, snapshot, engine, dirty, context, stages)),
            Self::RawGpu(_) => Ok(false),
            Self::Software(software) => {
                software.render(surface, snapshot, engine, dirty, context.scale)
            }
            #[cfg(test)]
            Self::Test(renderer) => Ok(renderer.render(snapshot, engine, dirty, context, stages)),
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn arm_capture(&mut self) {
        match self {
            Self::Gpu(gpu) => gpu.arm_capture(),
            Self::RawGpu(target) => target.arm_capture(),
            _ => {}
        }
    }

    pub(crate) fn capture(&mut self) -> Option<Vec<u8>> {
        match self {
            Self::Gpu(gpu) => gpu.capture(),
            Self::RawGpu(target) => target.capture(),
            Self::Software(software) => software.capture(),
            #[cfg(test)]
            Self::Test(renderer) => renderer.capture(),
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn capture_frame(
        &mut self,
        width: u32,
        height: u32,
    ) -> Option<crate::capture::CapturedFrame> {
        let pixels = self.capture()?;
        let (format, premultiplied) = match self {
            Self::Gpu(gpu) => (gpu.capture_format(), gpu.capture_premultiplied()),
            Self::RawGpu(target) => (target.capture_format(), target.capture_premultiplied()),
            _ => (PixelFormat::Rgba8, true),
        };
        Some(crate::capture::CapturedFrame {
            pixels,
            width,
            height,
            format,
            premultiplied,
        })
    }
}

#[derive(Clone, Default)]
pub(crate) struct RendererContext(Rc<RefCell<Option<Rc<GpuDevice>>>>);

pub(crate) struct PreparedGpu {
    shared: Rc<GpuDevice>,
    surface: wgpu::Surface<'static>,
}

impl PreparedGpu {
    pub(crate) fn context(&self) -> &GpuContext {
        &self.shared.context
    }
}

impl RendererContext {
    pub(crate) fn prepare(
        &self,
        backend: Backend,
        window: &Arc<dyn Window>,
    ) -> Result<Option<PreparedGpu>, WindowError> {
        if backend == Backend::Software {
            return Ok(None);
        }
        let (shared, surface) = self.gpu_surface(window)?;
        Ok(Some(PreparedGpu { shared, surface }))
    }

    pub(crate) fn create(
        &self,
        backend: Backend,
        window: &Arc<dyn Window>,
        background: Color,
        prepared: Option<PreparedGpu>,
    ) -> Result<Renderer, WindowError> {
        match backend {
            Backend::Software => SoftwareRenderer::new(window, background).map(Renderer::Software),
            Backend::Gpu => {
                let (shared, surface) = match prepared {
                    Some(prepared) => (prepared.shared, prepared.surface),
                    None => self.gpu_surface(window)?,
                };
                Gpu::surface(&shared, surface, surface_size(window), background)
                    .map(|gpu| Renderer::Gpu(Box::new(gpu)))
            }
        }
    }

    pub(crate) fn create_raw(
        &self,
        backend: Backend,
        window: &Arc<dyn Window>,
        background: Color,
        prepared: Option<PreparedGpu>,
    ) -> Result<Renderer, WindowError> {
        if backend != Backend::Gpu {
            return Err(WindowError::RawBackend);
        }
        let (shared, surface) = match prepared {
            Some(prepared) => (prepared.shared, prepared.surface),
            None => self.gpu_surface(window)?,
        };
        GpuTarget::surface(&shared, surface, surface_size(window), background).map(Renderer::RawGpu)
    }

    fn gpu_surface(
        &self,
        window: &Arc<dyn Window>,
    ) -> Result<(Rc<GpuDevice>, wgpu::Surface<'static>), WindowError> {
        let current = self.0.borrow().clone();
        match current {
            Some(shared) => {
                let surface = shared.instance.create_surface(Arc::clone(window))?;
                if !shared.adapter.is_surface_supported(&surface) {
                    return Err(WindowError::GpuAdapterMismatch);
                }
                Ok((shared, surface))
            }
            None => {
                let instance = GpuDevice::instance();
                let surface = instance.create_surface(Arc::clone(window))?;
                let shared = Rc::new(GpuDevice::new(instance, Some(&surface))?);
                *self.0.borrow_mut() = Some(Rc::clone(&shared));
                Ok((shared, surface))
            }
        }
    }
}

fn surface_size(window: &Arc<dyn Window>) -> (u32, u32) {
    let size = window.surface_size();
    (size.width, size.height)
}
