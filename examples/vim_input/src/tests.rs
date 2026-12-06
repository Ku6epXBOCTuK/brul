use std::cell::RefCell;
use std::rc::Rc;

use brul::gui::{CanvasSpec, KeyModifiers, KeyPress, Widget, WidgetTree};
use brul::{
    CapabilityContext, Component, ComponentHandle, EventTarget, RawEvent, RawUiEvent, Services,
    SharedStates, StateId, States,
};

use super::*;

fn rig() -> CapabilityContext {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let widget = Widget::canvas(CanvasSpec::new()).focusable(true);
    let id = widget.id();
    let tree = Rc::new(RefCell::new(WidgetTree::new(widget)));
    let states: SharedStates = Rc::new(RefCell::new(States::default()));
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let ctx = CapabilityContext::new(
        Services {
            states,
            ..Services::default()
        },
        Rc::clone(&tree),
        EventTarget::Widget(id),
        StateId::source("vim_input", "editor"),
        component,
        None,
        brul::EventQueue::default(),
    );
    tree.borrow_mut().set_focused(Some(id));
    ctx
}

fn key(code: &str) -> RawUiEvent {
    RawUiEvent::window(RawEvent::key(KeyPress::from(code), KeyModifiers::default()))
}

#[test]
fn vim_switches_modes_and_keeps_normal_keys_out() {
    let ctx = rig();
    __brul_attach_vim_editor_apply(&ctx, &[brul::Dyn::text("ab")]).expect("apply");
    let editor = || ctx.get_state::<VimEditor>().expect("vim editor");

    __brul_attach_vim_editor_raw_event(&ctx, &key("x")).expect("raw event");
    assert_eq!(editor().borrow().text(), "ab");
    assert!(!editor().borrow().insert());

    __brul_attach_vim_editor_raw_event(&ctx, &key("i")).expect("raw event");
    assert!(editor().borrow().insert());
    __brul_attach_vim_editor_raw_event(&ctx, &key("x")).expect("raw event");
    assert_eq!(editor().borrow().text(), "abx");

    __brul_attach_vim_editor_raw_event(&ctx, &key("Escape")).expect("raw event");
    assert!(!editor().borrow().insert());
    __brul_attach_vim_editor_raw_event(&ctx, &key("y")).expect("raw event");
    assert_eq!(editor().borrow().text(), "abx");
}
