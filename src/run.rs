use std::cell::RefCell;
use std::collections::HashMap;
use std::process::{ExitCode, Termination};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use brul_gui::{DispatchEvent, PlatformViewId, WidgetTree};
use brul_reactive::{Reactive, ReactiveHandle};
use brul_window::{
    Backend, NoopPlatformBackendFactory, PlatformBackendFactory, PlatformMessageHandler,
    PlatformSpec, ScopedCommand, Waker, WindowCommand, WindowKey, WindowSpec, run_windows,
};

use crate::handle::{Handle, Message, ScopedMessage, take};
use crate::ui::{AssemblyParts, CommandHost};
use crate::{
    Build, BuildParts, Component, ComponentHandle, EventQueue, EventSink, Host, RunError, Script,
    Services, SharedStates, StateId, ThemeChannel, ThemeIndex, ThemeSwitch, Ui, Value, View,
    WindowConfig,
};
#[cfg(test)]
use crate::{Built, ViewError};

struct HandleSink(Handle);

impl EventSink for HandleSink {
    fn widget(&self, state: StateId, event: &str, arguments: Vec<Value>) {
        self.0.widget(state, event, arguments);
    }
}

pub(crate) trait CommandSink {
    fn send(&self, command: ScopedCommand);
}

#[cfg(debug_assertions)]
#[derive(Debug)]
struct StateCapture {
    name: String,
    value: Value,
    frames: u32,
    previous: Value,
    fired: bool,
}

impl CommandSink for Waker {
    fn send(&self, command: ScopedCommand) {
        Waker::command(self, command.window, command.command);
    }
}

pub struct WindowDef {
    pub name: &'static str,
    pub config: WindowConfig,
    pub view: View,
    pub setup: fn(&mut WidgetTree),
}

/// Runs windows from a module generated out of `.brul`.
pub fn run_generated(
    windows: Vec<WindowDef>,
    script: Option<Script>,
    names: &'static [&'static str],
    theme: ThemeChannel,
    seeds: &[(&str, Value)],
    host: Option<Box<dyn Host>>,
) -> Result<(), RunError> {
    run_generated_with(windows, script, names, theme, seeds, host, |_| {})
}

