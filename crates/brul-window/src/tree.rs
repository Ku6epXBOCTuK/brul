use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use brul_gui::{CaretArea, Cursor, DispatchEvent, Size, TextEngine, WidgetTree};
use raw_window_handle::HasWindowHandle;
use tracing::{error, info};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

use crate::input::system_scheme;
use crate::platform::{
    PlatformBackendFactory, PlatformMessageHandler, PlatformSpec, PlatformViews, PlatformWindow,
};
use crate::surface::{DragState, Renderer, RendererContext, Surface};
use crate::window::{
    ColorScheme, WindowCommand, WindowConfig, WindowError, WindowKey, create_window,
};

mod command;
mod event;
mod frame;
mod timer;

#[cfg(test)]
mod tests;

use timer::earliest;

pub(crate) use timer::{Timer, cancel, due, wakeup_at};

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
    presented: bool,
    dumped: bool,
    frames: u32,
}

impl<E> ApplicationHandler for TreeApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        let step = self.open(event_loop, None);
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
        presented: false,
        dumped: false,
        frames: 0,
    };
    let (timers, initial) = timer::split_initial(initial);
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

    pub(crate) fn open(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        tree: Option<Rc<RefCell<WidgetTree>>>,
    ) -> Step {
        if self.window.is_some() {
            return Step::Continue;
        }

        let window = match create_window(event_loop, &self.config) {
            Ok(window) => window,
            Err(error) => return self.fail(error.into()),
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
        info!(title = %self.config.settings.title, width = size.width, height = size.height, "window opened");
        let commands = std::mem::take(&mut self.initial);
        let step = self.run_commands(&window, &commands);
        if step == Step::Continue {
            self.redraw_pending = true;
        }
        step
    }

    pub(crate) fn pump(&mut self, now: Instant) -> Step {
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
        error!(%error, "window failed");
        self.error.set(Some(error));
        Step::Exit
    }

    fn finish(&mut self, event_loop: &dyn ActiveEventLoop, step: Step) {
        if matches!(step, Step::Close | Step::Exit) {
            event_loop.exit();
        }
    }
}
