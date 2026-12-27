//! BRUL window: winit, wgpu and the event loop.
//!
//! [`run`] opens an empty window; [`run_tree`] and [`run_tree_themed`] open a
//! window with a widget tree: the tree is laid out, the snapshot is drawn into
//! a CPU frame and uploaded to the wgpu surface as one texture. Only dirty
//! regions change; resize and DPI redraw the whole frame. [`run_windows`]
//! keeps several windows in one loop, keyed by [`WindowKey`].
//!
//! Config is in logical pixels, the surface in physical ones; scale comes from
//! the window. Tree apps declare a drag area with [`brul_gui::DragRegion`];
//! [`run`] still uses header height. Esc and window close
//! close the window, and the last window ends the loop. The window is created
//! hidden and shown after the first frame.
//!
//! ```no_run
//! use brul_window::{WindowConfig, run};
//!
//! run(WindowConfig::default()).expect("window");
//! ```

#[cfg(test)]
mod alloc_test;
mod capture;
mod frame;
mod gpu;
#[path = "internal/gpu_frame.rs"]
mod gpu_frame;
pub mod headless;
#[path = "internal/input.rs"]
mod input;
#[cfg(windows)]
#[path = "internal/layered.rs"]
mod layered;
pub mod perf;
#[path = "internal/platform.rs"]
mod platform;
#[path = "internal/software.rs"]
mod software;
#[path = "internal/surface.rs"]
mod surface;
mod tree;
mod window;
#[path = "internal/windows.rs"]
mod windows;

pub use brul_window_config::{
    Backend, Background, GpuRequired, UnknownBackend, WindowPosition, WindowSettings,
};
#[cfg(debug_assertions)]
pub use capture::configure_capture;
pub use headless::Headless;
pub use platform::{
    NoopPlatformBackendFactory, PlatformBackendFactory, PlatformCause, PlatformError,
    PlatformMessageHandler, PlatformResult, PlatformSpec, PlatformViewBackend, PlatformViewBounds,
    PlatformViewDriver, PlatformViewState, PlatformViewTarget, PlatformWindow,
    StatefulPlatformBackend,
};
pub use window::{
    ColorScheme, GpuFrame, RawDraw, ScopedCommand, TimerCommand, Waker, WindowCommand,
    WindowConfig, WindowContent, WindowError, WindowKey, WindowSpec, run, run_tree,
    run_tree_themed, run_windows,
};
