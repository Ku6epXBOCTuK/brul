use std::cell::{Cell, RefCell};
#[cfg(debug_assertions)]
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
#[cfg(debug_assertions)]
use std::sync::Mutex;
#[cfg(debug_assertions)]
use std::time::Duration;
use std::time::Instant;

use brul_frame::GpuContext;
use brul_gui::{DispatchEvent, KeyModifiers, RawEvent, RawUiEvent};
use log::error;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

use crate::frame::FrameStages;
use crate::input::{Input, event_input, window_input};
use crate::surface::{PreparedGpu, Renderer, RendererContext, Surface};
use crate::window::{
    RawDraw, TimerCommand, WindowCommand, WindowConfig, WindowError, create_window,
};

use super::{EventHandler, Step, Timer, cancel, due, earliest, split_initial, wakeup_at};
#[cfg(debug_assertions)]
use super::{PendingCapture, sanitize_capture_label};

pub(crate) struct RawApp<E> {
    config: WindowConfig,
    draw: Box<dyn RawDraw>,
    handler: EventHandler<E>,
    error: Rc<Cell<Option<E>>>,
    window: Option<Arc<dyn Window>>,
    renderer: Option<Renderer>,
    renderer_context: RendererContext,
    timers: Vec<Timer>,
    modifiers: KeyModifiers,
    cursor: (i32, i32),
    redraw_pending: bool,
    revealed: bool,
    #[cfg(debug_assertions)]
    frames: u32,
    stages: Option<FrameStages>,
    initial: Vec<WindowCommand>,
    #[cfg(debug_assertions)]
    fixed_step: Option<Duration>,
    #[cfg(debug_assertions)]
    capture_saved: Arc<Mutex<Vec<PathBuf>>>,
    #[cfg(debug_assertions)]
    captures: Vec<PendingCapture>,
    #[cfg(debug_assertions)]
    capture_index: usize,
    #[cfg(debug_assertions)]
    exit_pending: bool,
}

pub(crate) fn raw_app<E>(
    config: WindowConfig,
    draw: Box<dyn RawDraw>,
    handler: EventHandler<E>,
    error: Rc<Cell<Option<E>>>,
    initial: Vec<WindowCommand>,
) -> RawApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    #[cfg(debug_assertions)]
    let capture = crate::capture::config().cloned();
    #[cfg(debug_assertions)]
    let fixed_step = capture
        .as_ref()
        .filter(|config| config.logical)
        .map(|_| Duration::from_millis(100));
    #[cfg(debug_assertions)]
    let capture_saved = capture.map(|config| config.saved).unwrap_or_default();
    let (timers, initial) = split_initial(initial, Instant::now());
    RawApp {
        config,
        draw,
        handler,
        error,
        window: None,
        renderer: None,
        renderer_context: RendererContext::default(),
        timers,
        modifiers: KeyModifiers::default(),
        cursor: (0, 0),
        redraw_pending: false,
        revealed: false,
        #[cfg(debug_assertions)]
        frames: 0,
        stages: crate::perf::measuring().then(FrameStages::default),
        initial,
        #[cfg(debug_assertions)]
        fixed_step,
        #[cfg(debug_assertions)]
        capture_saved,
        #[cfg(debug_assertions)]
        captures: Vec::new(),
        #[cfg(debug_assertions)]
        capture_index: 0,
        #[cfg(debug_assertions)]
        exit_pending: false,
    }
}

impl<E> ApplicationHandler for RawApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        let step = self.open(event_loop, None, None);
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
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
            return;
        }
        event_loop.set_control_flow(wakeup_at(self.deadline().or_else(crate::perf::next_frame)));
    }
}

