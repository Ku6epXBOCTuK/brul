use std::rc::Rc;

use crate::{
    CapabilityContext, Dispatch, Event, HookResult, Object, PainterGuard, RawEvent, RawUiEvent,
    UiEvent, Value, ViewError,
    editor::{InputChange, InputState, emit_input},
    gui::{
        CanvasPainter, Color, KeyModifiers, KeyPress, PaintCommand, PaintCtx, PaintGlyph,
        PaintRect, TextStyle,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct InputSnapshot {
    pub display: String,
    pub preedit: String,
    pub anchor: usize,
    pub caret: usize,
    pub style: TextStyle,
    pub max_width: Option<f32>,
    pub focused: bool,
}

impl InputSnapshot {
    fn new(state: &mut InputState, focused: bool) -> Self {
        Self {
            display: state.display(),
            preedit: state.preedit().to_owned(),
            anchor: state.display_anchor(),
            caret: state.display_caret(),
            style: state.style().clone(),
            max_width: None,
            focused,
        }
    }
}

#[derive(Clone, Debug)]
pub struct InputPainter {
    snapshot: InputSnapshot,
}

impl InputPainter {
    pub fn new(snapshot: InputSnapshot) -> Self {
        Self { snapshot }
    }
}

impl CanvasPainter for InputPainter {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
        let snapshot = &self.snapshot;
        let Ok(layout) = ctx.layout(&snapshot.display, &snapshot.style, snapshot.max_width) else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        let origin_x = ctx.rect().x;
        let origin_y = ctx.rect().y;

        for rect in layout.selection(snapshot.anchor, snapshot.caret) {
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [
                    origin_x + rect.x,
                    origin_y + rect.y,
                    origin_x + rect.x + rect.width,
                    origin_y + rect.y + rect.height,
                ],
                color: Color::rgb(147, 197, 253),
            }));
        }

        for glyph in &layout.glyphs {
            commands.push(PaintCommand::Glyph(PaintGlyph {
                x: origin_x + glyph.x,
                y: origin_y + glyph.y,
                slot: glyph.slot,
                tint: None,
            }));
        }

        if !snapshot.preedit.is_empty() {
            let area = layout.caret_area(snapshot.caret);
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [
                    origin_x + area.x,
                    origin_y + area.y + area.height as i32 - 1,
                    origin_x + area.x + 8,
                    origin_y + area.y + area.height as i32,
                ],
                color: Color::rgb(71, 85, 105),
            }));
        }

        if snapshot.focused {
            let area = layout.caret_area(snapshot.caret);
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [
                    origin_x + area.x,
                    origin_y + area.y,
                    origin_x + area.x + 1,
                    origin_y + area.y + area.height as i32,
                ],
                color: Color::rgb(15, 23, 42),
            }));
        }
        commands
    }
}

#[derive(Clone, Debug)]
pub struct TextCanvasPainter {
    text: String,
    focused: bool,
    style: TextStyle,
    cells: Option<usize>,
}

impl TextCanvasPainter {
    pub fn new(text: String, focused: bool, style: &TextStyle) -> Self {
        Self {
            text,
            focused,
            style: style.clone(),
            cells: None,
        }
    }

    pub fn with_cells(mut self, cells: usize) -> Self {
        self.cells = Some(cells);
        self
    }
}

