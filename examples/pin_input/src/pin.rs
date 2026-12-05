use std::rc::Rc;

use brul::gui::{
    CanvasPainter, Color, EventTarget, KeyCode, NamedKey, PaintCommand, PaintCtx, PaintGlyph,
    PaintRect, RawEvent, RawUiEvent, TextStyle,
};
use brul::kit::InputState;
use brul::{CapabilityContext, Dispatch, Event, Object, PainterGuard, UiEvent, Value, ViewError};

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
        let mut shown = String::new();
        for index in 0..CELLS {
            let filled = self.text().chars().nth(index).is_some();
            shown.push(if filled { '\u{2022}' } else { '\u{b7}' });
        }
        shown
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

fn install_painter(build: &CapabilityContext, input: &InputState) -> PainterGuard {
    let focused = build.focused() == Some(build.element().id());
    let display = {
        let count = input.text().chars().count();
        let mut shown = String::new();
        for index in 0..CELLS {
            shown.push(if index < count { '\u{2022}' } else { '\u{b7}' });
        }
        shown
    };
    let painter = TextPainter::new(display, focused, input.style());
    build.element().set_painter(Rc::new(painter))
}

fn emit_input(build: &CapabilityContext, target: EventTarget, value: &str, caret: usize) {
    let object = Object::builder()
        .field("value", value)
        .field("caret", caret as f64)
        .into();
    build.emit("input", vec![Value::Object(object)]);
    build.emit_event(UiEvent::at(target, Event::input(value.to_owned(), caret)));
}

#[derive(Clone)]
struct TextPainter {
    display: String,
    focused: bool,
    style: TextStyle,
}

impl TextPainter {
    fn new(display: String, focused: bool, style: &TextStyle) -> Self {
        Self {
            display,
            focused,
            style: style.clone(),
        }
    }
}

impl CanvasPainter for TextPainter {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
        let Ok(layout) = ctx.layout(&self.display, &self.style, None) else {
            return Vec::new();
        };
        let rect = ctx.rect();
        let mut commands = Vec::new();
        if self.focused {
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [
                    rect.x,
                    rect.y,
                    rect.x + rect.width as i32,
                    rect.y + rect.height as i32,
                ],
                color: Color::rgb(226, 232, 240),
            }));
        }
        for index in 0..CELLS {
            let byte = self
                .display
                .char_indices()
                .nth(index)
                .map_or(self.display.len(), |(byte, _)| byte);
            let cell = layout.caret_area(byte);
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [
                    rect.x + cell.x - 1,
                    rect.y + cell.y,
                    rect.x + cell.x + 11,
                    rect.y + cell.y + cell.height as i32,
                ],
                color: Color::rgb(148, 163, 184),
            }));
        }
        let offset_x = (rect.width as i32 - layout.size.width as i32) / 2;
        let offset_y = (rect.height as i32 - layout.size.height as i32) / 2;
        for glyph in &layout.glyphs {
            commands.push(PaintCommand::Glyph(PaintGlyph {
                x: rect.x + offset_x + glyph.x,
                y: rect.y + offset_y + glyph.y,
                slot: glyph.slot,
                tint: None,
            }));
        }
        commands
    }
}
