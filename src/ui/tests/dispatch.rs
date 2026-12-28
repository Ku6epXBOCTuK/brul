use super::*;

thread_local! {
    static PROBE_VALUE: RefCell<Option<crate::Signal<String>>> = const { RefCell::new(None) };
}

pub(super) fn typed_component(graph: brul::ReactiveHandle) -> ComponentHandle {
    Rc::new(RefCell::new(Component::new(graph)))
}

pub(super) fn typed_dispatch(
    component: &ComponentHandle,
    widget: Widget,
    handlers: impl FnOnce(WidgetId) -> Vec<Handler>,
) -> (WidgetId, Ui) {
    let id = widget.id();
    let built = Built {
        widget,
        bindings: Vec::new(),
        handlers: handlers(id),
        props: Vec::new(),
    };
    (
        id,
        Ui::assemble(
            Rc::clone(component),
            built,
            ThemeIndex::new(0),
            Vec::new(),
            EventQueue::default(),
        ),
    )
}

pub(super) fn typed_flag(component: &ComponentHandle, name: &'static str) -> bool {
    component
        .borrow_mut()
        .slot::<bool>(name, false)
        .expect("bool slot")
        .get()
}

pub(super) fn typed_num(component: &ComponentHandle, name: &'static str) -> u32 {
    component
        .borrow_mut()
        .slot::<u32>(name, 0)
        .expect("u32 slot")
        .get()
}

pub(super) fn typed_text(component: &ComponentHandle, name: &'static str) -> String {
    component
        .borrow_mut()
        .slot::<String>(name, String::new())
        .expect("text slot")
        .get()
}

pub(super) fn typed_has_state(component: &ComponentHandle, name: &str) -> bool {
    component.borrow().state_type(name).is_some()
}

pub(super) fn typed_set_flag(component: &ComponentHandle, name: &'static str, value: bool) {
    component
        .borrow_mut()
        .slot::<bool>(name, false)
        .expect("bool slot")
        .set(value);
}

pub(super) fn typed_set_num(component: &ComponentHandle, name: &'static str, value: u32) {
    component
        .borrow_mut()
        .slot::<u32>(name, 0)
        .expect("u32 slot")
        .set(value);
}

pub(super) fn typed_set_text(component: &ComponentHandle, name: &'static str, value: &str) {
    component
        .borrow_mut()
        .slot::<String>(name, String::new())
        .expect("text slot")
        .set(value.to_owned());
}

pub(super) fn typed_noop_seeds(_: &mut Component) -> Result<(), CoreError> {
    Ok(())
}

pub(super) fn typed_set_ran(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<bool>("ran", false)?.set(true);
    Ok(())
}

pub(super) fn typed_set_off(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<bool>("off", false)?.set(true);
    Ok(())
}

pub(super) fn typed_set_script(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<bool>("script", false)?.set(true);
    Ok(())
}

#[derive(Default)]
pub(super) struct ProbeState {
    applied: Vec<String>,
}

#[derive(Default)]
pub(super) struct ProbeApp {
    probe: RefCell<Option<ProbeState>>,
}

impl brul::AttachState<ProbeState> for ProbeApp {
    fn attach_cell(&self) -> &RefCell<Option<ProbeState>> {
        &self.probe
    }
}

pub(super) fn probe_param(component: &mut Component) -> Result<(), CoreError> {
    let value = PROBE_VALUE.with(|cell| cell.borrow().as_ref().expect("probe value").get());
    component.slot::<String>("param", String::new())?.set(value);
    Ok(())
}

pub(super) fn noop_apply<A>(_ctx: &CapabilityContext<A>) -> Result<(), ViewError> {
    Ok(())
}

pub(super) fn probe_apply<A: brul::AttachState<ProbeState>>(
    ctx: &CapabilityContext<A>,
) -> Result<(), ViewError> {
    let cell = ctx.attach_cell::<ProbeState>();
    if cell.borrow().is_none() {
        *cell.borrow_mut() = Some(ProbeState::default());
    }
    let value = ctx
        .component()
        .borrow_mut()
        .slot::<String>("param", String::new())?
        .get();
    if let Some(probe) = cell.borrow_mut().as_mut() {
        probe.applied.push(value);
    }
    Ok(())
}

