use std::cell::RefCell;
use std::collections::HashMap;
use std::process::{ExitCode, Termination};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use brul_frame::GpuContext;
use brul_gui::{DispatchEvent, PlatformViewId, WidgetTree};
use brul_reactive::{Reactive, ReactiveHandle};
use brul_window::{
    Backend, GpuFrame, NoopPlatformBackendFactory, PlatformBackendFactory, PlatformMessageHandler,
    PlatformSpec, RawDraw, ScopedCommand, Waker, WindowBody, WindowCommand,
    WindowContent as NativeWindowContent, WindowError, WindowKey, run_windows,
};

use crate::handle::{Handle, Message, ScopedMessage, take};
use crate::ui::{AssemblyParts, CommandHost};
use crate::{
    Build, BuildParts, Component, ComponentHandle, CoreError, EventQueue, EventSink, RunError,
    Services, StateId, ThemeChannel, ThemeIndex, ThemeSwitch, Ui, View, WindowConfig,
};
#[cfg(test)]
use crate::{Built, ViewError};

pub type StateSeeds = Rc<dyn Fn(&mut Component) -> Result<(), CoreError>>;

struct HandleSink(Handle);

impl EventSink for HandleSink {
    fn widget(&self, state: StateId, event: &'static str) {
        self.0.widget(state, event);
    }
}

pub(crate) trait CommandSink {
    fn send(&self, command: ScopedCommand);
}

#[cfg(debug_assertions)]
#[derive(Debug)]
struct StateCapture {
    name: String,
    value: String,
    frames: u32,
    previous: String,
    fired: bool,
}

impl CommandSink for Waker {
    fn send(&self, command: ScopedCommand) {
        Waker::command(self, command.window, command.command);
    }
}

pub type RawDrawFn<A> = dyn FnMut(&GpuFrame<'_>, &A) -> Result<(), WindowError>;
pub type RawEventHandler<A> = dyn FnMut(&DispatchEvent, &A) -> Result<(), RunError>;

pub struct RawHandlers<A> {
    inner: Rc<RefCell<RawHandlerFns<A>>>,
}

struct RawHandlerFns<A> {
    draw: Box<RawDrawFn<A>>,
    event: Box<RawEventHandler<A>>,
}

impl<A> Clone for RawHandlers<A> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
        }
    }
}

impl<A> RawHandlers<A> {
    pub fn new(
        draw: impl FnMut(&GpuFrame<'_>, &A) -> Result<(), WindowError> + 'static,
        event: impl FnMut(&DispatchEvent, &A) -> Result<(), RunError> + 'static,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(RawHandlerFns {
                draw: Box::new(draw),
                event: Box::new(event),
            })),
        }
    }
}

pub enum WindowContent<A = ()> {
    Tree {
        view: View<A>,
        setup: fn(&mut WidgetTree),
    },
    Raw(RawHandlers<A>),
}

impl<A> Clone for WindowContent<A> {
    fn clone(&self) -> Self {
        match self {
            Self::Tree { view, setup } => Self::Tree {
                view: *view,
                setup: *setup,
            },
            Self::Raw(handlers) => Self::Raw(handlers.clone()),
        }
    }
}

impl<A> WindowContent<A> {
    pub fn tree(view: View<A>, setup: fn(&mut WidgetTree)) -> Self {
        Self::Tree { view, setup }
    }

    pub fn raw(
        draw: impl FnMut(&GpuFrame<'_>, &A) -> Result<(), WindowError> + 'static,
        event: impl FnMut(&DispatchEvent, &A) -> Result<(), RunError> + 'static,
    ) -> Self {
        Self::Raw(RawHandlers::new(draw, event))
    }
}

pub struct WindowDef<A = ()> {
    pub name: &'static str,
    pub config: WindowConfig,
    pub content: WindowContent<A>,
}

pub struct RawWindowDef<A = ()> {
    pub name: &'static str,
    pub config: WindowConfig,
    pub handlers: RawHandlers<A>,
}

impl<A> TryFrom<WindowDef<A>> for RawWindowDef<A> {
    type Error = RunError;

