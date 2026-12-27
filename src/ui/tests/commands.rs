use super::*;
use crate::{FrameworkCommand, Host};
use dispatch::{typed_component, typed_dispatch, typed_flag};

pub(super) fn command_host(
    app: Option<Box<dyn Host>>,
) -> (CommandHost, Rc<RefCell<Vec<WindowCommand>>>) {
    let commands = Rc::new(RefCell::new(Vec::new()));
    let mut host = CommandHost::new(Rc::clone(&commands), HashMap::new());
    host.app = app;
    (host, commands)
}

pub(super) struct Recorder {
    calls: Rc<RefCell<Vec<String>>>,
}

impl Host for Recorder {
    fn call(&mut self, name: &'static str) -> Result<(), CoreError> {
        self.calls.borrow_mut().push(name.to_owned());
        Ok(())
    }
}

#[test]
pub(super) fn set_always_on_top_reaches_the_window_commands() {
    let (mut host, commands) = command_host(None);
    assert_eq!(
        host.framework_call(FrameworkCommand::SetAlwaysOnTop(true)),
        Ok(())
    );
    assert_eq!(*commands.borrow(), vec![WindowCommand::AlwaysOnTop(true)]);
}

#[test]
pub(super) fn every_host_builtin_is_dispatched() {
    let commands = Rc::new(RefCell::new(Vec::new()));
    let mut windows = HashMap::new();
    windows.insert("Settings".to_owned(), WindowKey(1));
    let mut host = CommandHost::new(Rc::clone(&commands), windows);
    for (name, _, _) in crate::HOST_MARKERS {
        let command = match *name {
            "setAlwaysOnTop" => FrameworkCommand::SetAlwaysOnTop(true),
            "openWindow" => FrameworkCommand::OpenWindow("Settings".to_owned()),
            "exit" => FrameworkCommand::Exit,
            "closeWindow" => FrameworkCommand::CloseWindow,
            "dragWindow" => FrameworkCommand::DragWindow,
            "showWindow" => FrameworkCommand::ShowWindow,
            "hideWindow" => FrameworkCommand::HideWindow,
            "focusWindow" => FrameworkCommand::FocusWindow,
            other => panic!("no typed command for {other}"),
        };
        assert_eq!(
            host.framework_call(command),
            Ok(()),
            "{name} is not dispatched"
        );
    }
    assert_eq!(commands.borrow().len(), crate::HOST_MARKERS.len());
}

#[test]
pub(super) fn every_host_builtin_has_a_marker() {
    let names: Vec<_> = BUILTINS
        .iter()
        .filter_map(|builtin| match builtin.emit {
            BuiltinEmit::Host { marker } => Some((builtin.name, marker)),
            _ => None,
        })
        .collect();
    assert!(!names.is_empty());
    for (name, marker) in names {
        let entry = crate::HOST_MARKERS
            .iter()
            .find(|(marker_name, _, _)| *marker_name == name)
            .unwrap_or_else(|| panic!("{name} has no generated marker"));
        assert_eq!(entry.1, marker);
        assert_eq!((entry.2)(), name);
    }
}

#[test]
pub(super) fn the_builtin_commands_reach_the_window() {
    let (mut host, commands) = command_host(None);
    for command in [
        FrameworkCommand::Exit,
        FrameworkCommand::CloseWindow,
        FrameworkCommand::DragWindow,
        FrameworkCommand::ShowWindow,
        FrameworkCommand::HideWindow,
        FrameworkCommand::FocusWindow,
    ] {
        assert_eq!(host.framework_call(command), Ok(()));
    }
    assert_eq!(
        *commands.borrow(),
        vec![
            WindowCommand::Close,
            WindowCommand::Close,
            WindowCommand::Drag,
            WindowCommand::Show,
            WindowCommand::Hide,
            WindowCommand::Focus
        ]
    );
}

#[test]
pub(super) fn open_window_finds_a_declared_name() {
    let commands = Rc::new(RefCell::new(Vec::new()));
    let mut windows = HashMap::new();
    windows.insert("Settings".to_owned(), WindowKey(1));
    let mut host = CommandHost::new(Rc::clone(&commands), windows);

    assert_eq!(
        host.framework_call(FrameworkCommand::OpenWindow("Settings".to_owned())),
        Ok(())
    );
    assert_eq!(
        host.framework_call(FrameworkCommand::OpenWindow("Missing".to_owned())),
        Err(CoreError::UnknownWindow("Missing".to_owned()))
    );
    assert_eq!(*commands.borrow(), vec![WindowCommand::Open(WindowKey(1))]);
}

