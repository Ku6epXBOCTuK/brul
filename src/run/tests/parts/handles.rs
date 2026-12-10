use super::*;
#[test]
pub(super) fn a_handle_message_reaches_the_component() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let seeds = [("name", Value::String("".into()))];
    let component = generated_component(NAMES, None, &seeds, graph).expect("component");
    let defs = vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: seeded_view,
        setup: |_| {},
    }];
    let mut runtime = Runtime::new(
        defs,
        reactive,
        component,
        Rc::new(RefCell::new(Vec::new())),
        ThemeChannel::new(None),
        Vec::new(),
        None,
    );
    runtime
        .create(WindowKey(0), ColorScheme::Dark)
        .expect("window");
    let id = LAST_ID
        .with(|slot| slot.borrow_mut().take())
        .expect("widget");

    runtime
        .frame(vec![scoped(Message::Set("name".to_owned(), "live".into()))])
        .expect("apply");

    let tree = &mut runtime.uis[&WindowKey(0)].tree.borrow_mut();
    assert!(!tree.set_text(id, "live".to_owned()));
}

#[test]
pub(super) fn a_handle_call_runs_the_script_function() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let seeds = [("name", Value::String("".into()))];
    let script = Script::Generated {
        init: noop_init,
        dispatch: mark,
    };
    let component = generated_component(NAMES, Some(script), &seeds, graph).expect("component");
    let defs = vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: seeded_view,
        setup: |_| {},
    }];
    let mut runtime = Runtime::new(
        defs,
        reactive,
        component,
        Rc::new(RefCell::new(Vec::new())),
        ThemeChannel::new(None),
        Vec::new(),
        None,
    );
    runtime
        .create(WindowKey(0), ColorScheme::Dark)
        .expect("window");
    let id = LAST_ID
        .with(|slot| slot.borrow_mut().take())
        .expect("widget");

    runtime
        .frame(vec![scoped(Message::Call("mark".to_owned(), Vec::new()))])
        .expect("apply");

    let tree = &mut runtime.uis[&WindowKey(0)].tree.borrow_mut();
    assert!(!tree.set_text(id, "called".to_owned()));
}

#[test]
pub(super) fn a_tracked_failure_reaches_the_producer_thread() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = generated_component(NAMES, None, &[], graph).expect("component");
    let mut runtime = Runtime::new(
        vec![WindowDef {
            name: "Only",
            config: WindowConfig::default(),
            view: seeded_view,
            setup: |_| {},
        }],
        reactive,
        component,
        Rc::new(RefCell::new(Vec::new())),
        ThemeChannel::new(None),
        Vec::new(),
        None,
    );
    let (reply, receiver) = std::sync::mpsc::sync_channel(1);
    runtime
        .frame(vec![ScopedMessage {
            window: WindowKey(0),
            message: Message::Tracked {
                message: Box::new(Message::Set("missing".to_owned(), Value::Null)),
                reply,
            },
        }])
        .expect("apply");

    let producer = std::thread::spawn(move || receiver.recv().expect("reply"));
    let error = producer.join().expect("producer").expect("error");
    assert!(matches!(
        error,
        RunError::Script(crate::Error::Undefined(name)) if name == "missing"
    ));
}

pub(super) fn record_widget_event(
    _component: &mut Component,
    _arguments: &[Dyn],
) -> Result<Dyn, crate::Error> {
    WIDGET_CALLS.with(|calls| calls.borrow_mut().push("changed".to_owned()));
    Ok(Dyn::null())
}

pub(super) fn stateful_view(
    _theme: Option<TestTheme>,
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
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = generated_component(NAMES, None, &[], graph).expect("component");
    let mut runtime = Runtime::new(
        vec![WindowDef {
            name: "Only",
            config: WindowConfig::default(),
            view: stateful_view,
            setup: |_| {},
        }],
        reactive,
        component,
        Rc::new(RefCell::new(Vec::new())),
        ThemeChannel::new(Some(TestTheme::Dark)),
        Vec::new(),
        None,
    );
    runtime
        .create(WindowKey(0), ColorScheme::Dark)
        .expect("window");
    let states = Rc::clone(&runtime.uis[&WindowKey(0)].states);
    let count = states
        .borrow()
        .get_cloned::<Rc<RefCell<i32>>>(WIDGET_STATE)
        .expect("state");
    assert_eq!(*count.borrow(), 1);

    runtime
        .uis
        .get_mut(&WindowKey(0))
        .expect("ui")
        .set_theme(TestTheme::Light)
        .expect("theme");
    assert_eq!(*count.borrow(), 1);
}