    fn try_from(def: WindowDef<A>) -> Result<Self, Self::Error> {
        let WindowContent::Raw(handlers) = def.content else {
            return Err(RunError::TreeExpected(def.name));
        };
        Ok(Self {
            name: def.name,
            config: def.config,
            handlers,
        })
    }
}

pub fn run_generated(
    windows: Vec<WindowDef>,
    seeds: impl Fn(&mut Component) -> Result<(), CoreError> + 'static,
    theme: ThemeChannel,
) -> Result<(), RunError> {
    run_generated_with(windows, seeds, theme, |_| {})
}

/// Like [`run_generated`], but hands out a [`Handle`] before the event loop
/// starts: a background thread writes typed messages through it, the loop
/// wakes and redraws the windows.
pub fn run_generated_with(
    windows: Vec<WindowDef>,
    seeds: impl Fn(&mut Component) -> Result<(), CoreError> + 'static,
    theme: ThemeChannel,
    ready: impl FnOnce(Handle) + 'static,
) -> Result<(), RunError> {
    run_generated_with_platform(
        windows,
        seeds,
        theme,
        PlatformRunOptions {
            ready: Box::new(ready),
            ..Default::default()
        },
        Rc::new(()),
    )
}

pub struct PlatformRunOptions {
    pub factory: Arc<dyn PlatformBackendFactory>,
    pub ready: Box<dyn FnOnce(Handle) + 'static>,
}

impl Default for PlatformRunOptions {
    fn default() -> Self {
        Self {
            factory: Arc::new(NoopPlatformBackendFactory),
            ready: Box::new(|_| {}),
        }
    }
}

pub struct Example<A = ()> {
    windows: Vec<WindowDef<A>>,
    seeds: StateSeeds,
    theme: ThemeChannel,
    platform: Option<PlatformRunOptions>,
    backend: Option<Backend>,
    app: Option<Rc<A>>,
}

impl<A: Default + 'static> Example<A> {
    pub fn new(
        windows: Vec<WindowDef<A>>,
        seeds: impl Fn(&mut Component) -> Result<(), CoreError> + 'static,
    ) -> Self {
        Self::with_app(windows, seeds, Rc::new(A::default()))
    }

    pub fn with_app(
        windows: Vec<WindowDef<A>>,
        seeds: impl Fn(&mut Component) -> Result<(), CoreError> + 'static,
        app: Rc<A>,
    ) -> Self {
        Self {
            windows,
            seeds: Rc::new(seeds),
            theme: ThemeChannel::new(ThemeIndex::new(0)),
            platform: None,
            backend: None,
            app: Some(app),
        }
    }

    pub fn theme_switch<T: Into<ThemeIndex>>(mut self, switch: ThemeSwitch<T>) -> Self {
        self.theme = switch.into_channel();
        self
    }

    pub fn backend(mut self, backend: Backend) -> Self {
        self.backend = Some(backend);
        self
    }

    pub fn platform(mut self, options: PlatformRunOptions) -> Self {
        self.platform = Some(options);
        self
    }

    pub fn run(self) -> ExampleExit {
        ExampleExit {
            name: crate::logging::binary_stem(),
            result: self.try_run(),
        }
    }

    fn try_run(self) -> Result<(), RunError> {
        let requested = backend_flag(std::env::args().skip(1))?.or(self.backend);
        let mut windows = self.windows;
        apply_backend(&mut windows, requested)?;
        let seeds = self.seeds;
        run_generated_with_platform(
            windows,
            move |component| seeds(component),
            self.theme,
            self.platform.unwrap_or_default(),
            self.app.expect("example app state"),
        )
    }
}

pub struct ExampleExit {
    name: String,
    result: Result<(), RunError>,
}

