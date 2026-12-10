use super::*;
#[test]
pub(super) fn a_theme_change_rereads_the_theme_from_the_script() {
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
    let defs = vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: theme_view,
        setup: |_| {},
    }];
    let caller = Rc::clone(&component);
    let mut runtime = Runtime::new(defs, reactive, component, commands, state, Vec::new(), None);

    runtime
        .create(WindowKey(0), ColorScheme::Dark)
        .expect("window");
    runtime.frame(Vec::new()).expect("frame");
    assert_eq!(
        SEEN.with(|seen| seen.borrow().last().cloned()),
        Some("dark".to_owned())
    );

    caller
        .borrow_mut()
        .call("setTheme", &[Value::String("light".into())])
        .expect("theme command");
    runtime.dispatch(WindowKey(0), &[]).expect("dispatch");
    runtime.frame(Vec::new()).expect("frame");
    assert_eq!(
        SEEN.with(|seen| seen.borrow().last().cloned()),
        Some("light".to_owned())
    );
    assert_eq!(
        runtime.uis[&WindowKey(0)].tree.borrow().theme(),
        TestTheme::Light.into()
    );
}

#[test]
pub(super) fn an_unknown_theme_keeps_the_shown_theme_and_the_next_window() {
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
    let defs = vec![
        WindowDef {
            name: "Only",
            config: WindowConfig::default(),
            view: theme_view,
            setup: |_| {},
        },
        WindowDef {
            name: "Next",
            config: WindowConfig::default(),
            view: theme_view,
            setup: |_| {},
        },
    ];
    let caller = Rc::clone(&component);
    let mut runtime = Runtime::new(defs, reactive, component, commands, state, Vec::new(), None);

    runtime
        .create(WindowKey(0), ColorScheme::Dark)
        .expect("first window");
    runtime.frame(Vec::new()).expect("frame");
    assert_eq!(
        SEEN.with(|seen| seen.borrow().last().cloned()),
        Some("dark".to_owned())
    );

    assert_eq!(
        caller
            .borrow_mut()
            .call("setTheme", &[Value::String("bogus".into())]),
        Err(crate::Error::UnknownTheme("bogus".to_owned()))
    );
    runtime.frame(Vec::new()).expect("frame");
    assert_eq!(
        SEEN.with(|seen| seen.borrow().last().cloned()),
        Some("dark".to_owned())
    );
    assert_eq!(
        runtime.uis[&WindowKey(0)].tree.borrow().theme(),
        TestTheme::Dark.into()
    );

    runtime
        .create(WindowKey(1), ColorScheme::Dark)
        .expect("next window");
    assert_eq!(
        runtime.uis[&WindowKey(0)].tree.borrow().theme(),
        TestTheme::Dark.into()
    );
}

thread_local! {
    pub(super) static LAST_ID: RefCell<Option<WidgetId>> = const { RefCell::new(None) };
}

pub(super) fn seeded_view(
    _theme: Option<TestTheme>,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let widget = Widget::text("");
    let id = widget.id();
    LAST_ID.with(|slot| *slot.borrow_mut() = Some(id));
    Ok(Built {
        widget,
        bindings: vec![Binding::new(
            component,
            id,
            BindingTarget::Text(Rc::new(name)),
        )],
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

#[test]
fn a_theme_parses_from_its_name() {
    assert_eq!(TestTheme::parse("dark"), Some(TestTheme::Dark));
    assert_eq!(TestTheme::parse("sepia"), None);
}

#[test]
fn system_theme_follows_the_color_scheme() {
    assert_eq!(scheme_theme(None, ColorScheme::Light), "light");
    assert_eq!(scheme_theme(None, ColorScheme::Dark), "dark");
}
