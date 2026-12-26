use super::*;
use dispatch::{typed_component, typed_dispatch, typed_flag, typed_text};

thread_local! {
    static RAISED_QUEUE: RefCell<Option<EventQueue>> = const { RefCell::new(None) };
}

#[test]
pub(super) fn a_handler_event_runs_after_the_handler_returns() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    component
        .borrow_mut()
        .slot::<String>("label", String::new())
        .expect("label");
    let queue = EventQueue::default();
    RAISED_QUEUE.with(|cell| *cell.borrow_mut() = Some(queue.clone()));
    let built = raising_view(
        ThemeIndex::new(0),
        &mut Build::new(Services::default()),
        &component,
    )
    .expect("view");
    let click = built.handlers[0].widget.expect("widget");
    let text = built.bindings[0].widget;
    let mut ui: Ui = Ui::assemble_with(
        Rc::clone(&component),
        built,
        ThemeIndex::new(0),
        AssemblyParts {
            queue,
            structures: Vec::new(),
            capabilities: Vec::new(),
            nested: Vec::new(),
            states: Rc::new(RefCell::new(crate::States::default())),
            event_sink: None,
            clipboard: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );

    ui.dispatch(&[DispatchEvent::semantic(click, Event::click())])
        .expect("dispatch");
    reactive.flush();
    ui.settle().expect("settle");

    assert_eq!(typed_text(&component, "label"), "after");
    assert!(!ui.tree.borrow_mut().set_text(text, "after".to_owned()));
}

pub(super) fn schedule_child_tick(component: &mut Component) -> Result<(), CoreError> {
    component.slot::<bool>("ran", false)?;
    component.register_event_call("child_tick", set_ran);
    component.every(500.0, "child_tick")?;
    Ok(())
}

pub(super) fn child_timer_view(
    _theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    schedule_child_tick(&mut component.borrow_mut())?;
    let widget = Widget::text("child");
    let id = widget.id();
    Ok(Built {
        widget,
        bindings: Vec::new(),
        handlers: vec![Handler::new(component, Some(id), EventKind::Click, set_ran)],
        props: Vec::new(),
    })
}

pub(super) fn nested_timer_view(
    theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let child = runtime::instance(
        build,
        component,
        runtime::Instance {
            theme,
            view: child_timer_view,
            name: "TimerChild",
            props: &[],
            slots: &[],
        },
    )?;
    Ok(Built {
        widget: child.widget,
        bindings: Vec::new(),
        handlers: child.handlers,
        props: Vec::new(),
    })
}

#[test]
pub(super) fn a_timer_from_a_nested_component_runs_in_its_component() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let root = typed_component(graph.clone());
    root.borrow_mut().register_event_call("child_tick", set_ran);
    let mut build = Build::new(Services::default());
    let built = nested_timer_view(ThemeIndex::new(0), &mut build, &root).expect("view");
    let BuildParts {
        queue,
        structures,
        components: nested,
        ..
    } = build.finish();
    let commands = Rc::new(RefCell::new(Vec::new()));
    let mut ui: Ui = Ui::assemble_with(
        Rc::clone(&root),
        built,
        ThemeIndex::new(0),
        AssemblyParts {
            queue,
            structures,
            capabilities: Vec::new(),
            nested,
            states: Rc::new(RefCell::new(crate::States::default())),
            event_sink: None,
            clipboard: None,
        },
        Rc::clone(&commands),
        true,
    );
    assert_eq!(
        *commands.borrow(),
        vec![WindowCommand::Timer(TimerCommand::Start {
            id: brul_ident::TimerId::new(0),
            owner: TimerOwner::new(1),
            function: "child_tick".into(),
            interval: Duration::from_secs_f64(0.5),
            kind: brul_ident::TimerKind::Every,
        })]
    );
    let child = Rc::clone(&ui.components[1].component);
    ui.dispatch(&[UiEvent::window(Event::timer(TimerOwner::new(1), "child_tick".into())).into()])
        .expect("dispatch");
    assert!(typed_flag(&child, "ran"));
    assert!(!typed_flag(&root, "ran"));
}

#[test]
pub(super) fn dispatch_runs_a_timer() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    component.borrow_mut().register_event_call("tick", set_ran);
    let (_, mut ui) = typed_dispatch(&component, Widget::text(""), |_| Vec::new());
    ui.dispatch(&[UiEvent::window(Event::timer(TimerOwner::new(0), "tick".into())).into()])
        .expect("dispatch");
    assert!(typed_flag(&ui.component, "ran"));
}

#[test]
pub(super) fn owners_are_stable_across_theme_changes() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    let built = themed_view(
        ThemeIndex::new(0),
        &mut Build::new(Services::default()),
        &component,
    )
    .expect("view");
    let mut ui: Ui = Ui::assemble(
        component,
        built,
        ThemeIndex::new(0),
        Vec::new(),
        EventQueue::default(),
    );
    let first = ui.components[0].owner;
    ui.set_theme(TestTheme::Dark.into());
    let second = ui.components[0].owner;
    ui.set_theme(TestTheme::Light.into());
    let third = ui.components[0].owner;
    assert_eq!(first, second);
    assert_eq!(second, third);
}