impl Termination for ExampleExit {
    fn report(self) -> ExitCode {
        match self.result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{}: {error}", self.name);
                ExitCode::FAILURE
            }
        }
    }
}

fn backend_flag<I, S>(args: I) -> Result<Option<Backend>, RunError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut args = args.into_iter();
    while let Some(argument) = args.next() {
        if argument.as_ref() == "--backend" {
            let value = args.next().ok_or(RunError::BackendArgument)?;
            return Ok(Some(value.as_ref().parse::<Backend>()?));
        }
    }
    Ok(None)
}

trait BackendWindow {
    fn backend_parts(&mut self) -> (&'static str, &mut WindowConfig);
}

impl<A> BackendWindow for WindowDef<A> {
    fn backend_parts(&mut self) -> (&'static str, &mut WindowConfig) {
        (self.name, &mut self.config)
    }
}

impl<A> BackendWindow for RawWindowDef<A> {
    fn backend_parts(&mut self) -> (&'static str, &mut WindowConfig) {
        (self.name, &mut self.config)
    }
}

fn apply_backend<W: BackendWindow>(
    windows: &mut [W],
    requested: Option<Backend>,
) -> Result<(), RunError> {
    for window in windows {
        let (name, config) = window.backend_parts();
        let chosen = config
            .resolve_backend(requested)
            .map_err(|_| RunError::BackendConflict {
                window: name,
                requested: requested.unwrap_or(config.settings.backend),
            })?;
        config.settings.backend = chosen;
    }
    Ok(())
}

pub struct RawExample<A = ()> {
    windows: Vec<RawWindowDef<A>>,
    backend: Option<Backend>,
    app: Option<Rc<A>>,
}

impl<A: Default + 'static> RawExample<A> {
    pub fn new(windows: Vec<RawWindowDef<A>>) -> Self {
        Self::with_app(windows, Rc::new(A::default()))
    }

    pub fn with_app(windows: Vec<RawWindowDef<A>>, app: Rc<A>) -> Self {
        Self {
            windows,
            backend: None,
            app: Some(app),
        }
    }

    pub fn backend(mut self, backend: Backend) -> Self {
        self.backend = Some(backend);
        self
    }

    pub fn run(self) -> ExampleExit {
        ExampleExit {
            name: crate::logging::binary_stem(),
            result: self.try_run(),
        }
    }

    fn try_run(self) -> Result<(), RunError> {
        let requested = backend_flag(std::env::args().skip(1))?.or(self.backend);
        let mut windows = self.windows;
        apply_backend(&mut windows, requested)?;
        run_raw_with_platform(windows, self.app.expect("example app state"))
    }
}

pub fn run_raw_with_platform<A: 'static>(
    windows: Vec<RawWindowDef<A>>,
    app: Rc<A>,
) -> Result<(), RunError> {
    crate::logging::init();
    let runtime = Rc::new(RefCell::new(RawRuntime::with_app(windows, app)?));
    let creator = Rc::clone(&runtime);
    let handler = Rc::clone(&runtime);
    let closed = Rc::clone(&runtime);
    run_windows(
        WindowKey(0),
        {
            let creator = Rc::clone(&creator);
            move |key, _| creator.borrow().config(key)
        },
        move |key, _, _| creator.borrow_mut().create(key),
        move |key, events| handler.borrow_mut().dispatch(key, events),
        move |key| closed.borrow_mut().close(key),
        |_| {},
        || Ok(()),
    )
}

pub struct RawRuntime<A = ()> {
    defs: Vec<RawWindowDef<A>>,
    raw: HashMap<WindowKey, RawHandlers<A>>,
    app: Rc<A>,
    commands: Rc<RefCell<Vec<WindowCommand>>>,
    pending: Vec<WindowCommand>,
}

