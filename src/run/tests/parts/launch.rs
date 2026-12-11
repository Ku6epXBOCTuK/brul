use super::*;
use brul_gui::Direction;
use brul_runtime::RowInfo;
#[test]
pub(super) fn generated_launch_declares_seeds() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let seeds = [("name", Value::String("from seed".into()))];
    let (id, ui) = assembled(ThemeIndex::new(0), &seeds, None, graph);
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
    let (id, ui) = assembled(ThemeIndex::new(0), &[], Some(script), graph);
    reactive.flush();
    assert!(!ui.tree.borrow_mut().set_text(id, "from script".to_owned()));
}

#[test]
pub(super) fn a_window_is_built_once_and_reused() {
    let mut runtime = runtime(ThemeIndex::new(0));
    let first = runtime.create(WindowKey(1)).expect("second window");
    let again = runtime.create(WindowKey(1)).expect("second window again");

    assert!(Rc::ptr_eq(&first.tree, &again.tree));
    assert_eq!(first.config.settings.title, again.config.settings.title);
}

#[test]
pub(super) fn an_unknown_key_is_an_error() {
    let mut runtime = runtime(ThemeIndex::new(0));
    let error = match runtime.create(WindowKey(7)) {
        Ok(_) => panic!("unknown window was created"),
        Err(error) => error,
    };
    assert!(
        matches!(error, crate::RunError::UnknownWindow(WindowKey(7))),
        "{error}"
    );
}

#[test]
pub(super) fn a_theme_switch_reaches_every_open_window() {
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
    let mut runtime = Runtime::new(
        defs(),
        reactive,
        component,
        commands,
        channel,
        Vec::new(),
        None,
    );
    runtime.create(WindowKey(0)).expect("first window");
    runtime.create(WindowKey(1)).expect("second window");

    runtime.theme.set(TestTheme::Light);
    runtime.frame(Vec::new()).expect("frame");
    for ui in runtime.uis.values() {
        assert_eq!(ui.theme(), TestTheme::Light.into());
    }
}

pub(super) const WIDGET_STATE: StateId = StateId::source("test", "widget");

thread_local! {
    pub(super) static VIEW_THEMES: RefCell<Vec<ThemeIndex>> = const { RefCell::new(Vec::new()) };
    pub(super) static WIDGET_CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn theme_view(
    theme: ThemeIndex,
    build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    VIEW_THEMES.with(|seen| seen.borrow_mut().push(theme));
    let holder = Widget::view(Direction::Column, Vec::new());
    brul::register_structure(build, component, holder.id(), false, name, rebuild_theme);
    Ok(Built {
        widget: holder,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn rebuild_theme(
    theme: ThemeIndex,
    _build: &mut Build,
    _component: &ComponentHandle,
    _old_rows: &[RowInfo],
) -> Result<(Built, Vec<RowInfo>), ViewError> {
    VIEW_THEMES.with(|seen| seen.borrow_mut().push(theme));
    Ok((
        Built {
            widget: Widget::text(""),
            bindings: Vec::new(),
            handlers: Vec::new(),
            props: Vec::new(),
        },
        Vec::new(),
    ))
}
