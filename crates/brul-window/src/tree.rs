use std::cell::{Cell, RefCell};
#[cfg(debug_assertions)]
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
#[cfg(debug_assertions)]
use std::sync::Mutex;
use std::time::{Duration, Instant};

use brul_frame::GpuContext;
use brul_gui::{CaretArea, Cursor, DispatchEvent, Size, TextEngine, WidgetTree};
use log::{error, info};
use raw_window_handle::HasWindowHandle;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
#[cfg(debug_assertions)]
use winit::event_loop::ControlFlow;
use winit::window::{Window, WindowId};

use crate::frame::{FrameBuffers, PresentState};
use crate::input::system_scheme;
use crate::platform::{
    PlatformBackendFactory, PlatformMessageHandler, PlatformSpec, PlatformViews, PlatformWindow,
};
use crate::surface::{DragState, PreparedGpu, Renderer, RendererContext, Surface};
use crate::window::{
    ColorScheme, WindowCommand, WindowConfig, WindowError, WindowKey, create_window,
};

mod command;
mod event;
mod frame;
mod raw;
mod timer;

#[cfg(test)]
mod tests;

use timer::earliest;

pub(crate) use raw::{RawApp, raw_app};
pub(crate) use timer::{Timer, cancel, due, split_initial, wakeup_at};

pub(crate) enum WindowApp<E> {
    Tree(Box<TreeApp<E>>),
    Raw(Box<RawApp<E>>),
}

pub(super) fn sanitize_capture_label(label: &str) -> String {
    label
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect()
}

impl<E> WindowApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    pub(crate) fn with_renderer_context(self, context: RendererContext) -> Self {
        match self {
            Self::Tree(app) => Self::Tree(Box::new((*app).with_renderer_context(context))),
            Self::Raw(app) => Self::Raw(Box::new((*app).with_renderer_context(context))),
        }
    }

    pub(crate) fn gpu_context(&self) -> Option<GpuContext> {
        match self {
            Self::Tree(app) => app.renderer.as_ref().and_then(Renderer::gpu).cloned(),
            Self::Raw(app) => app.gpu_context(),
        }
    }

    pub(crate) fn open(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        tree: Option<Rc<RefCell<WidgetTree>>>,
        window: Option<Arc<dyn Window>>,
        prepared: Option<PreparedGpu>,
    ) -> Step {
        match self {
            Self::Tree(app) => app.open(event_loop, tree, window, prepared),
            Self::Raw(app) => app.open(event_loop, window, prepared),
        }
    }

    pub(crate) fn pump(&mut self, now: Instant) -> Step {
        match self {
            Self::Tree(app) => app.pump(now),
            Self::Raw(app) => app.pump(now),
        }
    }

    pub(crate) fn redraw(&mut self) {
        match self {
            Self::Tree(app) => app.redraw(),
            Self::Raw(app) => app.redraw(),
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn captures_active(&self) -> bool {
        match self {
            Self::Tree(app) => app.captures_active(),
            Self::Raw(app) => app.captures_active(),
        }
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        match self {
            Self::Tree(app) => app.deadline(),
            Self::Raw(app) => app.deadline(),
        }
    }

    pub(crate) fn window_id(&self) -> Option<WindowId> {
        match self {
            Self::Tree(app) => app.window_id(),
            Self::Raw(app) => app.window_id(),
        }
    }

    pub(crate) fn focus(&self) {
        match self {
            Self::Tree(app) => app.focus(),
            Self::Raw(app) => app.focus(),
        }
    }

    pub(crate) fn replace_tree(&mut self, tree: Rc<RefCell<WidgetTree>>) -> Step {
        match self {
            Self::Tree(app) => app.replace_tree(tree),
            Self::Raw(app) => app.replace_tree(tree),
        }
    }

    pub(crate) fn take_clipboard(&mut self) -> Option<String> {
        match self {
            Self::Tree(app) => app.take_clipboard(),
            Self::Raw(app) => app.take_clipboard(),
        }
    }

    pub(crate) fn take_paste(&mut self) -> bool {
        match self {
            Self::Tree(app) => app.take_paste(),
            Self::Raw(app) => app.take_paste(),
        }
    }

    pub(crate) fn apply(&mut self, commands: &[WindowCommand]) -> Step {
        match self {
            Self::Tree(app) => app.apply(commands),
            Self::Raw(app) => app.apply(commands),
        }
    }

    pub(crate) fn event(&mut self, window_id: WindowId, event: &WindowEvent) -> Step {
        match self {
            Self::Tree(app) => app.event(window_id, event),
            Self::Raw(app) => app.event(window_id, event),
        }
    }

    pub(crate) fn frame_pending(&mut self) -> Step {
        match self {
            Self::Tree(app) => app.frame_pending(),
            Self::Raw(app) => app.frame_pending(),
        }
    }
}

type EventHandler<E = WindowError> =
    Box<dyn FnMut(&[DispatchEvent]) -> Result<Vec<WindowCommand>, E>>;
type TreeBuilder = Box<dyn FnMut(ColorScheme) -> Rc<RefCell<WidgetTree>>>;

const FRAME_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Continue,
    Close,
    Open(WindowKey),
    Exit,
}