impl<A: 'static> RawRuntime<A> {
    pub fn with_app(defs: Vec<RawWindowDef<A>>, app: Rc<A>) -> Result<Self, RunError> {
        if defs.is_empty() {
            return Err(RunError::NoWindows);
        }
        Ok(Self {
            defs,
            raw: HashMap::new(),
            app,
            commands: Rc::new(RefCell::new(Vec::new())),
            pending: Vec::new(),
        })
    }

    pub fn config(&self, key: WindowKey) -> Result<WindowConfig, RunError> {
        let index = usize::try_from(key.0)
            .ok()
            .filter(|index| *index < self.defs.len())
            .ok_or(RunError::UnknownWindow(key))?;
        Ok(self.defs[index].config.clone())
    }

    pub fn create(&mut self, key: WindowKey) -> Result<WindowBody, RunError> {
        let index = usize::try_from(key.0)
            .ok()
            .filter(|index| *index < self.defs.len())
            .ok_or(RunError::UnknownWindow(key))?;
        let def = &self.defs[index];
        let handlers = def.handlers.clone();
        let app = Rc::clone(&self.app);
        let inner = Rc::clone(&handlers.inner);
        let draw = Box::new(move |frame: &GpuFrame<'_>| (inner.borrow_mut().draw)(frame, &*app));
        self.raw.insert(key, handlers);
        Ok(WindowBody {
            content: NativeWindowContent::Raw(draw),
            commands: std::mem::take(&mut self.pending),
            platform: None,
        })
    }

    pub fn create_raw(
        &mut self,
        key: WindowKey,
    ) -> Result<(WindowConfig, Box<dyn RawDraw>), RunError> {
        let index = usize::try_from(key.0)
            .ok()
            .filter(|index| *index < self.defs.len())
            .ok_or(RunError::UnknownWindow(key))?;
        let name = self.defs[index].name;
        let config = self.config(key)?;
        let body = self.create(key)?;
        let NativeWindowContent::Raw(draw) = body.content else {
            return Err(RunError::TreeExpected(name));
        };
        Ok((config, draw))
    }

    pub fn dispatch(
        &mut self,
        key: WindowKey,
        events: &[DispatchEvent],
    ) -> Result<Vec<WindowCommand>, RunError> {
        let Some(handlers) = self.raw.get(&key) else {
            return Err(RunError::UnknownWindow(key));
        };
        for event in events {
            (handlers.inner.borrow_mut().event)(event, &*self.app)?;
        }
        let mut commands = std::mem::take(&mut *self.commands.borrow_mut());
        commands.extend(std::mem::take(&mut self.pending));
        Ok(commands)
    }

    pub fn close(&mut self, key: WindowKey) {
        self.raw.remove(&key);
    }
}

