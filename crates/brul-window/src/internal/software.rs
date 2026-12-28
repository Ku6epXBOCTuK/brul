#[cfg(not(windows))]
use std::num::NonZeroU32;
use std::sync::Arc;

use brul_gui::{Color, Dirty, Frame, Scene, TextEngine};
#[cfg(not(windows))]
use log::warn;
#[cfg(not(windows))]
use softbuffer::{Context, Surface as BufferSurface};
use winit::window::Window;

#[cfg(windows)]
use crate::layered::LayeredSurface;
use crate::surface::Surface;
use crate::window::WindowError;

#[cfg(windows)]
type SurfacePresenter = LayeredSurface;
#[cfg(not(windows))]
type SurfacePresenter = SoftbufferPresenter;

pub(crate) struct SoftwareRenderer {
    presenter: SurfacePresenter,
    frame: Frame,
    background: Color,
}

impl SoftwareRenderer {
    pub(crate) fn capture(&mut self) -> Option<Vec<u8>> {
        Some(self.frame.pixels().to_vec())
    }

    pub(crate) fn new(window: &Arc<dyn Window>, background: Color) -> Result<Self, WindowError> {
        let presenter = SurfacePresenter::new(window)?;
        Ok(Self {
            presenter,
            frame: Frame::with_background(1, 1, background),
            background,
        })
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.presenter.resize(width, height);
    }

    pub(crate) fn clear_buffer(&mut self) -> bool {
        #[cfg(windows)]
        {
            if self.background.a == 0 {
                self.presenter.clear()
            } else {
                self.presenter.clear_opaque(self.background)
            }
        }
        #[cfg(not(windows))]
        {
            self.presenter.clear(self.background)
        }
    }

    pub(crate) fn render(
        &mut self,
        surface: &dyn Surface,
        snapshot: &Scene,
        engine: &mut TextEngine,
        dirty: &Dirty,
        scale: f32,
    ) -> Result<bool, WindowError> {
        if snapshot.has_gpu_only_video() {
            return Err(WindowError::GpuVideoRequired);
        }
        let (width, height) = surface.size();
        self.frame.resize(width.max(1), height.max(1));
        self.presenter.resize(width, height);
        self.frame.paint(snapshot, engine, dirty, scale);
        Ok(self.presenter.present(self.frame.pixels()))
    }
}

#[cfg(not(windows))]
pub(crate) struct SoftbufferPresenter {
    _context: Context<Arc<dyn Window>>,
    surface: BufferSurface<Arc<dyn Window>, Arc<dyn Window>>,
    size: (u32, u32),
}

#[cfg(not(windows))]
impl SoftbufferPresenter {
    fn new(window: &Arc<dyn Window>) -> Result<Self, WindowError> {
        let context = Context::new(Arc::clone(window))?;
        let surface = BufferSurface::new(&context, Arc::clone(window))?;
        Ok(Self {
            _context: context,
            surface,
            size: (0, 0),
        })
    }
}

#[cfg(not(windows))]
impl SoftbufferPresenter {
    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || self.size == (width, height) {
            return;
        }
        let (Some(width), Some(height)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return;
        };
        if let Err(error) = self.surface.resize(width, height) {
            warn!("software surface resize failed: {error:?}");
            return;
        }
        self.size = (width.get(), height.get());
    }

    pub(crate) fn clear(&mut self, background: Color) -> bool {
        let Ok(mut buffer) = self.surface.buffer_mut() else {
            return false;
        };
        let background = rgb(&[background.r, background.g, background.b, background.a]);
        for pixel in buffer.iter_mut() {
            *pixel = background;
        }
        buffer.present().is_ok()
    }

    pub(crate) fn present(&mut self, pixels: &[u8]) -> bool {
        let Ok(mut buffer) = self.surface.buffer_mut() else {
            return false;
        };
        for (target, pixel) in buffer.iter_mut().zip(pixels.as_chunks::<4>().0) {
            *target = rgb(pixel);
        }
        buffer.present().is_ok()
    }
}

#[cfg(not(windows))]
fn rgb(pixel: &[u8; 4]) -> u32 {
    (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2])
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn a_pixel_keeps_its_rgb_when_alpha_is_dropped() {
        assert_eq!(rgb(&[0x12, 0x34, 0x56, 255]), 0x00_12_34_56);
    }
}
