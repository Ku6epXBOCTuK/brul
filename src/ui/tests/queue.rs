use super::*;

fn ui_with_click_handler(state: &'static str) -> (Ui<TestTheme>, ComponentHandle) {
    let component = component_with(&["ran"]);
    let hooks = Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", state),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: |_, _| Ok(()),
        event: |_, _| Dispatch::CONTINUE,
        raw_event: |_, _| Dispatch::CONTINUE,
        cleanup: |_| {},
        events: EventSet::empty(),
        raw_events: RawEventSet::empty(),
    };
    let built = Built {
        widget: Widget::text(""),
        bindings: Vec::new(),
        handlers: vec![Handler::new(&component, None, EventKind::Click, set_ran)],
        props: Vec::new(),
    };
    let ui = Ui::assemble_with(
        Rc::clone(&component),
        built,
        themed_view,
        None,
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities: vec![hooks],
            nested: Vec::new(),
            states: Rc::new(RefCell::new(crate::States::default())),
            event_sink: None,
            clipboard: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    (ui, component)
}

#[test]
fn an_event_queued_by_one_ui_is_not_delivered_to_another() {
    let (mut ui_a, component_a) = ui_with_click_handler("a");
    let (mut ui_b, component_b) = ui_with_click_handler("b");

    let context_b = ui_b.context();
    let capability = capability_context(
        &context_b,
        EventTarget::Window,
        StateId::source("test", "b"),
        Rc::clone(&component_b),
        None,
    );
    capability.emit_event(UiEvent::window(Event::click()));

    ui_a.dispatch(&[key_event()]).expect("dispatch");
    assert_ne!(component_a.borrow().read("ran"), Ok(Value::Bool(true)));
    assert_ne!(component_b.borrow().read("ran"), Ok(Value::Bool(true)));

    ui_b.settle().expect("settle");
    assert_ne!(component_a.borrow().read("ran"), Ok(Value::Bool(true)));
    assert_eq!(component_b.borrow().read("ran"), Ok(Value::Bool(true)));
}
