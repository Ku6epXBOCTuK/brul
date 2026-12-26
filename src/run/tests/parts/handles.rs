use super::*;
use crate::FrameworkCommand;

#[test]
pub(super) fn a_handle_message_reaches_the_component() {
    let defs = vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: seeded_view,
        setup: |_| {},
    }];
    let mut runtime = runtime_with(defs);
    runtime.create(WindowKey(0)).expect("window");
    let id = LAST_ID
        .with(|slot| slot.borrow_mut().take())
        .expect("widget");

    runtime
        .update(
            WindowKey(0),
            vec![Message::Set {
                name: NAME.to_owned(),
                value: "live".into(),
            }],
        )
        .expect("apply");

    let tree = &mut runtime.uis[&WindowKey(0)].tree.borrow_mut();
    assert!(!tree.set_text(id, "live".to_owned()));
}

#[test]
pub(super) fn a_handle_call_reaches_the_command_host() {
    let defs = vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: seeded_view,
        setup: |_| {},
    }];
    let mut runtime = runtime_with(defs);
    runtime.create(WindowKey(0)).expect("window");
    let sent = Rc::new(RefCell::new(Vec::new()));
    runtime.sink = Some(Box::new(Recorder(Rc::clone(&sent))));

    runtime
        .update(
            WindowKey(0),
            vec![Message::Call(FrameworkCommand::HideWindow)],
        )
        .expect("apply");

    assert_eq!(
        *sent.borrow(),
        vec![ScopedCommand {
            window: WindowKey(0),
            command: WindowCommand::Hide,
        }]
    );
}

#[test]
pub(super) fn a_tracked_failure_reaches_the_producer_thread() {
    let mut runtime = runtime_with(vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: seeded_view,
        setup: |_| {},
    }]);
    let (reply, receiver) = std::sync::mpsc::sync_channel(1);
    runtime
        .frame(vec![ScopedMessage {
            window: WindowKey(0),
            message: Message::Tracked {
                message: Box::new(Message::Set {
                    name: "missing".to_owned(),
                    value: "live".into(),
                }),
                reply,
            },
        }])
        .expect("apply");

    let producer = std::thread::spawn(move || receiver.recv().expect("reply"));
    let error = producer.join().expect("producer").expect("error");
    assert!(matches!(
        error,
        RunError::Core(CoreError::UnknownState(name)) if name == "missing"
    ));
}

pub(super) fn record_widget_event(_component: &mut Component) -> Result<(), CoreError> {
    WIDGET_CALLS.with(|calls| calls.borrow_mut().push("changed".to_owned()));
    Ok(())
}

pub(super) fn stateful_view(
    _theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let count = build.state(WIDGET_STATE, component, || Rc::new(RefCell::new(0)));
    *count.borrow_mut() += 1;
    component
        .borrow_mut()
        .register_event_call("changed", record_widget_event);
    Ok(Built {
        widget: Widget::text(""),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

#[test]
fn a_widget_state_survives_a_theme_change() {
    let mut runtime = runtime_with_theme(
        vec![WindowDef {
            name: "Only",
            config: WindowConfig::default(),
            view: stateful_view,
            setup: |_| {},
        }],
        TestTheme::Dark.into(),
    );
    runtime.create(WindowKey(0)).expect("window");
    let states = Rc::clone(&runtime.uis[&WindowKey(0)].states);
    let count = states
        .borrow()
        .get_cloned::<Rc<RefCell<i32>>>(WIDGET_STATE)
        .expect("state");
    assert_eq!(*count.borrow(), 1);

    runtime.theme.set(TestTheme::Light);
    runtime.frame(Vec::new()).expect("frame");
    assert_eq!(*count.borrow(), 1);
}

#[test]
fn a_widget_event_reaches_the_state_owner() {
    let mut runtime = runtime_with(vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: stateful_view,
        setup: |_| {},
    }]);
    runtime.create(WindowKey(0)).expect("window");

    runtime
        .update(
            WindowKey(0),
            vec![Message::Widget {
                state: WIDGET_STATE,
                event: "changed",
            }],
        )
        .expect("apply");

    assert_eq!(
        WIDGET_CALLS.with(|calls| calls.borrow().clone()),
        vec!["changed".to_owned()]
    );
}

#[cfg(debug_assertions)]
#[test]
pub(super) fn a_state_change_arms_a_capture() {
    let mut runtime = runtime_with(vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: empty_view,
        setup: |_| {},
    }]);
    let previous = runtime.component().borrow().state_text(NAME).expect("read");
    let commands = Rc::new(RefCell::new(Vec::new()));
    runtime.sink = Some(Box::new(Recorder(Rc::clone(&commands))));
    runtime.state_captures = vec![StateCapture {
        name: NAME.to_owned(),
        value: "live".to_owned(),
        frames: 2,
        previous,
        fired: false,
    }];

    runtime
        .update(
            WindowKey(0),
            vec![Message::Set {
                name: NAME.to_owned(),
                value: "live".into(),
            }],
        )
        .expect("frame");
    runtime.flush().expect("next frame");

    let sent = commands.borrow();
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        &sent[0].command,
        WindowCommand::CaptureFrame { label, after_frames }
            if label == "name" && *after_frames == 2
    ));
}

struct Recorder(Rc<RefCell<Vec<ScopedCommand>>>);

impl CommandSink for Recorder {
    fn send(&self, command: ScopedCommand) {
        self.0.borrow_mut().push(command);
    }
}

fn empty_view(
    _theme: ThemeIndex,
    _build: &mut Build,
    _component: &ComponentHandle,
) -> Result<Built, ViewError> {
    Ok(Built {
        widget: Widget::text(""),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

#[test]
fn a_handle_call_targets_its_window() {
    let recorded = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = runtime_with(vec![
        WindowDef {
            name: "Main",
            config: WindowConfig::default(),
            view: empty_view,
            setup: |_| {},
        },
        WindowDef {
            name: "Other",
            config: WindowConfig::default(),
            view: empty_view,
            setup: |_| {},
        },
    ]);
    runtime.sink = Some(Box::new(Recorder(Rc::clone(&recorded))));
    runtime.create(WindowKey(0)).expect("main window");
    runtime.create(WindowKey(1)).expect("other window");

    runtime
        .update(
            WindowKey(1),
            vec![Message::Call(FrameworkCommand::HideWindow)],
        )
        .expect("apply");

    assert_eq!(
        *recorded.borrow(),
        vec![ScopedCommand {
            window: WindowKey(1),
            command: WindowCommand::Hide,
        }]
    );
}