#[test]
fn a_widget_event_reaches_the_state_owner() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = generated_component(NAMES, None, &[], graph).expect("component");
    let mut runtime = Runtime::new(
        vec![WindowDef {
            name: "Only",
            config: WindowConfig::default(),
            view: stateful_view,
            setup: |_| {},
        }],
        reactive,
        component,
        Rc::new(RefCell::new(Vec::new())),
        ThemeChannel::new(None),
        Vec::new(),
        None,
    );
    runtime
        .create(WindowKey(0), ColorScheme::Dark)
        .expect("window");

    runtime
        .frame(vec![scoped(Message::Widget {
            state: WIDGET_STATE,
            event: "changed".to_owned(),
            arguments: Vec::new(),
        })])
        .expect("apply");

    assert_eq!(
        WIDGET_CALLS.with(|calls| calls.borrow().clone()),
        vec!["changed".to_owned()]
    );
}

#[test]
fn a_handle_call_passes_arguments() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    const CALL_NAMES: &[&str] = &["name", "label"];
    let seeds = [("name", Value::from(""))];
    let script = Script::Generated {
        init: noop_init,
        dispatch: mark_with_arg,
    };
    let component =
        generated_component(CALL_NAMES, Some(script), &seeds, graph).expect("component");
    let mut runtime = Runtime::new(
        defs(),
        reactive,
        component,
        Rc::new(RefCell::new(Vec::new())),
        ThemeChannel::new(None),
        Vec::new(),
        None,
    );

    runtime
        .frame(vec![scoped(Message::Call(
            "mark".to_owned(),
            vec![Value::from("argument")],
        ))])
        .expect("apply");

    assert_eq!(
        runtime.component.borrow().read("name"),
        Ok(Value::from("argument"))
    );
}

#[cfg(debug_assertions)]
#[test]
pub(super) fn a_state_change_arms_a_capture() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let seeds = [("name", Value::from(""))];
    let component = generated_component(NAMES, None, &seeds, graph).expect("component");
    let previous = component.borrow().read("name").expect("read");
    let defs = vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: empty_view,
        setup: |_| {},
    }];
    let mut runtime = Runtime::new(
        defs,
        reactive,
        component,
        Rc::new(RefCell::new(Vec::new())),
        ThemeChannel::new(None),
        Vec::new(),
        None,
    );
    let commands = Rc::new(RefCell::new(Vec::new()));
    runtime.sink = Some(Box::new(Recorder(Rc::clone(&commands))));
    runtime.state_captures = vec![StateCapture {
        name: "name".to_owned(),
        value: Value::from("live"),
        frames: 2,
        previous,
        fired: false,
    }];

    runtime
        .frame(vec![scoped(Message::Set(
            "name".to_owned(),
            Value::from("live"),
        ))])
        .expect("frame");
    runtime.frame(Vec::new()).expect("next frame");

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
    _theme: Option<TestTheme>,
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

fn hide_dispatch(
    component: &mut Component,
    name: &str,
    _arguments: Vec<Dyn>,
) -> Result<Dyn, crate::Error> {
    if name != "hide" {
        return Err(crate::Error::UnknownFunction(name.to_owned()));
    }
    brul_script::eval::call(component, "hideWindow", Vec::new())?;
    Ok(Dyn::null())
}

#[test]
fn a_handle_call_targets_its_window() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    const HIDE_NAMES: &[&str] = &["hide"];
    let script = Script::Generated {
        init: noop_init,
        dispatch: hide_dispatch,
    };
    let component = generated_component(HIDE_NAMES, Some(script), &[], graph).expect("component");
    let commands = Rc::new(RefCell::new(Vec::new()));
    component.borrow_mut().set_host(CommandHost {
        commands: Rc::clone(&commands),
        app: None,
        windows: Rc::new(HashMap::new()),
        theme: ThemeChannel::<TestTheme>::new(None),
    });
    let defs = vec![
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
    ];
    let recorded = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = Runtime::new(
        defs,
        reactive,
        component,
        commands,
        ThemeChannel::new(None),
        Vec::new(),
        Some(Box::new(Recorder(Rc::clone(&recorded)))),
    );
    runtime
        .create(WindowKey(0), ColorScheme::Dark)
        .expect("main window");
    runtime
        .create(WindowKey(1), ColorScheme::Dark)
        .expect("other window");

    runtime
        .frame(vec![ScopedMessage {
            window: WindowKey(1),
            message: Message::Call("hide".to_owned(), Vec::new()),
        }])
        .expect("apply");

    assert_eq!(
        *recorded.borrow(),
        vec![ScopedCommand {
            window: WindowKey(1),
            command: WindowCommand::Hide,
        }]
    );
}

#[test]
fn a_handle_set_carries_a_list() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component =
        generated_component(NAMES, None, &[("name", Value::Null)], graph).expect("component");
    let mut runtime = Runtime::new(
        defs(),
        reactive,
        component,
        Rc::new(RefCell::new(Vec::new())),
        ThemeChannel::new(None),
        Vec::new(),
        None,
    );
    let rows = Value::Array(vec![Value::from(1.0), Value::from(2.0)].into());

    runtime
        .frame(vec![scoped(Message::Set("name".to_owned(), rows.clone()))])
        .expect("apply");

    assert_eq!(runtime.component.borrow().read("name"), Ok(rows));
}