impl CanvasPainter for TextCanvasPainter {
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
        if let Some(cells) = self.cells {
            for index in 0..cells {
                let byte = self
                    .text
                    .char_indices()
                    .nth(index)
                    .map_or(self.text.len(), |(byte, _)| byte);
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

pub struct CanvasEditor {
    state: InputState,
    snapshot: InputSnapshot,
    guard: PainterGuard,
}

#[brul::attach(
    raw_events(Key, Ime, Paste, Press),
    update = canvas_editor_update,
    raw_event = canvas_editor_raw
)]
pub fn canvas_editor(build: &CapabilityContext, value: String) -> Result<CanvasEditor, ViewError> {
    let mut state = InputState::default().with_scale(build.scale());
    state.set_value(&value);
    let element = build.element();
    element.set_focused(true);
    let snapshot = InputSnapshot::new(&mut state, true);
    let guard = element.set_painter(Rc::new(InputPainter::new(snapshot.clone())));
    if let Some(area) = state.ime_area(build) {
        element.set_ime_caret_area(Some(area));
    }
    Ok(CanvasEditor {
        state,
        snapshot,
        guard,
    })
}

fn canvas_editor_update(
    editor: &mut CanvasEditor,
    build: &CapabilityContext,
    value: String,
) -> Result<(), ViewError> {
    editor.state.set_value(&value);
    repaint(editor, build);
    Ok(())
}

fn repaint(editor: &mut CanvasEditor, build: &CapabilityContext) {
    let focused = build.focused() == Some(build.element().id());
    editor.snapshot = InputSnapshot::new(&mut editor.state, focused);
    editor.guard = build
        .element()
        .set_painter(Rc::new(InputPainter::new(editor.snapshot.clone())));
    if let Some(area) = editor.state.ime_area(build) {
        build.element().set_ime_caret_area(Some(area));
    }
    build.element().invalidate();
}

fn canvas_editor_raw(
    editor: &mut CanvasEditor,
    build: &CapabilityContext,
    event: &RawUiEvent,
) -> HookResult {
    if build.handled() || build.focused() != Some(build.element().id()) {
        return Ok(Dispatch::CONTINUE);
    }
    if let RawEvent::Key { key, modifiers } = &event.event {
        emit_component_key(build, key, *modifiers);
    }
    if let RawEvent::Press { x, y, .. } = &event.event {
        let Some((local_x, local_y)) = build.element().local_point(*x, *y) else {
            return Ok(Dispatch::CONTINUE);
        };
        if !editor.state.set_pointer_caret(local_x, local_y) {
            return Ok(Dispatch::CONTINUE);
        }
        repaint(editor, build);
        return Ok(Dispatch::handled());
    }
    let change = editor.state.raw(build, event);
    match change {
        InputChange::None => Ok(Dispatch::CONTINUE),
        InputChange::Text | InputChange::Caret | InputChange::Preedit => {
            repaint(editor, build);
            if matches!(change, InputChange::Text) {
                emit_input(
                    build,
                    event.target,
                    editor.state.text(),
                    editor.state.caret(),
                );
            }
            Ok(Dispatch::handled())
        }
        InputChange::Copy(Some(text)) => {
            build.emit_event(UiEvent::at(event.target, Event::copy(text)));
            Ok(Dispatch::handled())
        }
        InputChange::Copy(None) => Ok(Dispatch::handled()),
        InputChange::Cut(text) => {
            repaint(editor, build);
            emit_input(
                build,
                event.target,
                editor.state.text(),
                editor.state.caret(),
            );
            build.emit_event(UiEvent::at(event.target, Event::copy(text)));
            Ok(Dispatch::handled())
        }
        InputChange::Paste => {
            build.emit_raw_event(RawUiEvent::at(event.target, RawEvent::paste(String::new())));
            Ok(Dispatch::handled())
        }
        InputChange::Submit => {
            build.emit_event(UiEvent::at(event.target, Event::submit()));
            build.emit("submit", Vec::new());
            Ok(Dispatch::handled())
        }
        InputChange::KeyNoop { key, modifiers } => {
            build.emit_raw_event(RawUiEvent::at(
                event.target,
                RawEvent::key_noop(key, modifiers),
            ));
            Ok(Dispatch::handled())
        }
    }
}

fn emit_component_key(build: &CapabilityContext, key: &KeyPress, modifiers: KeyModifiers) {
    let event = Object::builder()
        .field("key", format!("{:?}", key.code))
        .field("code", format!("{:?}", key.code))
        .field("ctrl", modifiers.control)
        .field("shift", modifiers.shift)
        .field("alt", modifiers.alt)
        .field("meta", modifiers.meta)
        .into();
    build.emit("key", vec![Value::Object(event)]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::{Rect, TextEngine, WidgetStyle};

    fn paint(snapshot: InputSnapshot) -> Vec<PaintCommand> {
        let mut engine = TextEngine::new();
        let style = WidgetStyle::default();
        let mut context = PaintCtx::new(Rect::new(0, 0, 200, 40), &style, 1.0, &mut engine);
        InputPainter::new(snapshot).paint(&mut context)
    }

    fn snapshot(display: &str) -> InputSnapshot {
        InputSnapshot {
            display: display.to_owned(),
            preedit: String::new(),
            anchor: display.len(),
            caret: display.len(),
            style: TextStyle::new(16.0),
            max_width: None,
            focused: true,
        }
    }

    #[test]
    fn a_snapshot_draws_one_glyph_per_character() {
        let commands = paint(snapshot("abc"));

        assert_eq!(
            commands
                .iter()
                .filter(|command| matches!(command, PaintCommand::Glyph(_)))
                .count(),
            3
        );
    }

    #[test]
    fn a_focused_snapshot_draws_a_caret() {
        let commands = paint(snapshot("ab"));

        assert!(
            commands
                .iter()
                .filter(|command| matches!(command, PaintCommand::Rect(_)))
                .count()
                > 0
        );
    }
}
