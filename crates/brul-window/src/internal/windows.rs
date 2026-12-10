use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use brul_gui::DispatchEvent;
use tracing::{debug, error, info, trace, warn};
use winit::application::ApplicationHandler;
use winit::data_transfer::{DataTransferSendBuilder, TypeHint};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use crate::input::{scheme, system_scheme};
use crate::surface::RendererContext;
use crate::tree::{Step, TreeApp, tree_app, wakeup_at};
use crate::window::{ColorScheme, Waker, WindowCommand, WindowError, WindowKey, WindowSpec};

pub(crate) fn run<E, C, H, F, R, W>(
    initial: WindowKey,
    create: C,
    handler: H,
    closed: F,
    ready: R,
    frame: W,
) -> Result<(), E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
    C: FnMut(WindowKey, ColorScheme) -> Result<WindowSpec, E> + 'static,
    H: FnMut(WindowKey, &[DispatchEvent]) -> Result<Vec<WindowCommand>, E> + 'static,
    F: FnMut(WindowKey) + 'static,
    R: FnOnce(Waker) + 'static,
    W: FnMut() -> Result<(), E> + 'static,
{
    let event_loop = EventLoop::new().map_err(WindowError::from)?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let waker = Waker::new(event_loop.create_proxy());
    ready(waker.clone());
    let error = Rc::new(Cell::new(None));
    let app = Windows::new(
        initial,
        create,
        handler,
        closed,
        waker,
        frame,
        Rc::clone(&error),
    );
    event_loop.run_app(app).map_err(WindowError::from)?;

    crate::perf::exit();

    if let Some(error) = error.take() {
        return Err(error);
    }

    Ok(())
}

struct Windows<C, H, F, W, E> {
    initial: WindowKey,
    create: Rc<RefCell<C>>,
    handler: Rc<RefCell<H>>,
    closed: F,
    waker: Waker,
    frame: W,
    error: Rc<Cell<Option<E>>>,
    renderer_context: RendererContext,
    windows: Vec<(WindowKey, TreeApp<E>)>,
    opened: bool,
}

