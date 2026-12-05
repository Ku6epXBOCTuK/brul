use std::rc::Rc;

use brul::gui::{KeyCode, NamedKey, RawEvent, RawUiEvent};
use brul::kit::{InputState, TextCanvasPainter, emit_input};
use brul::{CapabilityContext, Dispatch, PainterGuard, ViewError};

const CELLS: usize = 6;

pub struct PinEditor {
    input: InputState,
    guard: PainterGuard,
}

impl PinEditor {
    pub fn new(build: &CapabilityContext, value: &str) -> Result<Self, ViewError> {
        let mut input = InputState::default().with_scale(build.scale());
        input.set_value(&digits(value));
        let guard = install_painter(build, &input);
        Ok(Self { input, guard })
    }

    pub fn update(&mut self, build: &CapabilityContext, value: &str) {
        self.input.set_value(&digits(value));
        self.repaint(build);
    }

    pub fn text(&self) -> &str {
        self.input.text()
    }

    pub fn display(&self) -> String {
        shown(self.text())
    }

    pub fn caret(&self) -> usize {
        self.text().chars().count()
    }

    pub fn raw(&mut self, build: &CapabilityContext, event: &RawUiEvent) -> Dispatch {
        if build.handled() || build.focused() != Some(build.element().id()) {
            return Dispatch::CONTINUE;
        }
        let mut next = self.text().to_owned();
        match &event.event {
            RawEvent::Key { key, .. } => match &key.code {
                KeyCode::Character(text)
                    if text.chars().count() == 1 && text.chars().all(|c| c.is_ascii_digit()) =>
                {
                    if next.chars().count() >= CELLS {
                        return Dispatch::handled();
                    }
                    next.push_str(text);
                }
                KeyCode::Named(NamedKey::Backspace) => {
                    next.pop();
                }
                KeyCode::Named(NamedKey::Escape) | KeyCode::Named(NamedKey::Tab) => {
                    return Dispatch::CONTINUE;
                }
                _ => return Dispatch::handled(),
            },
            RawEvent::Paste { text } => {
                next = text
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(CELLS)
                    .collect();
            }
            RawEvent::Ime { .. } => return Dispatch::handled(),
            _ => return Dispatch::CONTINUE,
        }
        self.input.set_value(&next);
        emit_input(build, event.target, &next, next.chars().count());
        self.repaint(build);
        Dispatch::handled()
    }

    fn repaint(&mut self, build: &CapabilityContext) {
        self.guard = install_painter(build, &self.input);
        build.element().invalidate();
    }
}

fn digits(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_digit)
        .take(CELLS)
        .collect()
}

fn shown(value: &str) -> String {
    let count = value.chars().count();
    (0..CELLS)
        .map(|index| if index < count { '\u{2022}' } else { '\u{b7}' })
        .collect()
}

fn install_painter(build: &CapabilityContext, input: &InputState) -> PainterGuard {
    let focused = build.focused() == Some(build.element().id());
    let painter =
        TextCanvasPainter::new(shown(input.text()), focused, input.style()).with_cells(CELLS);
    build.element().set_painter(Rc::new(painter))
}
