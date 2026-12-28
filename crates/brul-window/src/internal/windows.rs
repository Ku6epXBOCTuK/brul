use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use brul_frame::GpuContext;
use brul_gui::DispatchEvent;
use log::{debug, error, info, trace, warn};
use winit::application::ApplicationHandler;
use winit::data_transfer::{DataTransferSendBuilder, TypeHint};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use crate::input::{scheme, system_scheme};
use crate::surface::{PreparedGpu, RendererContext};
use crate::tree::{Step, WindowApp, raw_app, tree_app, wakeup_at};
use crate::window::{
    ColorScheme, Waker, WindowBody, WindowCommand, WindowConfig, WindowContent, WindowError,
    WindowKey, create_window,
};

pub(crate) fn run<E, Cfg, C, H, F, R, W>(
    initial: WindowKey,
    config: Cfg,
    create: C,
    handler: H,
    closed: F,
    ready: R,
    frame: W,
) -> Result<(), E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
    Cfg: FnMut(WindowKey, ColorScheme) -> Result<WindowConfig, E> + 'static,
    C: FnMut(WindowKey, ColorScheme, Option<&GpuContext>) -> Result<WindowBody, E> + 'static,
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
    let app = Windows {
        initial,
        config: Rc::new(RefCell::new(config)),
        create: Rc::new(RefCell::new(create)),
        handler: Rc::new(RefCell::new(handler)),
        closed,
        waker,
        frame,
        error: Rc::clone(&error),
        renderer_context: RendererContext::default(),
        windows: Vec::new(),
        opened: false,
    };
    event_loop.run_app(app).map_err(WindowError::from)?;

    crate::perf::exit();

    if let Some(error) = error.take() {
        return Err(error);
    }

    Ok(())
}

struct Windows<Cfg, C, H, F, W, E> {
    initial: WindowKey,
    config: Rc<RefCell<Cfg>>,
    create: Rc<RefCell<C>>,
    handler: Rc<RefCell<H>>,
    closed: F,
    waker: Waker,
    frame: W,
    error: Rc<Cell<Option<E>>>,
    renderer_context: RendererContext,
    windows: Vec<(WindowKey, WindowApp<E>)>,
    opened: bool,
}

impl<Cfg, C, H, F, W, E> Windows<Cfg, C, H, F, W, E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
    Cfg: FnMut(WindowKey, ColorScheme) -> Result<WindowConfig, E> + 'static,
    C: FnMut(WindowKey, ColorScheme, Option<&GpuContext>) -> Result<WindowBody, E> + 'static,
    H: FnMut(WindowKey, &[DispatchEvent]) -> Result<Vec<WindowCommand>, E> + 'static,
    F: FnMut(WindowKey) + 'static,
    W: FnMut() -> Result<(), E> + 'static,
{
    fn config(&mut self, key: WindowKey, scheme: ColorScheme) -> Option<WindowConfig> {
        match (self.config.borrow_mut())(key, scheme) {
            Ok(config) => Some(config),
            Err(error) => {
                error!("window config failed: {error}");
                self.set_error(error);
                None
            }
        }
    }

    fn create(
        &mut self,
        key: WindowKey,
        scheme: ColorScheme,
        gpu: Option<&GpuContext>,
    ) -> Option<WindowBody> {
        match (self.create.borrow_mut())(key, scheme, gpu) {
            Ok(body) => Some(body),
            Err(error) => {
                error!("window creation failed: {error}");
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
            debug!("focusing an open window: {key}");
            self.windows[index].1.focus();
            return;
        }

        info!("opening a window: {key}");
        let scheme = system_scheme(event_loop.system_theme().as_ref());
        let Some(config) = self.config(key, scheme) else {
            event_loop.exit();
            return;
        };
        if let Err(error) = config.validate() {
            self.set_error(error.into());
            event_loop.exit();
            return;
        }
        let window = match create_window(event_loop, &config) {
            Ok(window) => window,
            Err(error) => {
                self.set_error(error.into());
                event_loop.exit();
                return;
            }
        };
        let prepared = match self
            .renderer_context
            .prepare(config.settings.backend, &window)
        {
            Ok(prepared) => prepared,
            Err(error) => {
                self.set_error(error.into());
                event_loop.exit();
                return;
            }
        };
        let Some(body) = self.create(key, scheme, prepared.as_ref().map(PreparedGpu::context))
        else {
            event_loop.exit();
            return;
        };

        let handler = Rc::clone(&self.handler);
        let events = Box::new(move |events: &[DispatchEvent]| (handler.borrow_mut())(key, events));
        let content = body.content;
        let tree_for_open = match &content {
            WindowContent::Tree(tree) => Some(Rc::clone(tree)),
            WindowContent::Raw(_) => None,
        };
        let mut app = match content {
            WindowContent::Tree(tree) => WindowApp::Tree(Box::new(tree_app(
                config,
                Rc::clone(&tree),
                None,
                events,
                Rc::clone(&self.error),
                body.commands,
                body.platform,
            ))),
            WindowContent::Raw(draw) => {
                if body.platform.is_some() {
                    self.set_error(
                        WindowError::Headless(
                            "platform views are not supported by raw windows".to_owned(),
                        )
                        .into(),
                    );
                    event_loop.exit();
                    return;
                }
                WindowApp::Raw(Box::new(raw_app(
                    config,
                    draw,
                    events,
                    Rc::clone(&self.error),
                    body.commands,
                )))
            }
        }
        .with_renderer_context(self.renderer_context.clone());

        if app.open(event_loop, tree_for_open, Some(window), prepared) == Step::Exit {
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
        info!("window closed: {key}");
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
                log::warn!("clipboard write failed: {error}");
            }
        }
        if self.windows[index].1.take_paste() {
            match event_loop.clipboard() {
                Ok(Some(id)) => {
                    if let Err(error) = event_loop.fetch_data_transfer(id, &TypeHint::Plaintext) {
                        log::warn!("clipboard read failed: {error}");
                    }
                }
                Ok(None) => {}
                Err(error) => log::warn!("clipboard unavailable: {error}"),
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
        step_of: impl FnOnce(&mut WindowApp<E>) -> Step,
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
        mut step_of: impl FnMut(&mut WindowApp<E>) -> Step,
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
                warn!("command for an unknown window: {}", scoped.window);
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

impl<Cfg, C, H, F, W, E> ApplicationHandler for Windows<Cfg, C, H, F, W, E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
    Cfg: FnMut(WindowKey, ColorScheme) -> Result<WindowConfig, E> + 'static,
    C: FnMut(WindowKey, ColorScheme, Option<&GpuContext>) -> Result<WindowBody, E> + 'static,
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
            trace!("event for an unknown window: {window_id:?}");
            return;
        };
        if let WindowEvent::ThemeChanged(theme) = &event {
            let key = self.windows[index].0;
            info!("system theme changed: {key}, {theme:?}");
            let gpu = self.windows[index].1.gpu_context();
            let Some(body) = self.create(key, scheme(theme), gpu.as_ref()) else {
                event_loop.exit();
                return;
            };
            let step = match body.content {
                WindowContent::Tree(tree) => self.windows[index].1.replace_tree(tree),
                WindowContent::Raw(_) => Step::Continue,
            };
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
