use super::*;
#[test]
pub(super) fn a_handler_event_runs_after_the_handler_returns() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (component, built, structures, queue) =
        generated_built(raising_view, NAMES, ThemeIndex::new(0), &[], None, graph).expect("launch");
    component
        .borrow_mut()
        .declare("label", Value::String("".into()), false)
        .expect("declared");
    let click = built.handlers[0].widget.expect("widget");
    let text = built.bindings[0].widget;
    component.borrow_mut().set_dispatch(applied_dispatch);
    let mut ui: Ui = Ui::assemble(
        component,
        built,
        ThemeIndex::new(0),
        structures,
        None,
        queue,
    );

    ui.dispatch(&[DispatchEvent::semantic(click, Event::click())])
        .expect("dispatch");
    reactive.flush();

    assert_eq!(
        ui.component.borrow().read("label"),
        Ok(Value::String("after".into()))
    );
    assert!(!ui.tree.borrow_mut().set_text(text, "after".to_owned()));
}

pub(super) fn child_timer_view(
    _theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let widget = Widget::text("child");
    let id = widget.id();
    Ok(Built {
        widget,
        bindings: Vec::new(),
        handlers: vec![Handler::new(component, Some(id), EventKind::Click, set_ran)],
        props: Vec::new(),
    })
}

pub(super) fn schedule_child_tick(component: &mut Component) -> Result<(), Error> {
    component.declare("ran", Value::Bool(false), false)?;
    component.register_event_call("child_tick", set_ran);
    component.every(500.0, "child_tick")?;
    Ok(())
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
            script: Some(script_with(schedule_child_tick)),
            name: "TimerChild",
            names: NAMES,
            props: &[],
            defaults: &[],
            events: &[],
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
    let root = component_with(graph.clone(), &["ran"]);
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
    assert_eq!(child.borrow().read("ran"), Ok(Value::Bool(true)));
    assert_eq!(root.borrow().read("ran"), Ok(Value::Null));
}
#[test]
pub(super) fn dispatch_runs_a_timer() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = component_with(graph.clone(), &["ran"]);
    let (_, mut ui) = dispatching(&component, Widget::text(""), |_| Vec::new());
    ui.dispatch(&[UiEvent::window(Event::timer(TimerOwner::new(0), "tick".into())).into()])
        .expect("dispatch");
    assert_eq!(ui.component.borrow().read("ran"), Ok(Value::Bool(true)));
}

#[test]
pub(super) fn owners_are_stable_across_theme_changes() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = component_with(graph.clone(), &[]);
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
        None,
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
    let component = component_with(graph.clone(), &["ran"]);
    component.borrow_mut().every(500.0, "tick").expect("every");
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
        None,
        EventQueue::default(),
    );
    let owner = ui.components[0].owner;
    ui.set_theme(TestTheme::Dark.into());
    assert_eq!(ui.components[0].owner, owner);
    ui.dispatch(&[UiEvent::window(Event::timer(owner, "tick".into())).into()])
        .expect("dispatch");
    assert_eq!(ui.component.borrow().read("ran"), Ok(Value::Bool(true)));
}

#[test]
pub(super) fn a_vanished_if_branch_cancels_its_component_timer() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let script = script_with(shown_false);
    let (component, built, structures, queue) = generated_built(
        timer_structure_view,
        NAMES,
        ThemeIndex::new(0),
        &[],
        Some(script),
        graph,
    )
    .expect("launch succeeds");
    let mut ui: Ui = Ui::assemble(
        component,
        built,
        ThemeIndex::new(0),
        structures,
        None,
        queue,
    );
    reactive.flush();
    ui.component
        .borrow_mut()
        .assign("shown", Value::Bool(true))
        .expect("assign");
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
        .assign("shown", Value::Bool(false))
        .expect("assign");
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
    let script = script_with(list_script);
    let (component, built, structures, queue) = generated_built(
        timer_rows_view,
        NAMES,
        ThemeIndex::new(0),
        &[],
        Some(script),
        graph,
    )
    .expect("launch succeeds");
    let mut ui: Ui = Ui::assemble(
        component,
        built,
        ThemeIndex::new(0),
        structures,
        None,
        queue,
    );
    reactive.flush();
    ui.component
        .borrow_mut()
        .assign(
            "label",
            Value::Array(vec![Value::String("a".into()), Value::String("b".into())].into()),
        )
        .expect("assign");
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
        .assign(
            "label",
            Value::Array(vec![Value::String("a".into())].into()),
        )
        .expect("assign");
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
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let script = Script::Generated {
        init: noop_init,
        dispatch: raise_dispatch,
    };
    let events = [runtime::ComponentEvent {
        name: "clicked",
        call: Rc::new(applied_call),
        params: &[],
        component: Rc::clone(component),
    }];
    let child = runtime::instance(
        build,
        component,
        runtime::Instance {
            theme,
            view: child_view,
            script: Some(script),
            name: "Child",
            names: NAMES,
            props: &[],
            defaults: &[],
            events: &events,
            slots: &[],
        },
    )?;
    let text = Widget::text("");
    let id = text.id();
    Ok(Built {
        widget: Widget::view(Direction::Column, vec![child.widget, text]),
        bindings: vec![Binding::new(
            component,
            id,
            BindingTarget::Text(text!("label")),
        )],
        handlers: child.handlers,
        props: Vec::new(),
    })
}
