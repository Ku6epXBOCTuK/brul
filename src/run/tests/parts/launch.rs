use super::*;
#[test]
pub(super) fn generated_launch_declares_seeds() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let seeds = [("name", Value::String("from seed".into()))];
    let (id, ui) = assembled(None, &seeds, None, graph);
    reactive.flush();
    assert!(!ui.tree.borrow_mut().set_text(id, "from seed".to_owned()));
}

#[test]
pub(super) fn generated_launch_runs_the_script() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let script = Script::Generated {
        init: declares_name,
        dispatch: noop,
    };
    let (id, ui) = assembled(None, &[], Some(script), graph);
    reactive.flush();
    assert!(!ui.tree.borrow_mut().set_text(id, "from script".to_owned()));
}

#[test]
pub(super) fn a_window_is_built_once_and_reused() {
    let mut runtime = runtime(None);
    let first = runtime
        .create(WindowKey(1), ColorScheme::Dark)
        .expect("second window");
    let again = runtime
        .create(WindowKey(1), ColorScheme::Light)
        .expect("second window again");

    assert!(Rc::ptr_eq(&first.tree, &again.tree));
    assert_eq!(first.config.settings.title, again.config.settings.title);
}

#[test]
pub(super) fn an_unknown_key_is_an_error() {
    let mut runtime = runtime(None);
    let error = match runtime.create(WindowKey(7), ColorScheme::Dark) {
        Ok(_) => panic!("unknown window was created"),
        Err(error) => error,
    };
    assert!(
        matches!(error, crate::RunError::UnknownWindow(WindowKey(7))),
        "{error}"
    );
}

#[test]
pub(super) fn a_theme_request_reaches_every_open_window() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = generated_component(NAMES, None, &[], graph).expect("component");
    let commands = Rc::new(RefCell::new(Vec::new()));
    let state = ThemeChannel::new(None);
    component.borrow_mut().set_host(CommandHost {
        commands: Rc::clone(&commands),
        app: None,
        windows: Rc::new(HashMap::new()),
        theme: state.clone(),
    });
    let mut runtime = Runtime::new(
        defs(),
        reactive,
        component,
        commands,
        state,
        Vec::new(),
        None,
    );
    runtime
        .create(WindowKey(0), ColorScheme::Dark)
        .expect("first window");
    runtime
        .create(WindowKey(1), ColorScheme::Dark)
        .expect("second window");

    runtime
        .component
        .borrow_mut()
        .call("setTheme", &[Value::String("light".into())])
        .expect("theme request");
    assert!(
        runtime
            .dispatch(WindowKey(0), &[])
            .expect("dispatch")
            .is_empty()
    );
    for ui in runtime.uis.values() {
        assert_eq!(ui.theme(), Some(TestTheme::Light));
    }
}

pub(super) const WIDGET_STATE: StateId = StateId::source("test", "widget");

thread_local! {
    pub(super) static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub(super) static VIEW_THEMES: RefCell<Vec<Option<&'static str>>> = const { RefCell::new(Vec::new()) };
    pub(super) static WIDGET_CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn theme_text(component: &mut crate::Component) -> Result<String, crate::Error> {
    let theme = component.call("theme", &[])?;
    let name = match &theme {
        Value::String(name) => name.to_string(),
        _ => "none".to_owned(),
    };
    SEEN.with(|seen| seen.borrow_mut().push(name.clone()));
    Ok(name)
}

pub(super) fn theme_view(
    theme: Option<TestTheme>,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    VIEW_THEMES.with(|seen| seen.borrow_mut().push(theme.map(TestTheme::name)));
    let widget = Widget::text("");
    let id = widget.id();
    Ok(Built {
        widget,
        bindings: vec![Binding::new(
            component,
            id,
            BindingTarget::Text(Rc::new(theme_text)),
        )],
        handlers: Vec::new(),
        props: Vec::new(),
    })
}
