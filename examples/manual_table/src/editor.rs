use brul::CapabilityContext;
use brul::gui::{
    CanvasPainter, Color, PaintCommand, PaintCtx, PaintGlyph, PaintRect, RawUiEvent, TextStyle,
};
use brul::kit::InputChange;
use brul::policy::InputState;

use crate::layout::{
    COLOR_BG, COLOR_BORDER, COLOR_CARET, COLOR_FIELD, COLOR_FOCUS, COLOR_SELECTION, COLOR_TEXT,
};

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub text: String,
    pub anchor: usize,
    pub caret: usize,
}

pub struct Editor {
    pub state: InputState,
    pub undo: Vec<Snapshot>,
    pub redo: Vec<Snapshot>,
}

impl Editor {
    pub fn new(
        text: &str,
        style: TextStyle,
        wrap: bool,
        max_width: Option<f32>,
        scale: f32,
    ) -> Self {
        let mut state = InputState::default()
            .with_scale(scale)
            .with_style(style)
            .with_wrap(wrap)
            .with_max_width(max_width);
        state.set_value(text);
        Self {
            state,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.state.text().to_owned(),
            anchor: self.state.anchor(),
            caret: self.state.caret(),
        }
    }

    pub fn restore(&mut self, snapshot: &Snapshot) {
        self.state.set_value(&snapshot.text);
        self.state.set_selection(snapshot.anchor, snapshot.caret);
    }

    pub fn input(&mut self, context: &CapabilityContext, event: &RawUiEvent) -> InputChange {
        let before = self.snapshot();
        let change = self.state.raw(context, event);
        if matches!(change, InputChange::Text | InputChange::Cut(_)) {
            self.undo.push(before);
            self.redo.clear();
        }
        change
    }

    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snapshot());
        self.restore(&snapshot);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(snapshot) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.snapshot());
        self.restore(&snapshot);
        true
    }
}

#[derive(Clone, Debug)]
pub struct TextPainter {
    pub display: String,
    pub preedit: String,
    pub anchor: usize,
    pub caret: usize,
    pub origin: (i32, i32),
    pub max_width: Option<f32>,
    pub style: TextStyle,
    pub focused: bool,
    pub caret_visible: bool,
    pub focus_ring: bool,
    pub draw_border: bool,
    pub box_size: Option<(u32, u32)>,
}

#[derive(Clone, Copy)]
pub struct PainterSpec {
    pub origin: (i32, i32),
    pub max_width: Option<f32>,
    pub focused: bool,
    pub caret_visible: bool,
    pub focus_ring: bool,
    pub draw_border: bool,
    pub box_size: Option<(u32, u32)>,
}

impl TextPainter {
    pub fn from_editor(editor: &Editor, spec: PainterSpec) -> Self {
        let text = editor.state.display();
        let preedit = editor.state.preedit();
        let caret = editor.state.display_caret();
        let anchor = editor.state.display_anchor();
        let mut display = String::with_capacity(text.len() + preedit.len());
        display.push_str(&text[..caret]);
        display.push_str(preedit);
        display.push_str(&text[caret..]);
        let caret = caret + preedit.len();
        let anchor = if anchor <= editor.state.display_caret() {
            anchor
        } else {
            anchor + preedit.len()
        };
        Self {
            display,
            preedit: preedit.to_owned(),
            anchor,
            caret,
            origin: spec.origin,
            max_width: spec.max_width,
            style: editor.state.style().clone(),
            focused: spec.focused,
            caret_visible: spec.caret_visible,
            focus_ring: spec.focus_ring,
            draw_border: spec.draw_border,
            box_size: spec.box_size,
        }
    }
}

impl CanvasPainter for TextPainter {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
        let Ok(layout) = ctx.layout(&self.display, &self.style, self.max_width) else {
            return Vec::new();
        };
        let rect = ctx.rect();
        let ox = rect.x + self.origin.0;
        let oy = rect.y + self.origin.1;
        let mut commands = Vec::new();

        if let Some((width, height)) = self.box_size {
            let right = rect.x + width as i32;
            let bottom = rect.y + height as i32;
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [rect.x, rect.y, width as i32, height as i32],
                color: COLOR_FIELD,
            }));
            commands.extend(edge_rects(rect.x, rect.y, right, bottom, 1, COLOR_CARET));
        } else {
            let right = rect.x + rect.width as i32;
            let bottom = rect.y + rect.height as i32;
            if self.focus_ring && self.focused {
                commands.extend(edge_rects(rect.x, rect.y, right, bottom, 2, COLOR_FOCUS));
                commands.extend(edge_rects(
                    rect.x + 2,
                    rect.y + 2,
                    right - 2,
                    bottom - 2,
                    1,
                    COLOR_BG,
                ));
                commands.extend(edge_rects(
                    rect.x + 3,
                    rect.y + 3,
                    right - 3,
                    bottom - 3,
                    1,
                    COLOR_BORDER,
                ));
            } else if self.draw_border {
                commands.extend(edge_rects(rect.x, rect.y, right, bottom, 1, COLOR_BORDER));
            }
        }

        for selection in layout.selection(self.anchor, self.caret) {
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [
                    ox + selection.x,
                    oy + selection.y,
                    selection.width,
                    selection.height,
                ],
                color: COLOR_SELECTION,
            }));
        }

        for glyph in &layout.glyphs {
            commands.push(PaintCommand::Glyph(PaintGlyph {
                x: ox + glyph.x,
                y: oy + glyph.y,
                slot: glyph.slot,
                tint: Some(COLOR_TEXT),
            }));
        }

        if !self.preedit.is_empty() {
            let start = self.caret.saturating_sub(self.preedit.len());
            for underline in layout.selection(start, self.caret) {
                commands.push(PaintCommand::Rect(PaintRect {
                    rect: [
                        ox + underline.x,
                        oy + underline.y + underline.height - 1,
                        underline.width,
                        1,
                    ],
                    color: COLOR_CARET,
                }));
            }
        }

        if self.focused && self.caret_visible {
            let area = layout.caret_area(self.caret);
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [ox + area.x, oy + area.y, 2, area.height as i32],
                color: COLOR_CARET,
            }));
        }
        commands
    }
}

fn edge_rects(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    thickness: i32,
    color: Color,
) -> Vec<PaintCommand> {
    vec![
        PaintRect {
            rect: [left, top, right - left, thickness],
            color,
        },
        PaintRect {
            rect: [left, bottom - thickness, right - left, thickness],
            color,
        },
        PaintRect {
            rect: [left, top, thickness, bottom - top],
            color,
        },
        PaintRect {
            rect: [right - thickness, top, thickness, bottom - top],
            color,
        },
    ]
    .into_iter()
    .map(PaintCommand::Rect)
    .collect()
}