pub(super) fn probe_event<A>(ctx: &CapabilityContext<A>, event: &UiEvent) -> HookResult {
    if matches!(event.event, Event::Click { .. }) {
        ctx.component()
            .borrow_mut()
            .slot::<bool>("ran", false)?
            .set(true);
        Ok(Dispatch::stop())
    } else {
        Ok(Dispatch::CONTINUE)
    }
}

pub(super) fn ignore_raw_event<A>(_ctx: &CapabilityContext<A>, _event: &RawUiEvent) -> HookResult {
    Ok(Dispatch::CONTINUE)
}

pub(super) fn probe_cleanup<A>(ctx: &CapabilityContext<A>) {
    ctx.component()
        .borrow_mut()
        .slot::<bool>("cleaned", false)
        .expect("cleaned")
        .set(true);
}

pub(super) fn window_raw_key<A>(ctx: &CapabilityContext<A>, _event: &RawUiEvent) -> HookResult {
    typed_set_flag(ctx.component(), "attach", true);
    ctx.emit_event(UiEvent::window(Event::key(
        brul_gui::KeyPress::from("Enter"),
        brul_gui::KeyModifiers::default(),
    )));
    Ok(Dispatch::CONTINUE)
}

pub(super) fn window_semantic_key(ctx: &CapabilityContext, _event: &UiEvent) -> HookResult {
    typed_set_flag(ctx.component(), "seen", true);
    Ok(Dispatch::CONTINUE)
}

pub(super) fn typed_record_key_code(ctx: &CapabilityContext, event: &UiEvent) -> HookResult {
    if let Event::Key { key, .. } = &event.event {
        typed_set_text(ctx.component(), "seen", &key.code.to_string());
    }
    Ok(Dispatch::CONTINUE)
}

pub(super) fn typed_record_widget_target(ctx: &CapabilityContext, event: &UiEvent) -> HookResult {
    if let Some(id) = event.target.widget() {
        typed_set_num(ctx.component(), "seen", id.get());
    }
    Ok(Dispatch::CONTINUE)
}

pub(super) fn typed_record_raw_target(ctx: &CapabilityContext, event: &RawUiEvent) -> HookResult {
    if let Some(id) = event.target.widget() {
        typed_set_num(ctx.component(), "attach", id.get());
    }
    Ok(Dispatch::CONTINUE)
}

pub(super) fn typed_emit_raw_on_key(ctx: &CapabilityContext, event: &RawUiEvent) -> HookResult {
    if let Some(id) = event.target.widget() {
        ctx.emit_raw_event(RawUiEvent::widget(
            id,
            brul_gui::RawEvent::paste(String::new()),
        ));
    }
    Ok(Dispatch::CONTINUE)
}

pub(super) fn typed_record_raw_paste(ctx: &CapabilityContext, event: &RawUiEvent) -> HookResult {
    if matches!(event.event, brul_gui::RawEvent::Paste { .. }) {
        typed_set_flag(ctx.component(), "seen", true);
    }
    Ok(Dispatch::CONTINUE)
}

#[test]
pub(super) fn a_capability_gets_the_clipboard_from_the_ui() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    struct MemoryClipboard;

    impl Clipboard for MemoryClipboard {
        fn read(&self) -> Option<crate::gui::ClipboardData> {
            Some(crate::gui::ClipboardData::from(String::from("copied")))
        }

        fn write(&self, _data: &crate::gui::ClipboardData) {}
    }

    fn see_clipboard(ctx: &CapabilityContext) -> Result<(), ViewError> {
        let present = ctx.clipboard().is_some();
        ctx.component()
            .borrow_mut()
            .slot::<bool>("seen", false)?
            .set(present);
        Ok(())
    }

    let component = typed_component(graph.clone());
    let hooks = Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "clipboard-capability"),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: see_clipboard,
        event: |_, _| Ok(Dispatch::CONTINUE),
        raw_event: |_, _| Ok(Dispatch::CONTINUE),
        cleanup: |_| {},
        events: EventSet::empty(),
        raw_events: RawEventSet::empty(),
    };
    let mut ui: Ui = Ui::assemble_with(
        Rc::clone(&component),
        Built {
            widget: Widget::text(""),
            bindings: Vec::new(),
            handlers: Vec::new(),
            props: Vec::new(),
        },
        ThemeIndex::new(0),
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities: vec![hooks],
            nested: Vec::new(),
            app: Rc::new(()),
            event_sink: None,
            clipboard: Some(Rc::new(MemoryClipboard)),
            gpu: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    ui.settle().expect("settle");
    assert!(typed_flag(&component, "seen"));
}

