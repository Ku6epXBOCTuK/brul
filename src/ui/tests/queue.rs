use super::*;
use dispatch::{typed_component, typed_flag};

fn ui_with_click_handler(state: &'static str) -> (Ui, ComponentHandle) {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();

    let component = typed_component(graph.clone());
    let hooks = Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", state),
        component: Rc::clone(&component),
        params: Vec::new(),
        apply: |_| Ok(()),
        event: |_, _| Ok(Dispatch::CONTINUE),
        raw_event: |_, _| Ok(Dispatch::CONTINUE),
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
    let ui: Ui = Ui::assemble_with(
        Rc::clone(&component),
        built,
        ThemeIndex::new(0),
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
    assert!(!typed_flag(&component_a, "ran"));
    assert!(!typed_flag(&component_b, "ran"));

    ui_b.settle().expect("settle");
    assert!(!typed_flag(&component_a, "ran"));
    assert!(typed_flag(&component_b, "ran"));
}

#[test]
fn an_effect_is_not_flushed_by_another_ui_dispatch() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (mut ui_a, component_a) = ui_with_click_handler("a");
    let signal = graph.signal(0);
    let observed = signal.clone();
    let runs = Rc::new(std::cell::Cell::new(0));
    let seen = Rc::clone(&runs);
    let _effect = graph.effect(move || {
        observed.get();
        seen.set(seen.get() + 1);
    });
    runs.set(0);
    signal.set(1);

    let context_a = ui_a.context();
    let capability = capability_context(
        &context_a,
        EventTarget::Window,
        StateId::source("test", "a"),
        component_a,
        None,
    );
    capability.emit_event(UiEvent::window(Event::click()));

    ui_a.dispatch(&[key_event()]).expect("dispatch");
    assert_eq!(runs.get(), 0);

    reactive.flush();
    assert_eq!(runs.get(), 1);
}