/// Like [`run_generated_with`], but installs a backend for platform views.
pub fn run_generated_with_platform<A: 'static>(
    windows: Vec<WindowDef<A>>,
    seeds: impl Fn(&mut Component) -> Result<(), CoreError> + 'static,
    theme: ThemeChannel,
    options: PlatformRunOptions,
    app: Rc<A>,
) -> Result<(), RunError> {
    let PlatformRunOptions { factory, ready } = options;
    crate::logging::init();
    if windows.is_empty() {
        return Err(RunError::NoWindows);
    }
    log::info!(
        "starting: windows={}, theme={}",
        windows.len(),
        theme.current().get()
    );

    #[cfg(debug_assertions)]
    let plan = crate::capture::CapturePlan::from_args(std::env::args().skip(1))
        .map_err(|error| RunError::Capture(error.to_string()))?;
    #[cfg(debug_assertions)]
    if !plan.states.is_empty() {
        brul_window::configure_capture(true, Arc::clone(&plan.saved));
    }

    let runtime = Runtime::with_app(windows, seeds, theme, factory, None, app)?;
    #[cfg(debug_assertions)]
    let mut runtime = runtime;
    #[cfg(debug_assertions)]
    if plan.list {
        for name in runtime.component().borrow().names() {
            println!("{name}");
        }
        return Ok(());
    }
    #[cfg(debug_assertions)]
    {
        let component = Rc::clone(runtime.component());
        runtime.state_captures = plan
            .states
            .iter()
            .map(|trigger| {
                let previous = component
                    .borrow()
                    .state_text(&trigger.name)
                    .map_err(|error| RunError::Capture(error.to_string()))?;
                Ok(StateCapture {
                    name: trigger.name.clone(),
                    value: trigger.value.clone(),
                    frames: trigger.frames,
                    previous,
                    fired: false,
                })
            })
            .collect::<Result<Vec<_>, RunError>>()?;
    }
    let runtime = Rc::new(RefCell::new(runtime));

    let creator = Rc::clone(&runtime);
    let handler = Rc::clone(&runtime);
    let closed = Rc::clone(&runtime);
    let waking = Rc::clone(&runtime);
    let attaching = Rc::clone(&runtime);
    let queue = Arc::new(Mutex::new(Vec::new()));
    let waking_queue = Arc::clone(&queue);
    #[cfg(debug_assertions)]
    for (name, value) in &plan.assignments {
        queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(ScopedMessage {
                window: WindowKey(0),
                message: Message::Set {
                    name: name.clone(),
                    value: value.clone(),
                },
            });
    }
    let result = run_windows(
        WindowKey(0),
        {
            let creator = Rc::clone(&creator);
            move |key, _| creator.borrow().config(key)
        },
        move |key, _, gpu| creator.borrow_mut().create(key, gpu),
        move |key, events| handler.borrow_mut().dispatch(key, events),
        move |key| closed.borrow_mut().close(key),
        move |waker| {
            attaching.borrow_mut().sink = Some(Box::new(waker.clone()));
            let handle = Handle::new(queue, waker, WindowKey(0));
            attaching.borrow_mut().handle = Some(handle.clone());
            ready(handle);
        },
        move || {
            let messages = take(&waking_queue);
            waking.borrow_mut().frame(messages)
        },
    );
    #[cfg(debug_assertions)]
    for path in plan
        .saved
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
    {
        println!("saved: {}", path.display());
    }
    result
}

pub(crate) fn generated_component(
    seeds: impl Fn(&mut Component) -> Result<(), CoreError>,
    graph: ReactiveHandle,
) -> Result<ComponentHandle, RunError> {
    let component = Rc::new(RefCell::new(Component::new(graph)));
    seeds(&mut component.borrow_mut())?;
    Ok(component)
}

#[cfg(test)]
type GeneratedBuilt = (ComponentHandle, Built, Vec<crate::Structure>, EventQueue);

#[cfg(test)]
pub(crate) fn generated_built(
    view: View,
    theme: ThemeIndex,
    seeds: impl Fn(&mut Component) -> Result<(), CoreError>,
    graph: ReactiveHandle,
) -> Result<GeneratedBuilt, RunError> {
    let component = generated_component(seeds, graph)?;
    let mut build = Build::new(Services::default());
    let built = view(theme, &mut build, &component)?;
    let BuildParts {
        queue, structures, ..
    } = build.finish();
    Ok((component, built, structures, queue))
}

pub struct Runtime<A = ()> {
    defs: Vec<WindowDef<A>>,
    reactive: Reactive,
    component: ComponentHandle,
    uis: HashMap<WindowKey, Ui<A>>,
    raw: HashMap<WindowKey, RawHandlers<A>>,
    app: Rc<A>,
    commands: Rc<RefCell<Vec<WindowCommand>>>,
    theme: ThemeChannel,
    pending: Vec<WindowCommand>,
    sink: Option<Box<dyn CommandSink>>,
    handle: Option<Handle>,
    platform: Arc<dyn PlatformBackendFactory>,
    gpu: Option<GpuContext>,
    #[cfg(debug_assertions)]
    state_captures: Vec<StateCapture>,
}