#[test]
pub(super) fn dispatch_calls_the_handler_of_the_widget() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let (id, mut ui) = typed_dispatch(&component, Widget::text(""), |id| {
        vec![Handler::new(
            &component,
            Some(id),
            EventKind::Click,
            typed_set_ran,
        )]
    });
    ui.dispatch(&[DispatchEvent::semantic(id, Event::click())])
        .expect("dispatch");
    assert!(typed_flag(&ui.component, "ran"));
}

#[test]
pub(super) fn attachment_reruns_vetoes_events_and_cleans_up() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    PROBE_VALUE.with(|cell| *cell.borrow_mut() = Some(graph.signal("first".to_owned())));
    let widget = Widget::text("");
    let id = widget.id();
    let hooks = Hooks {
        target: EventTarget::Widget(id),
        state: StateId::source("test", "seven"),
        component: Rc::clone(&component),
        params: vec![probe_param],
        apply: probe_apply,
        event: probe_event,
        raw_event: ignore_raw_event,
        cleanup: probe_cleanup,
        events: EventSet::from([EventKind::Click]),
        raw_events: RawEventSet::empty(),
    };
    let built = Built {
        widget,
        bindings: Vec::new(),
        handlers: vec![Handler::new(
            &component,
            Some(id),
            EventKind::Click,
            typed_set_script,
        )],
        props: Vec::new(),
    };
    let mut ui: Ui<ProbeApp> = Ui::assemble_with(
        Rc::clone(&component),
        built,
        ThemeIndex::new(0),
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities: vec![hooks],
            nested: Vec::new(),
            app: Rc::new(ProbeApp::default()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    ui.settle().expect("settle");
    let app = Rc::clone(&ui.app);
    let applied = || {
        app.probe
            .borrow()
            .as_ref()
            .expect("probe state")
            .applied
            .clone()
    };
    assert_eq!(applied(), ["first".to_owned()]);

    PROBE_VALUE.with(|cell| {
        cell.borrow()
            .as_ref()
            .expect("probe value")
            .set("second".to_owned());
    });
    reactive.flush();
    ui.settle().expect("settle");
    assert_eq!(applied(), ["first".to_owned(), "second".to_owned()]);

    ui.dispatch(&[DispatchEvent::semantic(id, Event::click())])
        .expect("dispatch");
    assert!(typed_flag(&component, "ran"));
    assert!(!typed_flag(&component, "script"));

    drop(ui);
    assert!(typed_flag(&component, "cleaned"));
}

#[test]
pub(super) fn dispatch_runs_the_first_of_two_handlers_of_a_widget() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let (id, mut ui) = typed_dispatch(&component, Widget::text(""), |id| {
        vec![
            Handler::new(&component, Some(id), EventKind::Click, typed_set_ran),
            Handler::new(&component, Some(id), EventKind::Click, typed_set_off),
        ]
    });

    ui.dispatch(&[DispatchEvent::semantic(id, Event::click())])
        .expect("dispatch");
    assert!(typed_flag(&ui.component, "ran"));
    assert!(!typed_flag(&ui.component, "off"));
}