impl<C, H, F, W, E> Windows<C, H, F, W, E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
    C: FnMut(WindowKey, ColorScheme) -> Result<WindowSpec, E> + 'static,
    H: FnMut(WindowKey, &[DispatchEvent]) -> Result<Vec<WindowCommand>, E> + 'static,
    F: FnMut(WindowKey) + 'static,
    W: FnMut() -> Result<(), E> + 'static,
{
    fn new(
        initial: WindowKey,
        create: C,
        handler: H,
        closed: F,
        waker: Waker,
        frame: W,
        error: Rc<Cell<Option<E>>>,
    ) -> Self {
        Self {
            initial,
            create: Rc::new(RefCell::new(create)),
            handler: Rc::new(RefCell::new(handler)),
            closed,
            waker,
            frame,
            error,
            renderer_context: RendererContext::default(),
            windows: Vec::new(),
            opened: false,
        }
    }

    fn create(&mut self, key: WindowKey, scheme: ColorScheme) -> Option<WindowSpec> {
        match (self.create.borrow_mut())(key, scheme) {
            Ok(spec) => Some(spec),
            Err(error) => {
                error!(%error, "window creation failed");
                self.set_error(error);
                None
            }
        }
    }

    fn set_error(&self, error: E) {
        let previous = self.error.take();
        if previous.is_some() {
            self.error.set(previous);
        } else {
            self.error.set(Some(error));
        }
    }

    fn open(&mut self, event_loop: &dyn ActiveEventLoop, key: WindowKey) {
        if let Some(index) = self.windows.iter().position(|(open, _)| *open == key) {
            debug!(%key, "focusing an open window");
            self.windows[index].1.focus();
            return;
        }

        info!(%key, "opening a window");
        let scheme = system_scheme(event_loop.system_theme().as_ref());
        let Some(spec) = self.create(key, scheme) else {
            event_loop.exit();
            return;
        };
        if let Err(error) = spec.config.validate() {
            self.set_error(error.into());
            event_loop.exit();
            return;
        }

        let handler = Rc::clone(&self.handler);
        let events = Box::new(move |events: &[DispatchEvent]| (handler.borrow_mut())(key, events));
        let mut app = tree_app(
            spec.config,
            Rc::clone(&spec.tree),
            None,
            events,
            Rc::clone(&self.error),
            spec.commands,
            spec.platform,
        )
        .with_renderer_context(self.renderer_context.clone());

        if app.open(event_loop, Some(spec.tree)) == Step::Exit {
            event_loop.exit();
            return;
        }
        self.windows.push((key, app));
    }

    fn index_of(&self, window_id: WindowId) -> Option<usize> {
        self.windows
            .iter()
            .position(|(_, app)| app.window_id() == Some(window_id))
    }

    fn index_of_key(&self, key: WindowKey) -> Option<usize> {
        self.windows.iter().position(|(open, _)| *open == key)
    }

    fn close(&mut self, event_loop: &dyn ActiveEventLoop, index: usize) {
        let (key, _) = self.windows.remove(index);
        info!(%key, "window closed");
        (self.closed)(key);
        if self.windows.is_empty() {
            event_loop.exit();
        }
    }

    fn clipboard(&mut self, event_loop: &dyn ActiveEventLoop, index: usize) {
        if let Some(text) = self.windows[index].1.take_clipboard() {
            let data = DataTransferSendBuilder::new(text)
                .with_type(TypeHint::Plaintext, |text: &String, _| Some(text.clone()))
                .build();
            if let Err(error) = event_loop.set_clipboard(data) {
                tracing::warn!(%error, "clipboard write failed");
            }
        }
        if self.windows[index].1.take_paste() {
            match event_loop.clipboard() {
                Ok(Some(id)) => {
                    if let Err(error) = event_loop.fetch_data_transfer(id, &TypeHint::Plaintext) {
                        tracing::warn!(%error, "clipboard read failed");
                    }
                }
                Ok(None) => {}
                Err(error) => tracing::warn!(%error, "clipboard unavailable"),
            }
        }
    }

    fn apply(&mut self, event_loop: &dyn ActiveEventLoop, index: usize, step: Step) {
        match step {
            Step::Continue => {}
            Step::Close => self.close(event_loop, index),
            Step::Open(key) => self.open(event_loop, key),
            Step::Exit => event_loop.exit(),
        }
    }

    fn run_step(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        index: usize,
        step_of: impl FnOnce(&mut TreeApp<E>) -> Step,
    ) -> bool {
        let step = step_of(&mut self.windows[index].1);
        match step {
            Step::Close => {
                self.close(event_loop, index);
                !self.windows.is_empty()
            }
            Step::Open(key) => {
                self.open(event_loop, key);
                true
            }
            Step::Exit => {
                event_loop.exit();
                false
            }
            Step::Continue => true,
        }
    }

    fn run_steps(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        mut step_of: impl FnMut(&mut TreeApp<E>) -> Step,
    ) -> bool {
        let mut index = 0;
        while index < self.windows.len() {
            let step = step_of(&mut self.windows[index].1);
            match step {
                Step::Close => {
                    self.close(event_loop, index);
                    if self.windows.is_empty() {
                        return false;
                    }
                    continue;
                }
                Step::Open(key) => self.open(event_loop, key),
                Step::Exit => {
                    event_loop.exit();
                    return false;
                }
                Step::Continue => {}
            }
            index += 1;
        }
        true
    }

    fn pump(&mut self, event_loop: &dyn ActiveEventLoop, now: Instant) {
        if let Err(error) = (self.frame)() {
            self.set_error(error);
            event_loop.exit();
            return;
        }
        for scoped in self.waker.take_commands() {
            let Some(index) = self.index_of_key(scoped.window) else {
                warn!(window = %scoped.window, "command for an unknown window");
                continue;
            };
            let command = scoped.command;
            if !self.run_step(event_loop, index, |app| {
                app.apply(std::slice::from_ref(&command))
            }) {
                return;
            }
        }
        if !self.run_steps(event_loop, |app| app.pump(now)) {
            return;
        }

        if crate::perf::measuring() {
            for (_, app) in &mut self.windows {
                app.redraw();
            }
        }
        if !self.run_steps(event_loop, |app| app.frame_pending()) {
            return;
        }
        #[cfg(debug_assertions)]
        {
            let mut steps = 0_u32;
            while self.windows.iter().any(|(_, app)| app.captures_active()) {
                if steps >= 10_000 {
                    self.set_error(
                        WindowError::Capture("capture deadline is too far".to_owned()).into(),
                    );
                    event_loop.exit();
                    return;
                }
                steps += 1;
                if !self.run_steps(event_loop, |app| app.pump(now)) {
                    return;
                }
                if !self.run_steps(event_loop, |app| app.frame_pending()) {
                    return;
                }
            }
        }
        let deadline = self
            .windows
            .iter()
            .filter_map(|(_, app)| app.deadline())
            .min()
            .or_else(crate::perf::next_frame);
        event_loop.set_control_flow(wakeup_at(deadline));
    }
}

impl<C, H, F, W, E> ApplicationHandler for Windows<C, H, F, W, E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
    C: FnMut(WindowKey, ColorScheme) -> Result<WindowSpec, E> + 'static,
    H: FnMut(WindowKey, &[DispatchEvent]) -> Result<Vec<WindowCommand>, E> + 'static,
    F: FnMut(WindowKey) + 'static,
    W: FnMut() -> Result<(), E> + 'static,
{
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.opened {
            return;
        }
        self.opened = true;
        self.open(event_loop, self.initial);
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(index) = self.index_of(window_id) else {
            trace!(?window_id, "event for an unknown window");
            return;
        };
        if let WindowEvent::ThemeChanged(theme) = &event {
            let key = self.windows[index].0;
            info!(%key, ?theme, "system theme changed");
            let Some(spec) = self.create(key, scheme(theme)) else {
                event_loop.exit();
                return;
            };
            let step = self.windows[index].1.replace_tree(spec.tree);
            self.apply(event_loop, index, step);
            return;
        }

        let step = self.windows[index].1.event(window_id, &event);
        self.clipboard(event_loop, index);
        self.apply(event_loop, index, step);
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.pump(event_loop, Instant::now());
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.pump(event_loop, Instant::now());
    }
}
