use std::hash::{DefaultHasher, Hash, Hasher};

use crate::{
    CapabilityContext, Dispatch, Event, RawEvent, RawUiEvent, UiEvent, ViewError,
    gui::{
        CaretArea, EditBuffer, EventTarget, ImeApplyOutcome, InputGeometry, KeyCode, KeyModifiers,
        KeyPress, LineBreakMode, NamedKey, TextError, TextLayout, TextStyle, WidgetId, apply_ime,
        normalize_paste,
    },
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InputView {
    #[default]
    Plain,
    Password(char),
    Reverse,
    Digest,
    Pin(usize),
}

impl InputView {
    pub fn parse(value: &str) -> Result<Self, ViewError> {
        match value {
            "plain" => Ok(Self::Plain),
            "mask" | "password" => Ok(Self::Password('\u{2022}')),
            "reverse" => Ok(Self::Reverse),
            "digest" => Ok(Self::Digest),
            "pin" => Ok(Self::Pin(6)),
            other => Err(ViewError::UnknownValue {
                target: "input view",
                value: other.to_owned(),
            }),
        }
    }

    pub fn display(self, raw: &str) -> String {
        match self {
            Self::Plain => raw.to_owned(),
            Self::Password(mask) => raw.chars().map(|_| mask).collect(),
            Self::Reverse => raw.chars().rev().collect(),
            Self::Digest => {
                let mut hasher = DefaultHasher::new();
                raw.hash(&mut hasher);
                format!("{:016x}", hasher.finish())
            }
            Self::Pin(cells) => raw
                .chars()
                .take(cells)
                .map(|_| '\u{2022}')
                .chain(std::iter::repeat_n(
                    '\u{00b7}',
                    cells.saturating_sub(raw.chars().count()),
                ))
                .collect(),
        }
    }

    pub fn display_caret(self, raw: &str, caret: usize) -> usize {
        let display = self.display(raw);
        let index = char_at_byte(raw, clamp(raw, caret));
        let target = match self {
            Self::Plain | Self::Password(_) => index,
            Self::Reverse => display.chars().count().saturating_sub(index),
            Self::Digest | Self::Pin(_) => display.chars().count(),
        };
        byte_at_char(&display, target)
    }

    pub fn raw_caret(self, raw: &str, display_byte: usize) -> usize {
        let display = self.display(raw);
        let index = char_at_byte(&display, clamp(&display, display_byte));
        let target = match self {
            Self::Plain | Self::Password(_) => index,
            Self::Reverse => display.chars().count().saturating_sub(index),
            Self::Digest => raw.chars().count(),
            Self::Pin(cells) => index.min(cells).min(raw.chars().count()),
        };
        byte_at_char(raw, target)
    }
}

fn clamp(text: &str, mut byte: usize) -> usize {
    byte = byte.min(text.len());
    while byte > 0 && !text.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
}

fn char_at_byte(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].chars().count()
}

fn byte_at_char(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(byte, _)| byte)
}

pub struct InputState {
    buffer: EditBuffer,
    geometry: InputGeometry,
    style: TextStyle,
    view: InputView,
    wrap: bool,
    seeded: bool,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            buffer: EditBuffer::from_text(""),
            geometry: InputGeometry::new(TextStyle::default(), 1.0),
            style: TextStyle::default(),
            view: InputView::Plain,
            wrap: false,
            seeded: false,
        }
    }
}

impl InputState {
    pub fn with_view(mut self, view: InputView) -> Self {
        self.view = view;
        self
    }

    pub fn with_scale(mut self, scale: f32) -> Self {
        self.geometry = InputGeometry::new(self.style.clone(), scale);
        self
    }

    pub fn with_max_width(mut self, max_width: Option<f32>) -> Self {
        self.geometry = self.geometry.with_max_width(max_width);
        self
    }

    pub fn view(&self) -> InputView {
        self.view
    }

