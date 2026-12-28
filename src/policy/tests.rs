use std::cell::RefCell;
use std::rc::Rc;

use crate::policy::{
    __BRUL_ATTACH_CANVAS_EDITOR, __BRUL_ATTACH_KEYBOARD, __BRUL_ATTACH_POINTER,
    __BRUL_ATTACH_SCROLL, __brul_attach_canvas_editor_apply, __brul_attach_canvas_editor_cleanup,
    __brul_attach_canvas_editor_raw_event, __brul_attach_keyboard_apply,
    __brul_attach_keyboard_cleanup, __brul_attach_keyboard_raw_event, __brul_attach_pointer_apply,
    __brul_attach_pointer_cleanup, __brul_attach_pointer_raw_event, __brul_attach_scroll_apply,
    __brul_attach_scroll_cleanup, __brul_attach_scroll_raw_event,
};
use crate::ui::AssemblyParts;
use crate::{
    Built, CapabilityContext, Component, ComponentHandle, Dispatch, Event, EventKind, EventQueue,
    EventSet, EventTarget, HookResult, Hooks, RawEvent, RawEventSet, RawKind, RawUiEvent, StateId,
    Ui, UiEvent, ViewError,
    gui::{
        Dimension, KeyModifiers, KeyPress, LayoutStyle, Size, StyleSet, TextEngine, ThemeIndex,
        Widget, WidgetId, WidgetStyle, ZOrder,
    },
};

thread_local! {
    static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn seen() -> Vec<String> {
    SEEN.with(|seen| seen.borrow().clone())
}

fn record_event<A>(_ctx: &CapabilityContext<A>, event: &UiEvent) -> HookResult {
    match &event.event {
        Event::Key { key, .. } => {
            SEEN.with(|seen| seen.borrow_mut().push(format!("key:{}", key.code)))
        }
        Event::Click { .. } => SEEN.with(|seen| seen.borrow_mut().push("click".into())),
        Event::Focus { .. } => SEEN.with(|seen| seen.borrow_mut().push("focus".into())),
        Event::Blur { .. } => SEEN.with(|seen| seen.borrow_mut().push("blur".into())),
        Event::Dismiss { .. } => SEEN.with(|seen| seen.borrow_mut().push("dismiss".into())),
        Event::Input { value, caret } => {
            SEEN.with(|seen| seen.borrow_mut().push(format!("input:{value}@{caret}")))
        }
        Event::Copy { text } => SEEN.with(|seen| seen.borrow_mut().push(format!("copy:{text}"))),
        Event::Submit { .. } => SEEN.with(|seen| seen.borrow_mut().push("submit".into())),
        _ => {}
    }
    Ok(Dispatch::CONTINUE)
}

fn ignore_event<A>(_ctx: &CapabilityContext<A>, _event: &UiEvent) -> HookResult {
    Ok(Dispatch::CONTINUE)
}

fn ignore_raw<A>(_ctx: &CapabilityContext<A>, _event: &RawUiEvent) -> HookResult {
    Ok(Dispatch::CONTINUE)
}

fn noop_apply<A>(_ctx: &CapabilityContext<A>) -> Result<(), ViewError> {
    Ok(())
}

fn noop_cleanup<A>(_ctx: &CapabilityContext<A>) {}

fn mark_handled<A>(_ctx: &CapabilityContext<A>, _event: &RawUiEvent) -> HookResult {
    Ok(Dispatch::handled())
}

fn observer(component: &ComponentHandle) -> Hooks<crate::policy::PolicyStates> {
    Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "observer"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply: noop_apply,
        event: record_event,
        raw_event: ignore_raw,
        cleanup: noop_cleanup,
        events: EventSet::from([
            EventKind::Key,
            EventKind::Click,
            EventKind::Focus,
            EventKind::Blur,
            EventKind::Dismiss,
            EventKind::Input,
            EventKind::Copy,
            EventKind::Submit,
        ]),
        raw_events: RawEventSet::empty(),
    }
}

fn keyboard(component: &ComponentHandle) -> Hooks<crate::policy::PolicyStates> {
    Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "keyboard"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply: __brul_attach_keyboard_apply,
        event: ignore_event,
        raw_event: __brul_attach_keyboard_raw_event,
        cleanup: __brul_attach_keyboard_cleanup,
        events: __BRUL_ATTACH_KEYBOARD.events,
        raw_events: __BRUL_ATTACH_KEYBOARD.raw_events,
    }
}