#[cfg(debug_assertions)]
pub(crate) struct PendingCapture {
    pub(super) label: String,
    pub(super) at_frame: u32,
}

pub(crate) struct TreeApp<E = WindowError> {
    config: WindowConfig,
    tree: Rc<RefCell<WidgetTree>>,
    build: Option<TreeBuilder>,
    handler: EventHandler<E>,
    // NOTE: child platform windows must drop before their parent window
    platform: PlatformViews,
    platform_factory: Option<Arc<dyn PlatformBackendFactory>>,
    platform_messages: PlatformMessageHandler,
    window: Option<Arc<dyn Window>>,
    renderer: Option<Renderer>,
    renderer_context: RendererContext,
    engine: Option<TextEngine>,
    error: Rc<Cell<Option<E>>>,
    pub(crate) timers: Vec<Timer>,
    cursor: (i32, i32),
    drag: Option<DragState>,
    shown_cursor: Cursor,
    tick: Instant,
    elapsed: f32,
    next_frame: Instant,
    clipboard: Option<String>,
    paste: bool,
    redraw_pending: bool,
    ime_enabled: bool,
    ime_area: Option<CaretArea>,
    initial: Vec<WindowCommand>,
    revealed: bool,
    frame: FrameBuffers,
    present: PresentState,
    stages: Option<crate::frame::FrameStages>,
    dumped: bool,
    fixed_step: Option<Duration>,
    base: Instant,
    #[cfg(debug_assertions)]
    capture_saved: Arc<Mutex<Vec<PathBuf>>>,
    #[cfg(debug_assertions)]
    captures: Vec<PendingCapture>,
    #[cfg(debug_assertions)]
    capture_index: usize,
    #[cfg(debug_assertions)]
    exit_pending: bool,
}

impl<E> ApplicationHandler for TreeApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        let step = self.open(event_loop, None, None, None);
        self.finish(event_loop, step);
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let step = self.event(window_id, &event);
        self.finish(event_loop, step);
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        let step = self.pump(Instant::now());
        let frame = step == Step::Continue && self.redraw_pending;
        self.finish(event_loop, step);
        if frame {
            let step = self.frame_pending();
            self.finish(event_loop, step);
        }
        #[cfg(debug_assertions)]
        if self.captures_active() {
            event_loop.set_control_flow(ControlFlow::Poll);
            return;
        }
        event_loop.set_control_flow(wakeup_at(self.deadline().or_else(crate::perf::next_frame)));
    }
}

