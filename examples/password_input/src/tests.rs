use std::cell::RefCell;
use std::rc::Rc;

use brul::gui::{CanvasSpec, KeyModifiers, KeyPress, Widget, WidgetTree};
use brul::{
    CapabilityContext, Component, ComponentHandle, Dyn, EventTarget, RawEvent, RawUiEvent,
    Services, SharedStates, StateId, States,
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
        StateId::source("password_input", "editor"),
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
fn typing_updates_the_raw_value_and_the_mask() {
    let ctx = rig();
    __brul_attach_password_editor_apply(&ctx, &[Dyn::text("abc")]).expect("apply");
    let editor = || ctx.get_state::<PasswordEditor>().expect("password editor");

    assert_eq!(editor().borrow().text(), "abc");
    assert_eq!(editor().borrow().display(), "***");

    __brul_attach_password_editor_raw_event(&ctx, &key("!")).expect("raw event");

    assert_eq!(editor().borrow().text(), "abc!");
    assert_eq!(editor().borrow().caret(), 4);
    assert_eq!(editor().borrow().display(), "****");
}
