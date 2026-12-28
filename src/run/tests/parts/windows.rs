use super::*;
use crate::FrameworkCommand;

#[test]
fn closing_a_window_drops_its_ui() {
    let mut runtime = runtime(ThemeIndex::new(0));
    runtime.create(WindowKey(0), None).expect("first window");
    runtime.close(WindowKey(0));
    assert!(runtime.uis.is_empty());
}

fn key_view(
    component: &ComponentHandle,
    call: impl crate::EventCall + 'static,
) -> Result<Built, ViewError> {
    let widget = Widget::text("");
    Ok(Built {
        widget,
        bindings: Vec::new(),
        handlers: vec![Handler::new(component, None, EventKind::Key, call)],
        props: Vec::new(),
    })
}

fn picker_view(
    _theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    key_view(component, key_exit)
}

fn settings_view(
    _theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    key_view(component, key_exit)
}

fn key_exit(component: &mut Component) -> Result<(), CoreError> {
    component.call(FrameworkCommand::Exit)
}

#[test]
fn a_key_closes_only_the_window_that_received_it() {
    let mut runtime = runtime_with(vec![
        WindowDef {
            name: "Picker",
            config: WindowConfig::default(),
            content: WindowContent::tree(picker_view, |_| {}),
        },
        WindowDef {
            name: "Settings",
            config: WindowConfig::default(),
            content: WindowContent::tree(settings_view, |_| {}),
        },
    ]);
    runtime.create(WindowKey(0), None).expect("picker");
    runtime.create(WindowKey(1), None).expect("settings");

    let commands = runtime
        .dispatch(
            WindowKey(1),
            &[DispatchEvent::Semantic(brul_gui::UiEvent::window(
                Event::key(
                    brul_gui::KeyPress::from("Escape"),
                    brul_gui::KeyModifiers::default(),
                ),
            ))],
        )
        .expect("dispatch");

    assert_eq!(commands, vec![WindowCommand::Close]);
    assert!(runtime.uis.contains_key(&WindowKey(0)));
}