pub(crate) fn tree_app<E>(
    config: WindowConfig,
    tree: Rc<RefCell<WidgetTree>>,
    build: Option<TreeBuilder>,
    handler: EventHandler<E>,
    error: Rc<Cell<Option<E>>>,
    initial: Vec<WindowCommand>,
    platform: Option<PlatformSpec>,
) -> TreeApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    let (platform_factory, platform_messages): (
        Option<Arc<dyn PlatformBackendFactory>>,
        PlatformMessageHandler,
    ) = match platform {
        Some(spec) => (Some(spec.factory), spec.messages),
        None => (None, Arc::new(|_, _| {})),
    };
    #[cfg(debug_assertions)]
    let capture = crate::capture::config().cloned();
    #[cfg(debug_assertions)]
    let fixed_step = capture
        .as_ref()
        .filter(|config| config.logical)
        .map(|_| Duration::from_millis(100));
    #[cfg(not(debug_assertions))]
    let fixed_step = None;
    let base = Instant::now();
    #[cfg(debug_assertions)]
    let capture_saved = capture.map(|config| config.saved).unwrap_or_default();
    let mut app = TreeApp {
        config,
        tree,
        build,
        handler,
        window: None,
        renderer: None,
        renderer_context: RendererContext::default(),
        engine: None,
        platform: PlatformViews::default(),
        platform_factory,
        platform_messages,
        error,
        timers: Vec::new(),
        cursor: (0, 0),
        drag: None,
        shown_cursor: Cursor::default(),
        tick: Instant::now(),
        elapsed: 0.0,
        next_frame: Instant::now(),
        clipboard: None,
        paste: false,
        redraw_pending: false,
        ime_enabled: false,
        ime_area: None,
        initial: Vec::new(),
        revealed: false,
        frame: FrameBuffers::default(),
        present: PresentState::default(),
        stages: crate::perf::measuring().then(crate::frame::FrameStages::default),
        dumped: false,
        fixed_step,
        base,
        #[cfg(debug_assertions)]
        capture_saved,
        #[cfg(debug_assertions)]
        captures: Vec::new(),
        #[cfg(debug_assertions)]
        capture_index: 0,
        #[cfg(debug_assertions)]
        exit_pending: false,
    };
    let (timers, initial) = timer::split_initial(initial, app.now());
    app.timers = timers;
    app.initial = initial;
    app
}

