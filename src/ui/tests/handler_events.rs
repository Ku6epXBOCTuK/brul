use super::*;

pub(super) fn component_with(
    graph: brul::ReactiveHandle,
    declared: &[&'static str],
) -> ComponentHandle {
    let mut component = Component::new(graph);
    for name in declared {
        component.slot::<bool>(name, false).expect("declared");
    }
    component.register_event_call("tick", set_ran);
    component.register_event_call("applied", applied_call);
    component.register_event_call("schedule", schedule_tick);
    Rc::new(RefCell::new(component))
}

pub(super) fn noop_init(_: &mut Component) -> Result<(), CoreError> {
    Ok(())
}

pub(super) fn set_ran(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<bool>("ran", false)?.set(true);
    Ok(())
}

pub(super) fn schedule_tick(component: &mut Component) -> Result<(), CoreError> {
    component.every(1000.0, "tick")?;
    Ok(())
}

pub(super) fn applied_call(component: &mut Component) -> Result<(), CoreError> {
    component
        .slot::<String>("label", String::new())?
        .set("after".to_owned());
    Ok(())
}

pub(super) fn script_with<F>(init: F) -> F
where
    F: Fn(&mut Component) -> Result<(), CoreError>,
{
    init
}

pub(super) fn shown_false(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<bool>("shown", false)?;
    Ok(())
}

pub(super) fn shown_and_label(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<bool>("shown", false)?;
    component.slot::<String>("label", "bound".to_owned())?;
    Ok(())
}

pub(super) fn dispatching(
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

#[test]
pub(super) fn a_close_handler_keeps_the_window_open() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = component_with(graph.clone(), &["ran"]);
    let (_, mut ui) = dispatching(&component, Widget::text(""), |_| {
        vec![Handler::new(&component, None, EventKind::Close, set_ran)]
    });

    assert!(
        ui.dispatch(&[UiEvent::window(Event::close()).into()])
            .expect("dispatch")
            .is_empty()
    );
    assert_eq!(
        ui.component.borrow().state_text("ran"),
        Ok("true".to_owned())
    );
}

#[test]
pub(super) fn a_close_without_a_handler_closes_the_window() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = component_with(graph.clone(), &[]);
    let (_, mut ui) = dispatching(&component, Widget::text(""), |_| Vec::new());

    assert_eq!(
        ui.dispatch(&[UiEvent::window(Event::close()).into()])
            .expect("dispatch"),
        vec![WindowCommand::Close]
    );
}
