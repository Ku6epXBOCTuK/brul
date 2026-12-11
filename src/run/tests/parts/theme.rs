use super::*;

#[test]
pub(super) fn a_theme_switch_rereads_the_active_view() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component = generated_component(NAMES, None, &[], graph).expect("component");
    let commands = Rc::new(RefCell::new(Vec::new()));
    let channel = ThemeChannel::new(TestTheme::Dark);
    component.borrow_mut().set_host(CommandHost {
        commands: Rc::clone(&commands),
        app: None,
        windows: Rc::new(HashMap::new()),
    });
    let defs = vec![WindowDef {
        name: "Only",
        config: WindowConfig::default(),
        view: theme_view,
        setup: |_| {},
    }];
    let mut runtime = Runtime::new(
        defs,
        reactive,
        component,
        commands,
        channel,
        Vec::new(),
        None,
    );

    runtime.create(WindowKey(0)).expect("window");
    runtime.frame(Vec::new()).expect("frame");
    assert_eq!(
        VIEW_THEMES.with(|seen| seen.borrow().last().copied()),
        Some(TestTheme::Dark.into())
    );

    runtime.theme.set(TestTheme::Light);
    runtime.frame(Vec::new()).expect("frame");
    assert_eq!(
        VIEW_THEMES.with(|seen| seen.borrow().last().copied()),
        Some(TestTheme::Light.into())
    );
    assert_eq!(
        runtime.uis[&WindowKey(0)].tree.borrow().theme(),
        TestTheme::Light.into()
    );
}

thread_local! {
    pub(super) static LAST_ID: RefCell<Option<WidgetId>> = const { RefCell::new(None) };
}

pub(super) fn seeded_view(
    _theme: ThemeIndex,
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
fn an_app_theme_indexes_its_style_table() {
    assert_eq!(ThemeIndex::from(TestTheme::Light), ThemeIndex::new(0));
    assert_eq!(ThemeIndex::from(TestTheme::Dark), ThemeIndex::new(1));
}
