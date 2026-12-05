use std::rc::Rc;

use brul::gui::{
    CanvasPainter, Color, EventTarget, KeyCode, NamedKey, PaintCommand, PaintCtx, PaintGlyph,
    PaintRect, RawEvent, RawUiEvent, TextStyle,
};
use brul::kit::{InputChange, InputState};
use brul::{CapabilityContext, Dispatch, Event, Object, PainterGuard, UiEvent, Value, ViewError};

pub struct VimEditor {
    input: InputState,
    insert: bool,
    guard: PainterGuard,
}

impl VimEditor {
    pub fn new(build: &CapabilityContext, value: &str) -> Result<Self, ViewError> {
        let mut input = InputState::default().with_scale(build.scale());
        input.set_value(value);
        let guard = install_painter(build, &input);
        Ok(Self {
            input,
            insert: false,
            guard,
        })
    }

    pub fn update(&mut self, build: &CapabilityContext, value: &str) {
        self.input.set_value(value);
        self.insert = false;
        self.repaint(build);
    }

    pub fn insert(&self) -> bool {
        self.insert
    }

    pub fn text(&self) -> &str {
        self.input.text()
    }

    pub fn raw(&mut self, build: &CapabilityContext, event: &RawUiEvent) -> Dispatch {
        if build.handled() {
            return Dispatch::CONTINUE;
        }
        if let RawEvent::Press { x, y, .. } = &event.event {
            let Some((x, y)) = build.element().local_point(*x, *y) else {
                return Dispatch::CONTINUE;
            };
            if !self.input.set_pointer_caret(x, y) {
                return Dispatch::CONTINUE;
            }
            self.repaint(build);
            return Dispatch::handled();
        }
        if build.focused() != Some(build.element().id()) {
            return Dispatch::CONTINUE;
        }
        if let RawEvent::Key { key, .. } = &event.event {
            if key.code == KeyCode::Named(NamedKey::Escape) {
                self.insert = false;
                self.repaint(build);
                return Dispatch::handled();
            }
            if !self.insert {
                if matches!(&key.code, KeyCode::Character(text) if text == "i") {
                    self.insert = true;
                    self.repaint(build);
                }
                return Dispatch::handled();
            }
        } else if !self.insert
            && matches!(event.event, RawEvent::Ime { .. } | RawEvent::Paste { .. })
        {
            return Dispatch::handled();
        }

        match self.input.raw(build, event) {
            InputChange::None => Dispatch::CONTINUE,
            InputChange::Text | InputChange::Caret | InputChange::Preedit => {
                emit_input(build, event.target, self.input.text(), self.input.caret());
                self.repaint(build);
                Dispatch::handled()
            }
            InputChange::Copy(Some(text)) => {
                build.emit_event(UiEvent::at(event.target, Event::copy(text)));
                Dispatch::handled()
            }
            InputChange::Copy(None) => Dispatch::handled(),
            InputChange::Cut(text) => {
                emit_input(build, event.target, self.input.text(), self.input.caret());
                build.emit_event(UiEvent::at(event.target, Event::copy(text)));
                self.repaint(build);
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

    fn repaint(&mut self, build: &CapabilityContext) {
        self.guard = install_painter(build, &self.input);
        build.element().invalidate();
    }
}

fn install_painter(build: &CapabilityContext, input: &InputState) -> PainterGuard {
    let focused = build.focused() == Some(build.element().id());
    let painter = TextPainter::new(input.display().to_owned(), focused, input.style());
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
    text: String,
    focused: bool,
    style: TextStyle,
}

impl TextPainter {
    fn new(text: String, focused: bool, style: &TextStyle) -> Self {
        Self {
            text,
            focused,
            style: style.clone(),
        }
    }
}

impl CanvasPainter for TextPainter {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
        let Ok(layout) = ctx.layout(&self.text, &self.style, None) else {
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