    pub fn style(&self) -> &TextStyle {
        &self.style
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    pub fn caret(&self) -> usize {
        self.buffer.caret()
    }

    pub fn anchor(&self) -> usize {
        self.buffer.anchor()
    }

    pub fn preedit(&self) -> &str {
        self.buffer.preedit()
    }

    pub fn display(&self) -> String {
        self.view.display(self.buffer.text())
    }

    pub fn display_caret(&self) -> usize {
        self.view
            .display_caret(self.buffer.text(), self.buffer.caret())
    }

    pub fn display_anchor(&self) -> usize {
        self.view
            .display_caret(self.buffer.text(), self.buffer.anchor())
    }

    pub fn layout(&mut self, text: &str) -> Result<TextLayout, TextError> {
        self.geometry.layout(text)
    }

    pub fn set_value(&mut self, value: &str) {
        if self.buffer.text() == value {
            self.buffer.set_caret(clamp(value, self.buffer.caret()));
            return;
        }
        self.buffer = EditBuffer::from_text(value);
        let end = value.len();
        self.buffer.set_selection(end, end);
    }

    pub fn seed(&mut self, build: &CapabilityContext) -> Option<WidgetId> {
        let id = build.focused()?;
        if !self.seeded
            && let Some(element) = build.element_for(id)
        {
            if let Some(text) = element.input_text() {
                self.buffer = EditBuffer::from_text(text);
            }
            self.wrap = element.wrap();
            self.seeded = true;
        }
        Some(id)
    }

    pub fn set_pointer_caret(&mut self, x: i32, y: i32) -> bool {
        let raw = self.buffer.text().to_owned();
        let display = self.display();
        let Ok(layout) = self.geometry.layout(&display) else {
            return false;
        };
        let display_byte = byte_at_char(&display, layout.caret_at(x, y));
        let caret = self.view.raw_caret(&raw, display_byte);
        self.buffer.set_caret(caret);
        self.buffer.set_anchor(caret);
        true
    }

    pub fn ime_area(&mut self, build: &CapabilityContext) -> Option<CaretArea> {
        let display = self.display();
        let layout = self.geometry.layout(&display).ok()?;
        let local = layout.caret_area(self.display_caret());
        let (origin_x, origin_y) = build.element().content_origin()?;
        Some(CaretArea {
            x: local.x.saturating_add(origin_x),
            y: local.y.saturating_add(origin_y),
            ..local
        })
    }

    pub fn mirror(&self, build: &CapabilityContext) {
        let Some(id) = build.focused() else {
            return;
        };
        let Some(element) = build.element_for(id) else {
            return;
        };
        element.set_input(self.buffer.text());
        element.set_selection(self.buffer.anchor(), self.buffer.caret());
        element.set_input_preedit(self.buffer.preedit());
        element.invalidate();
    }

    pub fn raw(&mut self, _build: &CapabilityContext, event: &RawUiEvent) -> InputChange {
        match &event.event {
            RawEvent::Key { key, modifiers } => self.key(key, *modifiers),
            RawEvent::KeyNoop { .. } => InputChange::None,
            RawEvent::Paste { text } => {
                if text.is_empty() {
                    return InputChange::None;
                }
                let text = normalize_paste(text, line_breaks(self.wrap));
                if text.is_empty() {
                    return InputChange::None;
                }
                self.buffer.insert_replacing_selection(&text);
                InputChange::Text
            }
            RawEvent::Ime { kind } => {
                match apply_ime(&mut self.buffer, kind, line_breaks(self.wrap)) {
                    ImeApplyOutcome::TextChanged { .. } => InputChange::Text,
                    ImeApplyOutcome::PreeditChanged | ImeApplyOutcome::PreeditCleared => {
                        InputChange::Preedit
                    }
                    ImeApplyOutcome::Ignored => InputChange::None,
                }
            }
            _ => InputChange::None,
        }
    }

    fn key(&mut self, key: &KeyPress, modifiers: KeyModifiers) -> InputChange {
        let lines = self.lines();
        let action = classify(&key.code, modifiers, &self.buffer, &lines, self.wrap);
        match action {
            Action::Insert(text) => {
                self.buffer.insert_replacing_selection(&text);
                InputChange::Text
            }
            Action::DeleteBackward | Action::DeleteForward => {
                let backward = matches!(action, Action::DeleteBackward);
                let (_, removed) = self.buffer.replace_selection();
                let byte = self.buffer.caret();
                let before = backward && byte > 0;
                let after = !backward && byte < self.buffer.text().len();
                if removed || before || after {
                    if !removed {
                        if before {
                            self.buffer.delete_surrounding(1, 0);
                        } else {
                            self.buffer.delete_surrounding(0, 1);
                        }
                    }
                    InputChange::Text
                } else {
                    InputChange::KeyNoop {
                        key: key.clone(),
                        modifiers,
                    }
                }
            }
            Action::Move { byte, extend } => {
                self.buffer.set_caret(byte);
                if !extend {
                    self.buffer.set_anchor(byte);
                }
                InputChange::Caret
            }
            Action::SelectAll => {
                let end = self.buffer.text().len();
                self.buffer.set_selection(0, end);
                InputChange::Caret
            }
            Action::Copy => InputChange::Copy(self.buffer.selected_text().map(str::to_owned)),
            Action::Cut => {
                let Some(text) = self.buffer.selected_text().map(str::to_owned) else {
                    return InputChange::None;
                };
                self.buffer.replace_selection();
                InputChange::Cut(text)
            }
            Action::Paste => InputChange::Paste,
            Action::Submit => InputChange::Submit,
            Action::Pass => InputChange::None,
        }
    }

    fn lines(&mut self) -> Lines {
        let text = self.buffer.text().to_owned();
        let byte = self.buffer.caret();
        let Some(layout) = self.geometry.layout(&text).ok() else {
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
}

#[derive(Debug)]
pub enum InputChange {
    None,
    Text,
    Caret,
    Preedit,
    Copy(Option<String>),
    Cut(String),
    Paste,
    Submit,
    KeyNoop {
        key: KeyPress,
        modifiers: KeyModifiers,
    },
}

pub type PlainEditor = InputState;

#[brul::attach(
    name = "editor",
    raw_events(Key, Ime, Paste),
    raw_event = editor_raw
)]
pub fn editor(build: &CapabilityContext) -> Result<InputState, ViewError> {
    let mut state = InputState::default().with_scale(build.scale());
    state.seed(build);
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

fn editor_raw(state: &mut InputState, build: &CapabilityContext, event: &RawUiEvent) -> Dispatch {
    if build.handled() {
        return Dispatch::CONTINUE;
    }
    if state.seed(build).is_none() {
        return Dispatch::CONTINUE;
    }
    let change = state.raw(build, event);
    match change {
        InputChange::None => Dispatch::CONTINUE,
        InputChange::Text | InputChange::Caret | InputChange::Preedit => {
            state.mirror(build);
            if matches!(change, InputChange::Text) {
                emit_input(build, event.target, state.text(), state.caret());
            }
            Dispatch::handled()
        }
        InputChange::Copy(Some(text)) => {
            build.emit_event(UiEvent::at(event.target, Event::copy(text)));
            Dispatch::handled()
        }
        InputChange::Copy(None) => Dispatch::handled(),
        InputChange::Cut(text) => {
            state.mirror(build);
            emit_input(build, event.target, state.text(), state.caret());
            build.emit_event(UiEvent::at(event.target, Event::copy(text)));
            Dispatch::handled()
        }
        InputChange::Paste => {
            build.emit_raw_event(RawUiEvent::at(event.target, RawEvent::paste(String::new())));
            Dispatch::handled()
        }
        InputChange::Submit => {
            build.emit_event(UiEvent::at(event.target, Event::submit()));
            Dispatch::handled()
        }
        InputChange::KeyNoop { key, modifiers } => {
            build.emit_raw_event(RawUiEvent::at(
                event.target,
                RawEvent::key_noop(key, modifiers),
            ));
            Dispatch::handled()
        }
    }
}

fn line_breaks(wrap: bool) -> LineBreakMode {
    if wrap {
        LineBreakMode::Keep
    } else {
        LineBreakMode::Strip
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

fn emit_input(build: &CapabilityContext, target: EventTarget, text: &str, caret: usize) {
    build.emit_event(UiEvent::at(target, Event::input(text.to_owned(), caret)));
}