#[test]
pub(super) fn a_timer_survives_a_theme_change() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = typed_component(graph.clone());
    component.borrow_mut().every(500.0, "tick").expect("every");
    component.borrow_mut().register_event_call("tick", set_ran);
    let built = themed_view(
        ThemeIndex::new(0),
        &mut Build::new(Services::default()),
        &component,
    )
    .expect("view");
    let mut ui: Ui = Ui::assemble(
        component,
        built,
        ThemeIndex::new(0),
        Vec::new(),
        EventQueue::default(),
    );
    let owner = ui.components[0].owner;
    ui.set_theme(TestTheme::Dark.into());
    assert_eq!(ui.components[0].owner, owner);
    ui.dispatch(&[UiEvent::window(Event::timer(owner, "tick".into())).into()])
        .expect("dispatch");
    assert!(typed_flag(&ui.component, "ran"));
}

#[test]
pub(super) fn a_vanished_if_branch_cancels_its_component_timer() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (component, built, structures, queue) =
        generated_built(timer_structure_view, ThemeIndex::new(0), shown_false, graph)
            .expect("launch succeeds");
    let mut ui: Ui = Ui::assemble(component, built, ThemeIndex::new(0), structures, queue);
    reactive.flush();
    ui.component
        .borrow_mut()
        .slot::<bool>("shown", false)
        .expect("assign")
        .set(true);
    reactive.flush();
    ui.settle().expect("settle");
    assert_eq!(ui.components.len(), 2);
    let owner = ui.components[1].owner;
    let starts = ui.dispatch(&[]).expect("dispatch");
    let id = match &starts[0] {
        WindowCommand::Timer(TimerCommand::Start { id, .. }) => *id,
        other => panic!("expected a timer start, got {other:?}"),
    };

    ui.component
        .borrow_mut()
        .slot::<bool>("shown", false)
        .expect("assign")
        .set(false);
    reactive.flush();
    ui.settle().expect("settle");
    assert_eq!(ui.components.len(), 1);
    assert_eq!(
        ui.dispatch(&[]).expect("dispatch"),
        vec![WindowCommand::Timer(TimerCommand::Cancel { id, owner })]
    );
}

#[test]
pub(super) fn a_removed_each_row_cancels_only_its_component_timer() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (component, built, structures, queue) =
        generated_built(timer_rows_view, ThemeIndex::new(0), list_script, graph)
            .expect("launch succeeds");
    let mut ui: Ui = Ui::assemble(component, built, ThemeIndex::new(0), structures, queue);
    reactive.flush();
    ui.component
        .borrow_mut()
        .slot::<String>("label", String::new())
        .expect("assign")
        .set("a,b".to_owned());
    reactive.flush();
    ui.settle().expect("settle");
    assert_eq!(ui.components.len(), 3);
    let starts = ui.dispatch(&[]).expect("dispatch");
    let timers: Vec<_> = starts
        .iter()
        .map(|command| match command {
            WindowCommand::Timer(TimerCommand::Start { id, owner, .. }) => (*id, *owner),
            other => panic!("expected a timer start, got {other:?}"),
        })
        .collect();
    assert_eq!(timers.len(), 2);

    ui.component
        .borrow_mut()
        .slot::<String>("label", String::new())
        .expect("assign")
        .set("a".to_owned());
    reactive.flush();
    ui.settle().expect("settle");
    assert_eq!(ui.components.len(), 2);
    let (removed_id, removed_owner) = timers
        .iter()
        .find(|(_, owner)| !ui.components.iter().any(|owned| owned.owner == *owner))
        .copied()
        .expect("one owner is gone");
    assert_eq!(
        ui.dispatch(&[]).expect("dispatch"),
        vec![WindowCommand::Timer(TimerCommand::Cancel {
            id: removed_id,
            owner: removed_owner
        })]
    );
}

pub(super) fn raising_view(
    theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let queue = RAISED_QUEUE.with(|cell| cell.borrow().as_ref().expect("raised queue").clone());
    let child = Widget::text("child");
    let click = child.id();
    let text = Widget::text("");
    let label = text.id();
    Ok(Built {
        widget: Widget::view(Direction::Column, vec![child, text]),
        bindings: vec![Binding::new(
            component,
            label,
            BindingTarget::Text(text!("label")),
        )],
        handlers: vec![
            Handler::new(
                component,
                Some(click),
                EventKind::Click,
                move |_: &mut Component| {
                    queue.push(UiEvent::window(Event::click()));
                    Ok(())
                },
            ),
            Handler::new(component, None, EventKind::Click, applied_call),
        ],
        props: Vec::new(),
    })
}
