use crate::{
    CapabilityContext, Dispatch, Event, RawEvent, RawUiEvent, UiEvent, ViewError,
    gui::{
        EditBuffer, EventTarget, ImeApplyOutcome, ImeKind, InputGeometry, KeyCode, KeyModifiers,
        LineBreakMode, NamedKey, TextStyle, WidgetId, apply_ime, normalize_paste,
    },
};

pub struct PlainEditor {
    buffer: EditBuffer,
    geometry: InputGeometry,
    wrap: bool,
    seeded: bool,
}

impl Default for PlainEditor {
    fn default() -> Self {
        Self {
            buffer: EditBuffer::from_text(""),
            geometry: InputGeometry::new(TextStyle::default(), 1.0),
            wrap: false,
            seeded: false,
        }
    }
}

#[brul::attach(
    name = "editor",
    raw_events(Key, Ime, Paste),
    raw_event = editor_raw
)]
pub fn editor(build: &CapabilityContext) -> Result<PlainEditor, ViewError> {
    let mut state = PlainEditor::default();
    seed(&mut state, build);
    Ok(state)
}

enum Action {
    Insert(String),
    DeleteBackward,
    DeleteForward,
    Move { byte: usize, extend: bool },
    SelectAll,
    Copy,
    Cut,
    Paste,
    Submit,
    Pass,
}

struct Lines {
    start: usize,
    end: usize,
    above: Option<usize>,
    below: Option<usize>,
}

fn seed(state: &mut PlainEditor, build: &CapabilityContext) -> Option<WidgetId> {
    let id = build.focused()?;
    if !state.seeded
        && let Some(element) = build.element_for(id)
    {
        if let Some(text) = element.input_text() {
            state.buffer = EditBuffer::from_text(text);
        }
        state.wrap = element.wrap();
        state.seeded = true;
    }
    Some(id)
}

fn editor_raw(state: &mut PlainEditor, build: &CapabilityContext, event: &RawUiEvent) -> Dispatch {
    if build.handled() {
        return Dispatch::CONTINUE;
    }
    let Some(id) = seed(state, build) else {
        return Dispatch::CONTINUE;
    };
    match &event.event {
        RawEvent::Key { key, modifiers } => {
            editor_key(state, build, id, event.target, key, *modifiers)
        }
        RawEvent::KeyNoop { .. } => Dispatch::CONTINUE,
        RawEvent::Paste { text } => editor_paste(state, build, id, event.target, text),
        RawEvent::Ime { kind } => editor_ime(state, build, id, event.target, kind),
        _ => Dispatch::CONTINUE,
    }
}

fn lines(state: &mut PlainEditor) -> Lines {
    let text = state.buffer.text().to_owned();
    let byte = state.buffer.caret();
    let Some(layout) = state.geometry.layout(&text).ok() else {
        return Lines {
            start: 0,
            end: text.len(),
            above: None,
            below: None,
        };
    };
    Lines {
        start: layout.line_start(byte),
        end: layout.line_end(byte),
        above: layout.caret_above(byte),
        below: layout.caret_below(byte),
    }
}

fn editor_key(
    state: &mut PlainEditor,
    build: &CapabilityContext,
    id: WidgetId,
    target: EventTarget,
    key: &crate::gui::KeyPress,
    modifiers: KeyModifiers,
) -> Dispatch {
    let lines = lines(state);
    let action = classify(&key.code, modifiers, &state.buffer, &lines, state.wrap);
    dispatch(state, build, id, target, key, modifiers, action)
}

fn line_breaks(wrap: bool) -> LineBreakMode {
    if wrap {
        LineBreakMode::Keep
    } else {
        LineBreakMode::Strip
    }
}

fn editor_paste(
    state: &mut PlainEditor,
    build: &CapabilityContext,
    id: WidgetId,
    target: EventTarget,
    text: &str,
) -> Dispatch {
    if text.is_empty() {
        return Dispatch::CONTINUE;
    }
    let text = normalize_paste(text, line_breaks(state.wrap));
    if text.is_empty() {
        return Dispatch::CONTINUE;
    }
    state.buffer.insert_replacing_selection(&text);
    mirror(build, id, &state.buffer);
    emit_input(build, target, &state.buffer);
    Dispatch::handled()
}

fn editor_ime(
    state: &mut PlainEditor,
    build: &CapabilityContext,
    id: WidgetId,
    target: EventTarget,
    kind: &ImeKind,
) -> Dispatch {
    let outcome = apply_ime(&mut state.buffer, kind, line_breaks(state.wrap));
    match outcome {
        ImeApplyOutcome::TextChanged { .. } => {
            mirror(build, id, &state.buffer);
            emit_input(build, target, &state.buffer);
            Dispatch::handled()
        }
        ImeApplyOutcome::PreeditChanged | ImeApplyOutcome::PreeditCleared => {
            mirror(build, id, &state.buffer);
            Dispatch::handled()
        }
        ImeApplyOutcome::Ignored => Dispatch::CONTINUE,
    }
}