/// Like [`run_generated`], but hands out a [`Handle`] before the event loop
/// starts: a background thread writes DSL through it, the loop wakes and
/// redraws the windows.
pub fn run_generated_with(
    windows: Vec<WindowDef>,
    script: Option<Script>,
    names: &'static [&'static str],
    theme: ThemeChannel,
    seeds: &[(&str, Value)],
    host: Option<Box<dyn Host>>,
    ready: impl FnOnce(Handle) + 'static,
) -> Result<(), RunError> {
    run_generated_with_platform(
        windows,
        script,
        names,
        theme,
        seeds,
        host,
        PlatformRunOptions {
            ready: Box::new(ready),
            ..Default::default()
        },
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

pub struct ExampleHost(Option<Box<dyn Host>>);

impl ExampleHost {
    pub fn none() -> Self {
        Self(None)
    }
}

impl<H: Host + 'static> From<H> for ExampleHost {
    fn from(host: H) -> Self {
        Self(Some(Box::new(host)))
    }
}

pub struct Example {
    windows: Vec<WindowDef>,
    script: Option<Script>,
    names: &'static [&'static str],
    theme: ThemeChannel,
    seeds: Vec<(&'static str, Value)>,
    host: ExampleHost,
    platform: Option<PlatformRunOptions>,
    backend: Option<Backend>,
}

impl Example {
    pub fn new(
        windows: Vec<WindowDef>,
        script: Option<Script>,
        names: &'static [&'static str],
    ) -> Self {
        Self {
            windows,
            script,
            names,
            theme: ThemeChannel::new(ThemeIndex::new(0)),
            seeds: Vec::new(),
            host: ExampleHost::none(),
            platform: None,
            backend: None,
        }
    }

    pub fn seeds(mut self, seeds: &[(&'static str, Value)]) -> Self {
        self.seeds = seeds.to_vec();
        self
    }

    pub fn host(mut self, host: impl Into<ExampleHost>) -> Self {
        self.host = host.into();
        self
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
        run_generated_with_platform(
            windows,
            self.script,
            self.names,
            self.theme,
            &self.seeds,
            self.host.0,
            self.platform.unwrap_or_default(),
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

fn apply_backend(windows: &mut [WindowDef], requested: Option<Backend>) -> Result<(), RunError> {
    for window in windows {
        let chosen =
            window
                .config
                .resolve_backend(requested)
                .map_err(|_| RunError::BackendConflict {
                    window: window.name,
                    requested: requested.unwrap_or(window.config.settings.backend),
                })?;
        window.config.settings.backend = chosen;
    }
    Ok(())
}

/// Like [`run_generated_with`], but installs a backend for platform views.
pub fn run_generated_with_platform(
    windows: Vec<WindowDef>,
    script: Option<Script>,
    names: &'static [&'static str],
    theme: ThemeChannel,
    seeds: &[(&str, Value)],
    host: Option<Box<dyn Host>>,
    options: PlatformRunOptions,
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

    let runtime = Runtime::from_defs(windows, script, names, theme, seeds, host, factory)?;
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
                let previous = component.borrow().read(&trigger.name).map_err(|error| {
                    RunError::Capture(format!("unknown state {}: {error}", trigger.name))
                })?;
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
                message: Message::Set(name.clone(), value.clone()),
            });
    }
    let result = run_windows(
        WindowKey(0),
        move |key, _| creator.borrow_mut().create(key),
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
    names: &'static [&'static str],
    script: Option<Script>,
    seeds: &[(&str, Value)],
    graph: ReactiveHandle,
) -> Result<ComponentHandle, RunError> {
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    component.borrow_mut().set_names(names);
    for (name, value) in seeds {
        component.borrow_mut().declare(name, value.clone(), false)?;
    }
    match script {
        Some(Script::Generated { init, dispatch }) => {
            component.borrow_mut().set_dispatch(dispatch);
            init(&mut component.borrow_mut())?;
        }
        Some(Script::Typed {
            init,
            call,
            dispatch,
        }) => {
            component.borrow_mut().set_dispatch(dispatch);
            component.borrow_mut().set_typed_call(call);
            init(&mut component.borrow_mut())?;
        }
        None => {}
    }
    Ok(component)
}

#[cfg(test)]
type GeneratedBuilt = (ComponentHandle, Built, Vec<crate::Structure>, EventQueue);

#[cfg(test)]
pub(crate) fn generated_built(
    view: View,
    names: &'static [&'static str],
    theme: ThemeIndex,
    seeds: &[(&str, Value)],
    script: Option<Script>,
    graph: ReactiveHandle,
) -> Result<GeneratedBuilt, RunError> {
    let component = generated_component(names, script, seeds, graph)?;
    let mut build = Build::new(Services::default());
    let built = view(theme, &mut build, &component)?;
    let BuildParts {
        queue, structures, ..
    } = build.finish();
    Ok((component, built, structures, queue))
}

pub struct Runtime {
    defs: Vec<WindowDef>,
    reactive: Reactive,
    component: ComponentHandle,
    uis: HashMap<WindowKey, Ui>,
    commands: Rc<RefCell<Vec<WindowCommand>>>,
    theme: ThemeChannel,
    pending: Vec<WindowCommand>,
    sink: Option<Box<dyn CommandSink>>,
    handle: Option<Handle>,
    platform: Arc<dyn PlatformBackendFactory>,
    #[cfg(debug_assertions)]
    state_captures: Vec<StateCapture>,
}

