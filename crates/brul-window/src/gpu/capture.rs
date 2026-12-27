#[cfg(debug_assertions)]
use crate::capture::PixelFormat;

use super::Gpu;

impl Gpu {
    pub(crate) fn readback_target(&self) -> Option<Vec<u8>> {
        self.target.readback_target()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn arm_capture(&mut self) {
        self.target.arm_capture();
    }

    #[cfg(debug_assertions)]
    pub(crate) fn capture_format(&self) -> PixelFormat {
        self.target.capture_format()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn capture_premultiplied(&self) -> bool {
        self.target.capture_premultiplied()
    }

    pub(crate) fn capture(&mut self) -> Option<Vec<u8>> {
        self.target.capture()
    }
}