fn classify(
    code: &KeyCode,
    modifiers: KeyModifiers,
    buffer: &crate::EditBuffer,
    lines: &Lines,
    wrap: bool,
) -> Action {
    let byte = buffer.caret();
    let text = buffer.text();

    if matches!(code, KeyCode::Named(NamedKey::Escape | NamedKey::Tab)) {
        return Action::Pass;
    }
    if modifiers.control {
        return match code {
            KeyCode::Character(text) => match text.as_str() {
                "a" => Action::SelectAll,
                "c" => Action::Copy,
                "x" => Action::Cut,
                "v" => Action::Paste,
                _ => Action::Pass,
            },
            _ => Action::Pass,
        };
    }
    if modifiers.alt || modifiers.meta {
        return Action::Pass;
    }

    match code {
        KeyCode::Named(NamedKey::Enter) => {
            if wrap {
                Action::Insert("\n".into())
            } else {
                Action::Submit
            }
        }
        KeyCode::Named(NamedKey::Backspace) => Action::DeleteBackward,
        KeyCode::Named(NamedKey::Delete) => Action::DeleteForward,
        KeyCode::Named(NamedKey::ArrowLeft) => Action::Move {
            byte: movement_left(text, byte, buffer),
            extend: modifiers.shift,
        },
        KeyCode::Named(NamedKey::ArrowRight) => Action::Move {
            byte: movement_right(text, byte, buffer),
            extend: modifiers.shift,
        },
        KeyCode::Named(NamedKey::Home) => Action::Move {
            byte: lines.start,
            extend: modifiers.shift,
        },
        KeyCode::Named(NamedKey::End) => Action::Move {
            byte: lines.end,
            extend: modifiers.shift,
        },
        KeyCode::Named(NamedKey::ArrowUp) if wrap => {
            lines.above.map_or(Action::Pass, |byte| Action::Move {
                byte,
                extend: modifiers.shift,
            })
        }
        KeyCode::Named(NamedKey::ArrowDown) if wrap => {
            lines.below.map_or(Action::Pass, |byte| Action::Move {
                byte,
                extend: modifiers.shift,
            })
        }
        KeyCode::Character(text)
            if text.chars().count() == 1 && !text.chars().next().is_some_and(char::is_control) =>
        {
            Action::Insert(text.clone())
        }
        _ => Action::Pass,
    }
}

fn movement_left(text: &str, byte: usize, buffer: &crate::EditBuffer) -> usize {
    let selection = buffer.selection();
    if selection.start != selection.end {
        return selection.start;
    }
    let mut at = byte.min(text.len());
    while at > 0 && !text.is_char_boundary(at) {
        at -= 1;
    }
    text[..at]
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index)
}

fn movement_right(text: &str, byte: usize, buffer: &crate::EditBuffer) -> usize {
    let selection = buffer.selection();
    if selection.start != selection.end {
        return selection.end;
    }
    let mut at = byte.min(text.len());
    while at > 0 && !text.is_char_boundary(at) {
        at -= 1;
    }
    text[at..]
        .char_indices()
        .nth(1)
        .map_or(text.len(), |(index, _)| at + index)
}

fn dispatch(
    state: &mut PlainEditor,
    build: &CapabilityContext,
    id: WidgetId,
    target: EventTarget,
    key: &crate::gui::KeyPress,
    modifiers: KeyModifiers,
    action: Action,
) -> Dispatch {
    match action {
        Action::Insert(text) => {
            state.buffer.insert_replacing_selection(&text);
            mirror(build, id, &state.buffer);
            emit_input(build, target, &state.buffer);
            Dispatch::handled()
        }
        Action::DeleteBackward | Action::DeleteForward => {
            let backward = matches!(action, Action::DeleteBackward);
            let (_, removed) = state.buffer.replace_selection();
            let byte = state.buffer.caret();
            let before = backward && byte > 0;
            let after = !backward && byte < state.buffer.text().len();
            if removed || before || after {
                if !removed {
                    if before {
                        state.buffer.delete_surrounding(1, 0);
                    } else {
                        state.buffer.delete_surrounding(0, 1);
                    }
                }
                mirror(build, id, &state.buffer);
                emit_input(build, target, &state.buffer);
            } else {
                build.emit_raw_event(RawUiEvent::at(
                    target,
                    RawEvent::key_noop(key.clone(), modifiers),
                ));
            }
            Dispatch::handled()
        }
        Action::Move { byte, extend } => {
            state.buffer.set_caret(byte);
            if !extend {
                state.buffer.set_anchor(byte);
            }
            mirror(build, id, &state.buffer);
            Dispatch::handled()
        }
        Action::SelectAll => {
            let end = state.buffer.text().len();
            state.buffer.set_selection(0, end);
            mirror(build, id, &state.buffer);
            Dispatch::handled()
        }
        Action::Copy => {
            if let Some(text) = state.buffer.selected_text() {
                build.emit_event(UiEvent::at(target, Event::copy(text.to_owned())));
            }
            Dispatch::handled()
        }
        Action::Cut => {
            let Some(text) = state.buffer.selected_text().map(str::to_owned) else {
                return Dispatch::CONTINUE;
            };
            state.buffer.replace_selection();
            mirror(build, id, &state.buffer);
            emit_input(build, target, &state.buffer);
            build.emit_event(UiEvent::at(target, Event::copy(text)));
            Dispatch::handled()
        }
        Action::Paste => {
            build.emit_raw_event(RawUiEvent::at(target, RawEvent::paste(String::new())));
            Dispatch::handled()
        }
        Action::Submit => {
            build.emit_event(UiEvent::at(target, Event::submit()));
            Dispatch::handled()
        }
        Action::Pass => Dispatch::CONTINUE,
    }
}

fn mirror(build: &CapabilityContext, id: WidgetId, buffer: &crate::EditBuffer) {
    let Some(element) = build.element_for(id) else {
        return;
    };
    element.set_input(buffer.text());
    element.set_selection(buffer.anchor(), buffer.caret());
    element.set_input_preedit(buffer.preedit());
    element.invalidate();
}

fn emit_input(build: &CapabilityContext, target: EventTarget, buffer: &crate::EditBuffer) {
    build.emit_event(UiEvent::at(
        target,
        Event::input(buffer.text().to_owned(), buffer.caret()),
    ));
}