impl<E> RawApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    pub(crate) fn with_renderer_context(mut self, context: RendererContext) -> Self {
        self.renderer_context = context;
        self
    }

    pub(crate) fn gpu_context(&self) -> Option<GpuContext> {
        self.renderer.as_ref().and_then(Renderer::gpu).cloned()
    }

    pub(crate) fn open(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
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
        let renderer = match self.renderer_context.create_raw(
            self.config.settings.backend,
            &window,
            self.config.background(),
            prepared,
        ) {
            Ok(renderer) => renderer,
            Err(error) => return self.fail(error.into()),
        };
        self.window = Some(Arc::clone(&window));
        self.renderer = Some(renderer);
        let commands = std::mem::take(&mut self.initial);
        let step = self.run_commands(&window, &commands);
        if step == Step::Continue {
            self.redraw_pending = true;
        }
        step
    }

    pub(crate) fn pump(&mut self, now: Instant) -> Step {
        let events = due(&mut self.timers, now);
        if !events.is_empty()
            && let Some(window) = self.window.clone()
        {
            return self.dispatch_events(&window, &events);
        }
        Step::Continue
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
        earliest(timer, None)
    }

    pub(crate) fn window_id(&self) -> Option<WindowId> {
        self.window.as_ref().map(|window| window.id())
    }

    pub(crate) fn focus(&self) {
        if let Some(window) = &self.window {
            window.focus();
        }
    }

    pub(crate) fn replace_tree(&mut self, _: Rc<RefCell<brul_gui::WidgetTree>>) -> Step {
        Step::Continue
    }

    pub(crate) fn take_clipboard(&mut self) -> Option<String> {
        None
    }

    pub(crate) fn take_paste(&mut self) -> bool {
        false
    }

    pub(crate) fn apply(&mut self, commands: &[WindowCommand]) -> Step {
        let Some(window) = self.window.clone() else {
            return Step::Continue;
        };
        self.run_commands(&window, commands)
    }

    pub(crate) fn event(&mut self, window_id: WindowId, event: &WindowEvent) -> Step {
        let Some(window) = self
            .window
            .as_ref()
            .filter(|window| window.id() == window_id)
            .cloned()
        else {
            return Step::Continue;
        };
        if matches!(
            event,
            WindowEvent::RedrawRequested | WindowEvent::Occluded(false)
        ) {
            self.redraw_pending = true;
        }
        let Some(input) = window_input(event).or_else(|| event_input(event)) else {
            return Step::Continue;
        };
        match input {
            Input::Exit => Step::Close,
            Input::Surface => {
                self.redraw_pending = true;
                Step::Continue
            }
            Input::Modifiers(modifiers) => {
                self.modifiers = modifiers;
                self.redraw_pending = true;
                Step::Continue
            }
            Input::Moved(x, y) => {
                self.cursor = (x.floor() as i32, y.floor() as i32);
                self.raw_event(
                    &window,
                    RawEvent::pointer_move(self.cursor.0, self.cursor.1, self.modifiers),
                )
            }
            Input::Down(x, y) => {
                self.cursor = (x.floor() as i32, y.floor() as i32);
                self.raw_event(
                    &window,
                    RawEvent::press(self.cursor.0, self.cursor.1, self.modifiers),
                )
            }
            Input::Up(x, y) => {
                self.cursor = (x.floor() as i32, y.floor() as i32);
                self.raw_event(
                    &window,
                    RawEvent::release(self.cursor.0, self.cursor.1, self.modifiers),
                )
            }
            Input::Left => self.raw_event(&window, RawEvent::pointer_leave()),
            Input::Wheel(delta) => {
                let scale = window.scale_factor();
                let offset = delta.logical_offset(scale).round() as i32;
                self.raw_event(
                    &window,
                    RawEvent::wheel(self.cursor.0, self.cursor.1, offset, self.modifiers),
                )
            }
            Input::Key(key) => self.raw_event(&window, RawEvent::key(key, self.modifiers)),
            Input::Paste(text) => self.raw_event(&window, RawEvent::paste(text)),
            Input::Ime(ime) => {
                let kind = match ime {
                    crate::input::ImeEvent::Enabled => brul_gui::ImeKind::Enabled,
                    crate::input::ImeEvent::Preedit(text) => brul_gui::ImeKind::Preedit(text),
                    crate::input::ImeEvent::Commit(text) => brul_gui::ImeKind::Commit(text),
                    crate::input::ImeEvent::DeleteSurrounding {
                        before_bytes,
                        after_bytes,
                    } => brul_gui::ImeKind::DeleteSurrounding {
                        before_bytes,
                        after_bytes,
                    },
                    crate::input::ImeEvent::Disabled => brul_gui::ImeKind::Disabled,
                };
                self.raw_event(&window, RawEvent::ime(kind))
            }
            Input::Theme(_) => Step::Continue,
        }
    }

    pub(crate) fn frame_pending(&mut self) -> Step {
        let Some(window) = self.window.clone() else {
            return Step::Continue;
        };
        #[cfg(debug_assertions)]
        if self.exit_pending {
            return Step::Exit;
        }
        if !self.redraw_pending {
            return Step::Continue;
        }
        self.redraw_pending = false;
        self.frame(&window)
    }

    fn raw_event(&mut self, window: &Arc<dyn Window>, event: RawEvent) -> Step {
        self.dispatch_events(window, &[DispatchEvent::Raw(RawUiEvent::window(event))])
    }

    fn dispatch_events(&mut self, window: &Arc<dyn Window>, events: &[DispatchEvent]) -> Step {
        let commands = match (self.handler)(events) {
            Ok(commands) => commands,
            Err(error) => return self.fail(error),
        };
        self.run_commands(window, &commands)
    }

    fn run_commands(&mut self, surface: &dyn Surface, commands: &[WindowCommand]) -> Step {
        for command in commands {
            match command {
                WindowCommand::Close => return Step::Close,
                WindowCommand::Open(key) => return Step::Open(*key),
                WindowCommand::Drag => return Step::Continue,
                WindowCommand::Focus => surface.focus(),
                WindowCommand::Show => {
                    self.revealed = true;
                    surface.set_visible(true);
                }
                WindowCommand::Hide => {
                    self.revealed = true;
                    surface.set_visible(false);
                }
                WindowCommand::AlwaysOnTop(on_top) => surface.set_always_on_top(*on_top),
                WindowCommand::Timer(TimerCommand::Start {
                    id,
                    owner,
                    function,
                    interval,
                    kind,
                }) => self.timers.push(Timer::new(
                    Instant::now(),
                    *id,
                    *interval,
                    *owner,
                    function.clone(),
                    *kind,
                )),
                WindowCommand::Timer(TimerCommand::Cancel { id, owner }) => {
                    cancel(&mut self.timers, *owner, *id);
                }
                #[cfg(debug_assertions)]
                WindowCommand::CaptureFrame {
                    label,
                    after_frames,
                } => {
                    self.captures.push(PendingCapture {
                        label: sanitize_capture_label(label),
                        at_frame: self.frames + *after_frames,
                    });
                    self.redraw_pending = true;
                }
                #[cfg(not(debug_assertions))]
                WindowCommand::CaptureFrame { .. } => {}
            }
        }
        Step::Continue
    }

    fn frame(&mut self, surface: &dyn Surface) -> Step {
        let Some(renderer) = self.renderer.as_mut() else {
            return Step::Continue;
        };
        #[cfg(debug_assertions)]
        let capture_due = self
            .captures
            .iter()
            .any(|capture| self.frames + 1 >= capture.at_frame);
        #[cfg(debug_assertions)]
        if capture_due {
            renderer.arm_capture();
        }
        let result = renderer.render_raw(surface, surface.scale_factor(), &mut *self.draw);
        if let Err(error) = result {
            return self.fail(error.into());
        }
        #[cfg(debug_assertions)]
        if !self.captures.is_empty() {
            self.frames += 1;
            let mut due = Vec::new();
            self.captures.retain(|capture| {
                if self.frames >= capture.at_frame {
                    due.push(PendingCapture {
                        label: capture.label.clone(),
                        at_frame: capture.at_frame,
                    });
                    false
                } else {
                    true
                }
            });
            if !due.is_empty() {
                let (width, height) = surface.size();
                for capture in due {
                    let Some(frame) = renderer.capture_frame(width, height) else {
                        continue;
                    };
                    if let Err(error) = crate::capture::save(
                        &capture.label,
                        &mut self.capture_index,
                        frame,
                        &self.capture_saved,
                    ) {
                        return self.fail(error.into());
                    }
                }
            }
            if self.captures.is_empty() {
                self.exit_pending = true;
            }
        }
        if let Some(stages) = self.stages.as_mut() {
            crate::perf::stages(stages);
            self.stages = Some(FrameStages::default());
        }
        let (width, height) = surface.size();
        crate::perf::startup(
            self.config.settings.backend,
            surface.scale_factor(),
            width,
            height,
        );
        if !self.revealed {
            self.revealed = true;
            surface.set_visible(self.config.settings.visible);
        }
        Step::Continue
    }

    fn fail(&mut self, error: E) -> Step {
        error!("raw window failed: {error}");
        self.error.set(Some(error));
        Step::Exit
    }

    fn finish(&mut self, event_loop: &dyn ActiveEventLoop, step: Step) {
        match step {
            Step::Continue => {}
            Step::Close => event_loop.exit(),
            Step::Open(_) | Step::Exit => event_loop.exit(),
        }
    }
}