impl<E> TreeApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    pub(crate) fn with_renderer_context(mut self, context: RendererContext) -> Self {
        self.renderer_context = context;
        self
    }

    pub(crate) fn now(&self) -> Instant {
        match self.fixed_step {
            Some(_) => self.base + Duration::from_secs_f32(self.elapsed),
            None => Instant::now(),
        }
    }

    pub(crate) fn open(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        tree: Option<Rc<RefCell<WidgetTree>>>,
        window: Option<Arc<dyn Window>>,
        prepared: Option<PreparedGpu>,
    ) -> Step {
        if self.window.is_some() {
            return Step::Continue;
        }

        let window = match window {
            Some(window) => window,
            None => match create_window(event_loop, &self.config) {
                Ok(window) => window,
                Err(error) => return self.fail(error.into()),
            },
        };
        if let Some(factory) = &self.platform_factory {
            let handle = match window.window_handle() {
                Ok(handle) => handle,
                Err(error) => return self.fail(WindowError::Handle(error).into()),
            };
            let platform_window = PlatformWindow::new(handle);
            let backend =
                match factory.create(&platform_window, Arc::clone(&self.platform_messages)) {
                    Ok(backend) => backend,
                    Err(error) => return self.fail(WindowError::Platform(error).into()),
                };
            self.platform.set_backend(backend);
        }
        let renderer = match self.renderer_context.create(
            self.config.settings.backend,
            &window,
            self.config.background(),
            prepared,
        ) {
            Ok(renderer) => renderer,
            Err(error) => return self.fail(error.into()),
        };
        self.tree = match tree {
            Some(tree) => tree,
            None => match self.build.as_mut() {
                Some(build) => {
                    let scheme = system_scheme(event_loop.system_theme().as_ref());
                    build(scheme)
                }
                None => {
                    return self.fail(WindowError::NoContent.into());
                }
            },
        };
        let mut engine = TextEngine::new();
        let size = window.surface_size();
        let viewport = Size {
            width: size.width,
            height: size.height,
        };
        let layout =
            self.tree
                .borrow_mut()
                .layout(&mut engine, viewport, window.scale_factor() as f32);
        if let Err(error) = layout {
            return self.fail(WindowError::Widgets(error).into());
        }

        self.window = Some(Arc::clone(&window));
        self.renderer = Some(renderer);
        self.engine = Some(engine);
        info!(
            "window opened: title={}, width={}, height={}",
            self.config.settings.title, size.width, size.height
        );
        let commands = std::mem::take(&mut self.initial);
        let step = self.run_commands(&window, &commands);
        if step == Step::Continue {
            self.redraw_pending = true;
        }
        step
    }

    pub(crate) fn pump(&mut self, now: Instant) -> Step {
        let now = if self.fixed_step.is_some() {
            self.now()
        } else {
            now
        };
        #[cfg(debug_assertions)]
        if !self.captures.is_empty() && self.fixed_step.is_some() {
            self.redraw_pending = true;
        }
        if self.tree.borrow().snapshot_dirty() {
            self.redraw_pending = true;
        }

        let mut step = Step::Continue;
        let events = due(&mut self.timers, now);
        if !events.is_empty()
            && let Some(window) = self.window.clone()
        {
            step = self.dispatch_events(&window, events);
        }

        if self.tree.borrow().animating() && now >= self.next_frame {
            self.next_frame = now + FRAME_INTERVAL;
            self.redraw_pending = true;
        }
        step
    }

    pub(crate) fn redraw(&mut self) {
        self.redraw_pending = true;
    }

    #[cfg(debug_assertions)]
    pub(crate) fn captures_active(&self) -> bool {
        self.fixed_step.is_some() && !self.captures.is_empty()
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        let timer = self.timers.iter().map(|timer| timer.next).min();
        let frame = if self.tree.borrow().animating() {
            Some(self.next_frame)
        } else {
            None
        };
        earliest(timer, frame)
    }

    pub(crate) fn window_id(&self) -> Option<WindowId> {
        self.window.as_ref().map(|window| window.id())
    }

    pub(crate) fn apply(&mut self, commands: &[WindowCommand]) -> Step {
        match self.window.clone() {
            Some(window) => {
                let step = self.run_commands(&window, commands);
                self.sync_cursor(&window);
                step
            }
            None => Step::Continue,
        }
    }

    pub(crate) fn sync_cursor(&mut self, surface: &dyn Surface) {
        let cursor = self.tree.borrow().cursor();
        if cursor != self.shown_cursor {
            self.shown_cursor = cursor;
            surface.set_cursor(cursor);
        }
    }

    pub(crate) fn focus(&self) {
        if let Some(window) = &self.window {
            window.focus_window();
        }
    }

    #[cfg(test)]
    pub(crate) fn set_platform_backend(
        &mut self,
        backend: Box<dyn crate::platform::PlatformViewBackend>,
    ) {
        self.platform.set_backend(backend);
    }

    pub(crate) fn take_clipboard(&mut self) -> Option<String> {
        self.clipboard.take()
    }

    pub(crate) fn take_paste(&mut self) -> bool {
        std::mem::take(&mut self.paste)
    }

    fn fail(&mut self, error: E) -> Step {
        error!("window failed: {error}");
        self.error.set(Some(error));
        Step::Exit
    }

    fn finish(&mut self, event_loop: &dyn ActiveEventLoop, step: Step) {
        if matches!(step, Step::Close | Step::Exit) {
            event_loop.exit();
        }
    }
}