#[test]
pub(super) fn dispatch_passes_the_key_code() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let hooks = Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "key-code"),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: noop_apply,
        event: typed_record_key_code,
        raw_event: ignore_raw_event,
        cleanup: |_| {},
        events: EventSet::from([EventKind::Key]),
        raw_events: RawEventSet::empty(),
    };
    let mut ui: Ui = Ui::assemble_with(
        Rc::clone(&component),
        Built {
            widget: Widget::text(""),
            bindings: Vec::new(),
            handlers: Vec::new(),
            props: Vec::new(),
        },
        ThemeIndex::new(0),
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities: vec![hooks],
            nested: Vec::new(),
            app: Rc::new(()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    ui.dispatch(&[UiEvent::window(Event::key(
        brul_gui::KeyPress::from("Enter"),
        brul_gui::KeyModifiers::default(),
    ))
    .into()])
        .expect("dispatch");
    assert_eq!(typed_text(&component, "seen"), "Enter");
}

#[test]
pub(super) fn dispatch_passes_a_key_to_the_widget_then_the_window() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let widget = Widget::text("");
    let id = widget.id();
    let hooks = Hooks {
        target: EventTarget::Widget(id),
        state: StateId::source("test", "widget-key"),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: noop_apply,
        event: typed_record_widget_target,
        raw_event: ignore_raw_event,
        cleanup: |_| {},
        events: EventSet::from([EventKind::Key]),
        raw_events: RawEventSet::empty(),
    };
    let built = Built {
        widget,
        bindings: Vec::new(),
        handlers: vec![Handler::new(
            &component,
            None,
            EventKind::Key,
            typed_set_ran,
        )],
        props: Vec::new(),
    };
    let mut ui: Ui = Ui::assemble_with(
        Rc::clone(&component),
        built,
        ThemeIndex::new(0),
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities: vec![hooks],
            nested: Vec::new(),
            app: Rc::new(()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    ui.dispatch(&[DispatchEvent::semantic(
        id,
        Event::key(
            brul_gui::KeyPress::from("Escape"),
            brul_gui::KeyModifiers::default(),
        ),
    )])
    .expect("dispatch");
    assert_eq!(typed_num(&component, "seen"), id.get());
    assert!(typed_flag(&component, "ran"));
}

#[test]
pub(super) fn dispatch_reaches_the_window_when_the_widget_is_gone() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let (_, mut ui) = typed_dispatch(&component, Widget::text(""), |_| {
        vec![Handler::new(
            &component,
            None,
            EventKind::Key,
            typed_set_ran,
        )]
    });
    let gone = Widget::text("").id();

    ui.dispatch(&[DispatchEvent::semantic(
        gone,
        Event::key(
            brul_gui::KeyPress::from("Escape"),
            brul_gui::KeyModifiers::default(),
        ),
    )])
    .expect("dispatch");

    assert!(typed_flag(&ui.component, "ran"));
}

#[test]
pub(super) fn a_raw_noop_key_reaches_the_capability_only() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let widget = Widget::text("");
    let id = widget.id();
    let built = Built {
        widget,
        bindings: Vec::new(),
        handlers: vec![
            Handler::new(&component, Some(id), EventKind::Key, typed_set_ran),
            Handler::new(&component, None, EventKind::Key, typed_set_ran),
        ],
        props: Vec::new(),
    };
    let hooks = Hooks {
        target: EventTarget::Widget(id),
        state: StateId::source("test", "seven"),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: noop_apply,
        event: ignore_ui_event,
        raw_event: typed_record_raw_target,
        cleanup: probe_cleanup,
        events: EventSet::empty(),
        raw_events: RawEventSet::from([brul_gui::RawKind::Key]),
    };
    let mut ui: Ui = Ui::assemble_with(
        Rc::clone(&component),
        built,
        ThemeIndex::new(0),
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities: vec![hooks],
            nested: Vec::new(),
            app: Rc::new(()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    ui.dispatch(&[RawUiEvent::widget(
        id,
        brul_gui::RawEvent::key_noop(
            brul_gui::KeyPress::from("Backspace"),
            brul_gui::KeyModifiers::default(),
        ),
    )
    .into()])
        .expect("dispatch");

    assert_eq!(typed_num(&ui.component, "attach"), id.get());
    assert!(!typed_has_state(&ui.component, "seen"));
    assert!(!typed_flag(&ui.component, "ran"));
}

#[test]
pub(super) fn a_capability_can_emit_a_raw_event_to_other_capabilities() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let widget = Widget::text("");
    let id = widget.id();
    let built = Built {
        widget,
        bindings: Vec::new(),
        handlers: vec![Handler::new(
            &component,
            Some(id),
            EventKind::Key,
            typed_set_ran,
        )],
        props: Vec::new(),
    };
    let emitter = Hooks {
        target: EventTarget::Widget(id),
        state: StateId::source("test", "seven"),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: noop_apply,
        event: ignore_ui_event,
        raw_event: typed_emit_raw_on_key,
        cleanup: probe_cleanup,
        events: EventSet::empty(),
        raw_events: RawEventSet::from([brul_gui::RawKind::Key]),
    };
    let observer = Hooks {
        target: EventTarget::Widget(id),
        state: StateId::source("test", "eight"),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: noop_apply,
        event: ignore_ui_event,
        raw_event: typed_record_raw_paste,
        cleanup: probe_cleanup,
        events: EventSet::empty(),
        raw_events: RawEventSet::from([brul_gui::RawKind::Paste]),
    };
    let mut ui: Ui = Ui::assemble_with(
        Rc::clone(&component),
        built,
        ThemeIndex::new(0),
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities: vec![emitter, observer],
            nested: Vec::new(),
            app: Rc::new(()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    ui.dispatch(&[RawUiEvent::widget(
        id,
        brul_gui::RawEvent::key_noop(
            brul_gui::KeyPress::from("Backspace"),
            brul_gui::KeyModifiers::default(),
        ),
    )
    .into()])
        .expect("dispatch");

    assert!(typed_flag(&ui.component, "seen"));
    assert!(!typed_flag(&ui.component, "ran"));
}

#[test]
pub(super) fn window_raw_capability_runs_once_per_physical_input() {
    fn fixed(width: u32, height: u32) -> brul_gui::LayoutStyle {
        brul_gui::LayoutStyle {
            width: brul_gui::Dimension::Px(width),
            height: brul_gui::Dimension::Px(height),
            ..brul_gui::LayoutStyle::default()
        }
    }
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let grandchild = Widget::text("leaf").with_layout(fixed(20, 20));
    let child = Widget::column(vec![grandchild]).with_layout(fixed(40, 40));
    let root = Widget::column(vec![child]).with_layout(fixed(80, 80));
    let component = typed_component(graph.clone());
    fn count_window(ctx: &CapabilityContext, event: &RawUiEvent) -> HookResult {
        assert_eq!(event.target, EventTarget::Window);
        let total = ctx
            .component()
            .borrow_mut()
            .slot::<u32>("count", 0)
            .expect("count")
            .get();
        ctx.component()
            .borrow_mut()
            .slot::<u32>("count", 0)
            .expect("count")
            .set(total + 1);
        Ok(Dispatch::CONTINUE)
    }
    let hooks = Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "window-raw-counter"),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: noop_apply,
        event: ignore_ui_event,
        raw_event: count_window,
        cleanup: |_| {},
        events: EventSet::empty(),
        raw_events: RawEventSet::from([brul_gui::RawKind::Press, brul_gui::RawKind::Release]),
    };
    let mut ui: Ui = Ui::assemble_with(
        Rc::clone(&component),
        Built {
            widget: root,
            bindings: Vec::new(),
            handlers: Vec::new(),
            props: Vec::new(),
        },
        ThemeIndex::new(0),
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities: vec![hooks],
            nested: Vec::new(),
            app: Rc::new(()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    ui.tree
        .borrow_mut()
        .layout(
            &mut TextEngine::new(),
            Size {
                width: 80,
                height: 80,
            },
            1.0,
        )
        .expect("layout");

    typed_set_num(&component, "count", 0);
    let down = ui.tree.borrow_mut().pointer_raw_down(5, 5).expect("down");
    assert!(down.len() > 1);
    ui.dispatch(&down).expect("dispatch down");
    assert_eq!(typed_num(&component, "count"), 1);

    let up = ui.tree.borrow_mut().pointer_raw_up(5, 5).expect("up");
    ui.dispatch(&up).expect("dispatch up");
    assert_eq!(typed_num(&component, "count"), 2);
}
