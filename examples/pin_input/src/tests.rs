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
        StateId::source("pin_input", "editor"),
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

fn paste(text: &str) -> RawUiEvent {
    RawUiEvent::window(RawEvent::paste(text.to_owned()))
}

#[test]
fn typing_and_pasting_fill_the_six_cells() {
    let ctx = rig();
    __brul_attach_pin_editor_apply(&ctx, &[Dyn::text("12")]).expect("apply");
    let editor = || ctx.get_state::<PinEditor>().expect("pin editor");

    assert_eq!(
        editor().borrow().display(),
        "\u{2022}\u{2022}\u{b7}\u{b7}\u{b7}\u{b7}"
    );
    assert_eq!(editor().borrow().caret(), 2);

    __brul_attach_pin_editor_raw_event(&ctx, &key("3")).expect("raw event");
    assert_eq!(editor().borrow().text(), "123");
    assert_eq!(editor().borrow().caret(), 3);

    __brul_attach_pin_editor_raw_event(&ctx, &paste("45-67 89")).expect("raw event");
    assert_eq!(editor().borrow().text(), "456789");
    assert_eq!(
        editor().borrow().display(),
        "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}"
    );

    __brul_attach_pin_editor_raw_event(&ctx, &key("7")).expect("raw event");
    assert_eq!(editor().borrow().text(), "456789");

    __brul_attach_pin_editor_raw_event(&ctx, &key("Backspace")).expect("raw event");
    assert_eq!(editor().borrow().text(), "45678");
    assert_eq!(editor().borrow().caret(), 5);
}
