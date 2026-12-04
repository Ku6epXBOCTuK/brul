use brul::gui::{KeyCode, NamedKey, WidgetId};
use brul::{CapabilityContext, Dispatch, Event, RawEvent, RawUiEvent, UiEvent, Value, ViewError};

mod generated;

pub struct Keys;

#[brul::attach(name = "custom_keys", raw_events(Key), raw_event = keys_raw)]
pub fn custom_keys(_ctx: &CapabilityContext) -> Result<Keys, ViewError> {
    Ok(Keys)
}

fn next_focus(
    focusables: &[WidgetId],
    current: Option<WidgetId>,
    backwards: bool,
) -> Option<WidgetId> {
    if focusables.is_empty() {
        return None;
    }
    let step = if backwards { focusables.len() - 1 } else { 1 };
    match current.and_then(|id| focusables.iter().position(|candidate| *candidate == id)) {
        Some(index) => Some(focusables[(index + step) % focusables.len()]),
        None if backwards => focusables.last().copied(),
        None => focusables.first().copied(),
    }
}

fn keys_raw(_state: &mut Keys, build: &CapabilityContext, event: &RawUiEvent) -> Dispatch {
    if build.handled() {
        return Dispatch::CONTINUE;
    }
    let (key, modifiers) = match &event.event {
        RawEvent::Key { key, modifiers } => (key, *modifiers),
        _ => return Dispatch::CONTINUE,
    };

    if key.code == KeyCode::Named(NamedKey::Tab) {
        build.enter_modal_scope();
        let focusables = build.focusables();
        let current = build.focused();
        let Some(next) = next_focus(&focusables, current, modifiers.shift) else {
            return Dispatch::stop();
        };
        if Some(next) == current {
            return Dispatch::stop();
        }
        if let Some(id) = current {
            build.emit_event(UiEvent::widget(id, Event::blur()));
        }
        build.emit_event(UiEvent::widget(next, Event::focus()));
        build.focus(Some(next));
        return Dispatch::stop();
    }

    if key.code == KeyCode::Named(NamedKey::Escape) {
        if let Some(current) = build.focused() {
            build.emit_event(UiEvent::widget(current, Event::blur()));
        }
        build.focus(None);
        build.emit_event(UiEvent::at(
            event.target,
            Event::key(key.clone(), modifiers),
        ));
        build.emit("escape", Vec::new());
        return Dispatch::stop();
    }

    Dispatch::CONTINUE
}

fn main() -> brul::ExampleExit {
    brul::Example::new(
        generated::windows(),
        generated::script(),
        generated::names(),
    )
    .seeds(&[
        ("secret", Value::String(String::new().into())),
        ("mode", Value::String("mask".into())),
        ("caret", Value::String(String::new().into())),
        ("status", Value::String("mask".into())),
    ])
    .run()
}