#[test]
pub(super) fn an_unknown_command_without_a_host_is_an_error() {
    let (mut host, _commands) = command_host(None);
    assert_eq!(
        host.framework_call(FrameworkCommand::App("appCommand")),
        Err(CoreError::UnknownCommand("appCommand".to_owned()))
    );
}

#[test]
pub(super) fn commands_reach_the_application_host() {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let recorder = Recorder {
        calls: Rc::clone(&calls),
    };
    let (mut host, _commands) = command_host(Some(Box::new(recorder)));
    assert_eq!(
        host.framework_call(FrameworkCommand::App("appCommand")),
        Ok(())
    );
    assert_eq!(*calls.borrow(), vec!["appCommand".to_owned()]);
}

#[test]
pub(super) fn every_before_assembly_becomes_a_window_command() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    component.borrow_mut().every(500.0, "tick").expect("every");
    let (_, ui) = typed_dispatch(&component, Widget::text(""), |_| Vec::new());
    assert_eq!(
        *ui.commands.borrow(),
        vec![WindowCommand::Timer(TimerCommand::Start {
            id: brul_ident::TimerId::new(0),
            owner: TimerOwner::new(0),
            function: "tick".into(),
            interval: Duration::from_secs_f64(0.5),
            kind: brul_ident::TimerKind::Every,
        })]
    );
}

#[test]
pub(super) fn every_from_a_handler_is_scheduled_without_an_app_host() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    component
        .borrow_mut()
        .register_event_call("schedule", |component: &mut Component| {
            component.every(1000.0, "tick")?;
            Ok(())
        });
    let (_, mut ui) = typed_dispatch(&component, Widget::text(""), |_| Vec::new());
    assert_eq!(
        ui.dispatch(&[UiEvent::window(Event::timer(TimerOwner::new(0), "schedule".into())).into()])
            .expect("dispatch"),
        vec![WindowCommand::Timer(TimerCommand::Start {
            id: brul_ident::TimerId::new(0),
            owner: TimerOwner::new(0),
            function: "tick".into(),
            interval: Duration::from_secs(1),
            kind: brul_ident::TimerKind::Every,
        })]
    );
}

#[test]
pub(super) fn dispatch_ignores_events_without_a_handler() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let (id, mut ui) = typed_dispatch(&component, Widget::text(""), |_| Vec::new());
    let other = Widget::text("other").id();
    assert!(
        ui.dispatch(&[
            RawUiEvent::widget(
                id,
                brul_gui::RawEvent::drag(0, 0, brul_gui::KeyModifiers::default())
            )
            .into(),
            DispatchEvent::semantic(other, Event::click()),
        ])
        .expect("dispatch")
        .is_empty()
    );
    assert!(!typed_flag(&ui.component, "ran"));
}

#[test]
pub(super) fn dispatch_returns_commands_it_cannot_handle() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let (_, mut ui) = typed_dispatch(&component, Widget::text(""), |_| Vec::new());
    ui.commands.borrow_mut().push(WindowCommand::Focus);
    assert_eq!(
        ui.dispatch(&[]).expect("dispatch"),
        vec![WindowCommand::Focus]
    );
}

#[test]
pub(super) fn a_failing_handler_reaches_the_caller_as_a_typed_error() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    fn failing_click(_: &mut Component) -> Result<(), CoreError> {
        Err(CoreError::UnknownCommand("boom".to_owned()))
    }

    let component = typed_component(graph.clone());
    let (id, mut ui) = typed_dispatch(&component, Widget::text(""), |_| {
        vec![Handler::new(
            &component,
            None,
            EventKind::Click,
            failing_click,
        )]
    });

    let error = ui
        .dispatch(&[DispatchEvent::semantic(id, Event::click())])
        .expect_err("handler failed");
    assert!(matches!(
        error,
        crate::RunError::Core(CoreError::UnknownCommand(name)) if name == "boom"
    ));
}
