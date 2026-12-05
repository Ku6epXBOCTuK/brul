use std::rc::Rc;

use brul::gui::{RawEvent, RawUiEvent};
use brul::kit::{InputChange, InputState, TextCanvasPainter, emit_input};
use brul::{CapabilityContext, Dispatch, Event, PainterGuard, UiEvent, ViewError};

pub struct PasswordEditor {
    input: InputState,
    guard: PainterGuard,
}

impl PasswordEditor {
    pub fn new(build: &CapabilityContext, value: &str) -> Result<Self, ViewError> {
        let mut input = InputState::default().with_scale(build.scale());
        input.set_value(value);
        let guard = install_painter(build, &input);
        Ok(Self { input, guard })
    }

    pub fn update(&mut self, build: &CapabilityContext, value: &str) {
        self.input.set_value(value);
        self.repaint(build);
    }

    pub fn text(&self) -> &str {
        self.input.text()
    }

    pub fn display(&self) -> String {
        "*".repeat(self.text().chars().count())
    }

    pub fn caret(&self) -> usize {
        self.input.caret()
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
        match self.input.raw(build, event) {
            InputChange::None => Dispatch::CONTINUE,
            InputChange::Text | InputChange::Caret | InputChange::Preedit => {
                emit_input(build, event.target, self.text(), self.caret());
                self.repaint(build);
                Dispatch::handled()
            }
            InputChange::Copy(Some(text)) => {
                build.emit_event(UiEvent::at(event.target, Event::copy(text)));
                Dispatch::handled()
            }
            InputChange::Copy(None) => Dispatch::handled(),
            InputChange::Cut(text) => {
                emit_input(build, event.target, self.text(), self.caret());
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
    let mask = "*".repeat(input.text().chars().count());
    let painter = TextCanvasPainter::new(mask, focused, input.style());
    build.element().set_painter(Rc::new(painter))
}
