#[path = "parts/window_app.rs"]
mod app;
#[path = "parts/pointer.rs"]
mod pointer;
use app::App;
pub(crate) use app::create_window;
#[cfg(test)]
use app::{MonitorRect, attributes, centered_position, monitor_at_point};

#[cfg(test)]
#[path = "parts/window_tests.rs"]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use log::error;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize, Position};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::icon::{Icon, RgbaIcon};
use winit::window::{Window, WindowAttributes, WindowId};

use brul_frame::GpuContext;
use brul_gpu::effect::Effects;
use brul_gui::{Color, DispatchEvent, Image, WidgetTree};
use brul_ident::{FunctionName, TimerId, TimerKind, TimerOwner};
use brul_window_config::{GpuRequired, WindowConfigError, WindowSettings};

pub(crate) use brul_window_config::Backend;

use crate::input::{Input, event_input, window_input};
use crate::platform::{PlatformError, PlatformSpec};
use crate::surface::{Renderer, RendererContext};

#[derive(Clone, Debug, Default)]
pub struct WindowConfig {
    pub settings: WindowSettings,
    pub effects: Effects,
}

impl From<WindowSettings> for WindowConfig {
    fn from(settings: WindowSettings) -> Self {
        Self {
            settings,
            effects: Effects::default(),
        }
    }
}

impl WindowConfig {
    pub fn with_effects(mut self, effects: Effects) -> Self {
        self.effects = effects;
        self
    }

    pub(crate) fn background(&self) -> Color {
        self.settings.background.color().into()
    }

    pub fn requires_gpu(&self) -> bool {
        !self.effects.definitions().is_empty()
    }

    pub fn resolve_backend(&self, requested: Option<Backend>) -> Result<Backend, GpuRequired> {
        let backend = requested.unwrap_or(self.settings.backend);
        if self.requires_gpu() && backend == Backend::Software {
            return Err(GpuRequired);
        }
        Ok(backend)
    }