impl<A: 'static> Runtime<A> {
    pub fn from_defs(
        windows: Vec<WindowDef<A>>,
        seeds: impl Fn(&mut Component) -> Result<(), CoreError>,
        theme: ThemeChannel,
        platform: Arc<dyn PlatformBackendFactory>,
        gpu: Option<GpuContext>,
    ) -> Result<Self, RunError>
    where
        A: Default,
    {
        Self::with_app(windows, seeds, theme, platform, gpu, Rc::new(A::default()))
    }

    pub fn with_app(
        windows: Vec<WindowDef<A>>,
        seeds: impl Fn(&mut Component) -> Result<(), CoreError>,
        theme: ThemeChannel,
        platform: Arc<dyn PlatformBackendFactory>,
        gpu: Option<GpuContext>,
        app: Rc<A>,
    ) -> Result<Self, RunError> {
        if windows.is_empty() {
            return Err(RunError::NoWindows);
        }
        let reactive = Reactive::new();
        let component = generated_component(seeds, reactive.handle())?;
        let keys = windows
            .iter()
            .enumerate()
            .map(|(index, window)| (window.name.to_owned(), WindowKey(index as u64)))
            .collect();
        let commands = Rc::new(RefCell::new(Vec::new()));
        let host = Rc::new(RefCell::new(CommandHost::new(Rc::clone(&commands), keys)));
        component
            .borrow_mut()
            .set_command_sink(Rc::new(move |command| {
                host.borrow_mut().framework_call(command)
            }));
        let pending = std::mem::take(&mut *commands.borrow_mut());
        Ok(Self {
            defs: windows,
            reactive,
            component,
            uis: HashMap::new(),
            raw: HashMap::new(),
            app,
            commands,
            theme,
            pending,
            sink: None,
            handle: None,
            platform,
            gpu,
            #[cfg(debug_assertions)]
            state_captures: Vec::new(),
        })
    }

    pub fn create_tree(
        &mut self,
        key: WindowKey,
    ) -> Result<(WindowConfig, Rc<RefCell<WidgetTree>>), RunError> {
        let index = usize::try_from(key.0)
            .ok()
            .filter(|index| *index < self.defs.len())
            .ok_or(RunError::UnknownWindow(key))?;
        let name = self.defs[index].name;
        let config = self.config(key)?;
        let gpu = self.gpu.clone();
        let body = self.create(key, gpu.as_ref())?;
        let NativeWindowContent::Tree(tree) = body.content else {
            return Err(RunError::RawExpected(name));
        };
        Ok((config, tree))
    }

    pub fn component(&self) -> &ComponentHandle {
        &self.component
    }

    pub fn update(&mut self, key: WindowKey, messages: Vec<Message>) -> Result<(), RunError> {
        self.frame(
            messages
                .into_iter()
                .map(|message| ScopedMessage {
                    window: key,
                    message,
                })
                .collect(),
        )
    }

    pub fn flush(&mut self) -> Result<(), RunError> {
        self.frame(Vec::new())
    }

    fn frame(&mut self, messages: Vec<ScopedMessage>) -> Result<(), RunError> {
        self.apply(messages)?;
        self.reactive.flush();
        self.apply_theme_change()?;
        self.settle_all()?;
        #[cfg(debug_assertions)]
        self.check_state_captures();
        Ok(())
    }

    #[cfg(debug_assertions)]
    fn check_state_captures(&mut self) {
        for capture in &mut self.state_captures {
            if capture.fired {
                continue;
            }
            let current = self
                .component
                .borrow()
                .state_text(&capture.name)
                .unwrap_or_default();
            if current == capture.previous {
                continue;
            }
            capture.previous = current.clone();
            if current == capture.value {
                capture.fired = true;
                if let Some(sink) = &self.sink {
                    sink.send(ScopedCommand {
                        window: WindowKey(0),
                        command: WindowCommand::CaptureFrame {
                            label: capture.name.clone(),
                            after_frames: capture.frames,
                        },
                    });
                }
            }
        }
    }

    fn apply_theme_change(&mut self) -> Result<(), RunError> {
        let Some(theme) = self.theme.take_change() else {
            return Ok(());
        };
        log::info!("applying theme: {}", theme.get());
        for ui in self.uis.values_mut() {
            ui.set_theme(theme);
        }
        self.component.borrow_mut().touch();
        Ok(())
    }

    pub fn config(&self, key: WindowKey) -> Result<WindowConfig, RunError> {
        let index = usize::try_from(key.0)
            .ok()
            .filter(|index| *index < self.defs.len())
            .ok_or(RunError::UnknownWindow(key))?;
        Ok(self.defs[index].config.clone())
    }

    pub fn create(
        &mut self,
        key: WindowKey,
        gpu: Option<&GpuContext>,
    ) -> Result<WindowBody, RunError> {
        let index = usize::try_from(key.0)
            .ok()
            .filter(|index| *index < self.defs.len())
            .ok_or(RunError::UnknownWindow(key))?;
        let config = self.defs[index].config.clone();
        let content = self.defs[index].content.clone();
        let (view, setup) = match content {
            WindowContent::Tree { view, setup } => (view, setup),
            WindowContent::Raw(handlers) => {
                let app = Rc::clone(&self.app);
                let inner = Rc::clone(&handlers.inner);
                let draw =
                    Box::new(move |frame: &GpuFrame<'_>| (inner.borrow_mut().draw)(frame, &*app));
                self.raw.insert(key, handlers);
                return Ok(WindowBody {
                    content: NativeWindowContent::Raw(draw),
                    commands: std::mem::take(&mut self.pending),
                    platform: None,
                });
            }
        };
        let theme = self.theme.current();
        let messages: PlatformMessageHandler = match self.handle.clone() {
            Some(handle) => Arc::new(move |id: PlatformViewId, _body: String| {
                handle.widget(id.state_id(), "message");
            }),
            None => Arc::new(|_, _| {}),
        };
        if let Some(ui) = self.uis.get_mut(&key) {
            log::debug!("reusing window: {key}");
            ui.set_theme(theme);
            self.component.borrow_mut().touch();
            ui.settle()?;
            return Ok(WindowBody {
                content: NativeWindowContent::Tree(Rc::clone(&ui.tree)),
                commands: Vec::new(),
                platform: Some(PlatformSpec {
                    factory: Arc::clone(&self.platform),
                    messages: Arc::clone(&messages),
                }),
            });
        }

        log::info!("creating window: {key}, theme={}", theme.get());
        let gpu = gpu.cloned();
        self.gpu = gpu.clone();
        let event_sink = self
            .handle
            .clone()
            .map(|handle| Arc::new(HandleSink(handle)) as Arc<dyn EventSink>);
        let queue = EventQueue::default();
        let mut build = Build::with_queue(
            Services {
                app: Rc::clone(&self.app),
                event_sink: event_sink.clone(),
                clipboard: None,
                gpu: gpu.clone(),
            },
            queue.clone(),
        );
        let built = view(theme, &mut build, &self.component)?;
        let BuildParts {
            queue,
            structures,
            components,
            capabilities,
        } = build.finish();
        let mut ui = Ui::assemble_in(
            Rc::clone(&self.component),
            built,
            theme,
            AssemblyParts {
                queue,
                structures,
                capabilities,
                nested: components,
                app: Rc::clone(&self.app),
                event_sink,
                clipboard: None,
                gpu,
            },
            Rc::clone(&self.commands),
            config.settings.scroll,
        );
        setup(&mut ui.tree.borrow_mut());
        let mut commands = std::mem::take(&mut self.pending);
        commands.extend(ui.dispatch(&[])?);
        let tree = Rc::clone(&ui.tree);
        self.uis.insert(key, ui);
        Ok(WindowBody {
            content: NativeWindowContent::Tree(tree),
            commands,
            platform: Some(PlatformSpec {
                factory: Arc::clone(&self.platform),
                messages,
            }),
        })
    }

    pub fn dispatch(
        &mut self,
        key: WindowKey,
        events: &[DispatchEvent],
    ) -> Result<Vec<WindowCommand>, RunError> {
        if let Some(handlers) = self.raw.get(&key) {
            for event in events {
                (handlers.inner.borrow_mut().event)(event, &*self.app)?;
            }
            let mut commands = std::mem::take(&mut *self.commands.borrow_mut());
            commands.extend(std::mem::take(&mut self.pending));
            return Ok(commands);
        }
        let Some(ui) = self.uis.get_mut(&key) else {
            return Err(RunError::UnknownWindow(key));
        };
        log::debug!("dispatching events: {key}, events={}", events.len());
        let mut commands = ui.dispatch(events)?;
        for ui in self.uis.values_mut() {
            ui.settle()?;
        }
        #[cfg(debug_assertions)]
        self.check_state_captures();
        commands.extend(std::mem::take(&mut *self.commands.borrow_mut()));
        log::debug!("window commands: {key}, {commands:?}");
        Ok(commands)
    }

    pub fn close(&mut self, key: WindowKey) {
        log::info!("closing window: {key}");
        self.uis.remove(&key);
        self.raw.remove(&key);
    }

    fn apply(&mut self, messages: Vec<ScopedMessage>) -> Result<(), RunError> {
        let mut failure = None;
        for scoped in messages {
            let window = scoped.window;
            let (message, reply) = match scoped.message {
                Message::Tracked { message, reply } => (*message, Some(reply)),
                message => (message, None),
            };
            let error = self.apply_message(window, message);
            match reply {
                Some(reply) => {
                    let _ = reply.send(error);
                }
                None => {
                    if error.is_some() && failure.is_none() {
                        failure = error;
                    }
                }
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn apply_message(&mut self, window: WindowKey, message: Message) -> Option<RunError> {
        let result = self.perform_message(window, message);
        if let Err(error) = self.settle_all() {
            return Some(error);
        }
        if let Err(error) = self.drain_commands(window) {
            return Some(error);
        }
        result.err()
    }

    fn perform_message(&mut self, window: WindowKey, message: Message) -> Result<(), RunError> {
        match message {
            Message::Set { name, value } => {
                self.component.borrow_mut().set_state_text(&name, &value)?;
            }
            Message::Call(command) => {
                self.component.borrow_mut().call(command)?;
            }
            Message::Widget { state, event } => {
                let routed = self
                    .uis
                    .get(&window)
                    .map(|ui| ui.call_widget_event(state, event))
                    .unwrap_or(Ok(false));
                if !routed? {
                    return Err(RunError::UnknownWidget(state));
                }
            }
            Message::Tracked { message, .. } => self.perform_message(window, *message)?,
        }
        Ok(())
    }

    fn settle_all(&mut self) -> Result<(), RunError> {
        for ui in self.uis.values_mut() {
            ui.settle()?;
        }
        Ok(())
    }

    fn drain_commands(&mut self, window: WindowKey) -> Result<(), RunError> {
        let commands = std::mem::take(&mut *self.commands.borrow_mut());
        if let Some(sink) = &self.sink {
            for command in commands {
                sink.send(ScopedCommand { window, command });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TestTheme;

    use brul_gui::{Event, Widget, WidgetId};

    use crate::ui::Ui;
    use crate::{Binding, BindingTarget, Built, ComponentHandle, EventKind, Handler, StateId};

    use fixtures::*;
    use launch::*;
    use theme::*;
    #[path = "parts/examples.rs"]
    mod examples;
    #[path = "parts/fixtures.rs"]
    mod fixtures;
    #[path = "parts/handles.rs"]
    mod handles;
    #[path = "parts/launch.rs"]
    mod launch;
    #[path = "parts/theme.rs"]
    mod theme;
    #[path = "parts/windows.rs"]
    mod windows;
}