impl Runtime {
    pub fn from_defs(
        windows: Vec<WindowDef>,
        script: Option<Script>,
        names: &'static [&'static str],
        theme: ThemeChannel,
        seeds: &[(&str, Value)],
        host: Option<Box<dyn Host>>,
        platform: Arc<dyn PlatformBackendFactory>,
    ) -> Result<Self, RunError> {
        if windows.is_empty() {
            return Err(RunError::NoWindows);
        }
        let reactive = Reactive::new();
        let component = generated_component(names, script, seeds, reactive.handle())?;
        let keys = windows
            .iter()
            .enumerate()
            .map(|(index, window)| (window.name.to_owned(), WindowKey(index as u64)))
            .collect();
        let commands = Rc::new(RefCell::new(Vec::new()));
        component.borrow_mut().set_host(CommandHost {
            commands: Rc::clone(&commands),
            app: host,
            windows: Rc::new(keys),
        });
        let pending = std::mem::take(&mut *commands.borrow_mut());
        let mut runtime = Self::new(windows, reactive, component, commands, theme, pending, None);
        runtime.platform = platform;
        Ok(runtime)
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

    fn new(
        defs: Vec<WindowDef>,
        reactive: Reactive,
        component: ComponentHandle,
        commands: Rc<RefCell<Vec<WindowCommand>>>,
        theme: ThemeChannel,
        pending: Vec<WindowCommand>,
        sink: Option<Box<dyn CommandSink>>,
    ) -> Self {
        Self {
            defs,
            reactive,
            component,
            uis: HashMap::new(),
            commands,
            theme,
            pending,
            sink,
            handle: None,
            platform: Arc::new(NoopPlatformBackendFactory),
            #[cfg(debug_assertions)]
            state_captures: Vec::new(),
        }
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
                .read(&capture.name)
                .unwrap_or(Value::Null);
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

    pub fn create(&mut self, key: WindowKey) -> Result<WindowSpec, RunError> {
        let index = usize::try_from(key.0)
            .ok()
            .filter(|index| *index < self.defs.len())
            .ok_or(RunError::UnknownWindow(key))?;
        let (config, view, setup) = {
            let def = &self.defs[index];
            (def.config.clone(), def.view, def.setup)
        };
        let theme = self.theme.current();
        let messages: PlatformMessageHandler = match self.handle.clone() {
            Some(handle) => Arc::new(move |id: PlatformViewId, body: String| {
                handle.widget(id.state_id(), "message", vec![Value::String(body.into())]);
            }),
            None => Arc::new(|_, _| {}),
        };
        if let Some(ui) = self.uis.get_mut(&key) {
            log::debug!("reusing window: {key}");
            ui.set_theme(theme);
            self.component.borrow_mut().touch();
            ui.settle()?;
            return Ok(WindowSpec {
                config,
                tree: Rc::clone(&ui.tree),
                commands: Vec::new(),
                platform: Some(PlatformSpec {
                    factory: Arc::clone(&self.platform),
                    messages: Arc::clone(&messages),
                }),
            });
        }

        log::info!("creating window: {key}, theme={}", theme.get());
        let states = SharedStates::default();
        let event_sink = self
            .handle
            .clone()
            .map(|handle| Arc::new(HandleSink(handle)) as Arc<dyn EventSink>);
        let queue = EventQueue::default();
        let mut build = Build::with_queue(
            Services {
                states: Rc::clone(&states),
                event_sink: event_sink.clone(),
                clipboard: None,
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
                states,
                event_sink,
                clipboard: None,
            },
            Rc::clone(&self.commands),
            config.settings.scroll,
        );
        setup(&mut ui.tree.borrow_mut());
        let mut commands = std::mem::take(&mut self.pending);
        commands.extend(ui.dispatch(&[])?);
        let tree = Rc::clone(&ui.tree);
        self.uis.insert(key, ui);
        Ok(WindowSpec {
            config,
            tree,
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
            Message::Set(name, value) => {
                self.component.borrow_mut().assign(&name, value)?;
            }
            Message::Call(function, arguments) => {
                self.component
                    .borrow_mut()
                    .call_function(&function, arguments)?;
            }
            Message::Invoke(message) => {
                self.component.borrow_mut().call_typed(&*message)?;
            }
            Message::Widget {
                state,
                event,
                arguments,
            } => {
                let routed = self
                    .uis
                    .get(&window)
                    .map(|ui| ui.call_widget_event(state, &event, arguments))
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

    use std::collections::HashMap;

    use brul_gui::{Event, Widget, WidgetId};

    use crate::ui::{CommandHost, Ui};
    use crate::{
        Binding, BindingTarget, Built, ComponentHandle, Dyn, EventKind, Handler, StateId, Value,
    };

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