    pub fn validate(&self) -> Result<(), WindowError> {
        self.settings.validate().map_err(WindowError::from)?;
        self.resolve_backend(None)?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColorScheme {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WindowKey(pub u64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScopedCommand {
    pub window: WindowKey,
    pub command: WindowCommand,
}

/// Wakes the event loop from another thread: [`Waker::wake`] is safe after the
/// loop exits and then does nothing. [`Waker::command`] addresses a command to
/// one window; a command with an unknown key is dropped by the loop.
#[derive(Clone, Debug)]
pub struct Waker {
    proxy: EventLoopProxy,
    commands: Arc<Mutex<Vec<ScopedCommand>>>,
}

impl Waker {
    pub(crate) fn new(proxy: EventLoopProxy) -> Self {
        Self {
            proxy,
            commands: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn wake(&self) {
        self.proxy.wake_up();
    }

    pub fn command(&self, window: WindowKey, command: WindowCommand) {
        self.commands
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(ScopedCommand { window, command });
        self.wake();
    }

    pub(crate) fn take_commands(&self) -> Vec<ScopedCommand> {
        let mut commands = self.commands.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *commands)
    }
}

impl std::fmt::Display for WindowKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "window {}", self.0)
    }
}

pub struct GpuFrame<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub texture: &'a wgpu::Texture,
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
}

pub trait RawDraw {
    fn draw(&mut self, frame: &GpuFrame<'_>) -> Result<(), WindowError>;
}

impl<F> RawDraw for F
where
    F: FnMut(&GpuFrame<'_>) -> Result<(), WindowError>,
{
    fn draw(&mut self, frame: &GpuFrame<'_>) -> Result<(), WindowError> {
        self(frame)
    }
}

pub enum WindowContent {
    Tree(Rc<RefCell<WidgetTree>>),
    Raw(Box<dyn RawDraw>),
}

pub struct WindowBody {
    pub content: WindowContent,
    pub commands: Vec<WindowCommand>,
    pub platform: Option<PlatformSpec>,
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WindowError {
    #[error("window size must be greater than zero")]
    EmptySize,
    #[error("header is taller than the window")]
    HeaderTooTall,
    #[error("window position must be finite")]
    InvalidPosition,
    #[error(transparent)]
    GpuRequired(#[from] GpuRequired),
    #[error("no suitable surface configuration")]
    NoSurfaceConfig,
    #[error("window has no content")]
    NoContent,
    #[error("{0} is not declared")]
    Undeclared(WindowKey),
    #[error("event loop: {0}")]
    EventLoop(#[from] winit::error::EventLoopError),
    #[error("window creation: {0}")]
    Window(#[from] winit::error::CreateWindowError),
    #[error("window handle: {0}")]
    Handle(#[from] raw_window_handle::HandleError),
    #[error("window request: {0}")]
    Request(#[from] winit::error::RequestError),
    #[error("software surface: {0}")]
    Surface(String),
    #[error("raw drawing requires the gpu backend")]
    RawBackend,
    #[error("external gpu video requires the gpu backend")]
    GpuVideoRequired,
    #[error("gpu adapter: {0}")]
    GpuAdapter(#[from] wgpu::RequestAdapterError),
    #[error("gpu surface: {0}")]
    GpuSurface(#[from] wgpu::CreateSurfaceError),
    #[error("gpu device: {0}")]
    GpuDevice(#[from] wgpu::RequestDeviceError),
    #[error("gpu adapter does not support the window surface")]
    GpuAdapterMismatch,
    #[error(transparent)]
    Platform(#[from] PlatformError),
    #[error("widgets: {0}")]
    Widgets(#[from] brul_gui::WidgetError),
    #[error("screenshot: {0}")]
    Capture(String),
    #[error("headless: {0}")]
    Headless(String),
}

impl From<WindowConfigError> for WindowError {
    fn from(error: WindowConfigError) -> Self {
        match error {
            WindowConfigError::EmptySize => Self::EmptySize,
            WindowConfigError::HeaderTooTall => Self::HeaderTooTall,
            WindowConfigError::InvalidPosition => Self::InvalidPosition,
        }
    }
}

#[cfg(not(windows))]
impl From<softbuffer::SoftBufferError> for WindowError {
    fn from(error: softbuffer::SoftBufferError) -> Self {
        Self::Surface(error.to_string())
    }
}

pub fn run(config: WindowConfig) -> Result<(), WindowError> {
    crate::perf::start();
    config.validate()?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let error = Rc::new(Cell::new(None));
    let app = App {
        config,
        window: None,
        renderer: None,
        renderer_context: RendererContext::default(),
        error: Rc::clone(&error),
        revealed: false,
        redraw_pending: false,
        drag: None,
    };
    event_loop.run_app(app)?;

    if let Some(error) = error.take() {
        return Err(error);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerCommand {
    Start {
        id: TimerId,
        owner: TimerOwner,
        function: FunctionName,
        interval: Duration,
        kind: TimerKind,
    },
    Cancel {
        id: TimerId,
        owner: TimerOwner,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WindowCommand {
    Close,
    Open(WindowKey),
    Drag,
    Show,
    Hide,
    Focus,
    Timer(TimerCommand),
    AlwaysOnTop(bool),
    CaptureFrame { label: String, after_frames: u32 },
}

pub fn run_tree(
    config: WindowConfig,
    tree: Rc<RefCell<WidgetTree>>,
    initial: Vec<WindowCommand>,
    handler: impl FnMut(&[DispatchEvent]) -> Vec<WindowCommand> + 'static,
) -> Result<(), WindowError> {
    run_tree_themed(config, initial, move |_| Rc::clone(&tree), handler)
}

pub fn run_tree_themed(
    config: WindowConfig,
    initial: Vec<WindowCommand>,
    mut build: impl FnMut(ColorScheme) -> Rc<RefCell<WidgetTree>> + 'static,
    mut handler: impl FnMut(&[DispatchEvent]) -> Vec<WindowCommand> + 'static,
) -> Result<(), WindowError> {
    crate::perf::start();
    config.validate()?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let error = Rc::new(Cell::new(None));
    let tree = build(ColorScheme::Dark);
    let app = crate::tree::tree_app(
        config,
        tree,
        Some(Box::new(build)),
        Box::new(move |events| Ok(handler(events))),
        Rc::clone(&error),
        initial,
        None,
    );
    event_loop.run_app(app)?;

    if let Some(error) = error.take() {
        return Err(error);
    }
    Ok(())
}

pub fn run_windows<E>(
    initial: WindowKey,
    config: impl FnMut(WindowKey, ColorScheme) -> Result<WindowConfig, E> + 'static,
    create: impl FnMut(WindowKey, ColorScheme, Option<&GpuContext>) -> Result<WindowBody, E> + 'static,
    handler: impl FnMut(WindowKey, &[DispatchEvent]) -> Result<Vec<WindowCommand>, E> + 'static,
    closed: impl FnMut(WindowKey) + 'static,
    ready: impl FnOnce(Waker) + 'static,
    frame: impl FnMut() -> Result<(), E> + 'static,
) -> Result<(), E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    crate::perf::start();
    crate::windows::run(initial, config, create, handler, closed, ready, frame)
}