fn canvas_editor(component: &ComponentHandle) -> Hooks<crate::policy::PolicyStates> {
    Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "canvas_editor"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply: __brul_attach_canvas_editor_apply,
        event: ignore_event,
        raw_event: __brul_attach_canvas_editor_raw_event,
        cleanup: __brul_attach_canvas_editor_cleanup,
        events: __BRUL_ATTACH_CANVAS_EDITOR.events,
        raw_events: __BRUL_ATTACH_CANVAS_EDITOR.raw_events,
    }
}

fn pointer(component: &ComponentHandle) -> Hooks<crate::policy::PolicyStates> {
    Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "pointer"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply: __brul_attach_pointer_apply,
        event: ignore_event,
        raw_event: __brul_attach_pointer_raw_event,
        cleanup: __brul_attach_pointer_cleanup,
        events: __BRUL_ATTACH_POINTER.events,
        raw_events: __BRUL_ATTACH_POINTER.raw_events,
    }
}

fn scroll(component: &ComponentHandle) -> Hooks<crate::policy::PolicyStates> {
    Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "scroll"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply: __brul_attach_scroll_apply,
        event: ignore_event,
        raw_event: __brul_attach_scroll_raw_event,
        cleanup: __brul_attach_scroll_cleanup,
        events: __BRUL_ATTACH_SCROLL.events,
        raw_events: __BRUL_ATTACH_SCROLL.raw_events,
    }
}

fn first_handled(component: &ComponentHandle) -> Hooks<crate::policy::PolicyStates> {
    Hooks {
        target: EventTarget::Window,
        state: StateId::source("test", "first"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply: noop_apply,
        event: ignore_event,
        raw_event: mark_handled,
        cleanup: noop_cleanup,
        events: EventSet::empty(),
        raw_events: RawEventSet::from([RawKind::Key]),
    }
}

fn assemble(
    widget: Widget,
    capabilities: Vec<Hooks<crate::policy::PolicyStates>>,
) -> Ui<crate::policy::PolicyStates> {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let built = Built {
        widget,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    };
    let mut ui: Ui<crate::policy::PolicyStates> = Ui::assemble_with(
        Rc::clone(&component),
        built,
        ThemeIndex::new(0),
        AssemblyParts {
            queue: EventQueue::default(),
            structures: Vec::new(),
            capabilities,
            nested: Vec::new(),
            app: Rc::new(crate::policy::PolicyStates::default()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        },
        Rc::new(RefCell::new(Vec::new())),
        false,
    );
    ui.settle().expect("settle");
    SEEN.with(|seen| seen.borrow_mut().clear());
    ui
}

fn fixed(width: u32, height: u32) -> LayoutStyle {
    LayoutStyle {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
        ..LayoutStyle::default()
    }
}

fn assemble_laid_out(
    widget: Widget,
    capabilities: Vec<Hooks<crate::policy::PolicyStates>>,
    size: Size,
) -> Ui<crate::policy::PolicyStates> {
    let ui = assemble(widget, capabilities);
    ui.tree
        .borrow_mut()
        .layout(&mut TextEngine::new(), size, 1.0)
        .expect("layout");
    SEEN.with(|seen| seen.borrow_mut().clear());
    ui
}

fn raw(id: WidgetId, event: RawEvent) -> RawUiEvent {
    RawUiEvent::widget(id, event)
}

fn key(code: &str) -> RawUiEvent {
    RawUiEvent::window(RawEvent::key(KeyPress::from(code), KeyModifiers::default()))
}

fn key_noop(code: &str) -> RawUiEvent {
    RawUiEvent::window(RawEvent::key_noop(
        KeyPress::from(code),
        KeyModifiers::default(),
    ))
}

fn key_at(id: WidgetId, code: &str, modifiers: KeyModifiers) -> RawUiEvent {
    RawUiEvent::widget(id, RawEvent::key(KeyPress::from(code), modifiers))
}

fn shift() -> KeyModifiers {
    KeyModifiers {
        shift: true,
        ..KeyModifiers::default()
    }
}

#[path = "tests/keyboard.rs"]
mod keyboard;
#[path = "tests/pointer_scroll.rs"]
mod pointer_scroll;
