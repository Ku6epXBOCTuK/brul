use brul::CapabilityContext;
use brul::gui::{
    CanvasPainter, Color, PaintCommand, PaintCtx, PaintGlyph, PaintRect, RawUiEvent, Rect,
    TextStyle, VerticalAlign,
};
use brul::kit::InputChange;
use brul::policy::InputState;

use crate::layout::{
    COLOR_BG, COLOR_BORDER, COLOR_CARET, COLOR_FOCUS, COLOR_SELECTION, COLOR_TEXT, text_max_width,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputSnapshot {
    pub display: String,
    pub preedit: String,
    pub anchor: usize,
    pub caret: usize,
}

impl InputSnapshot {
    pub fn from_editor(editor: &Editor) -> Self {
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
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextContent {
    Static(String),
    Editing(InputSnapshot),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldDecor {
    pub caret: bool,
    pub focus_ring: bool,
    pub ring_inset: (i32, i32),
    pub focused: bool,
}

#[derive(Clone, Debug)]
pub struct TextPainter {
    pub content: TextContent,
    pub origin: (i32, i32),
    pub align: VerticalAlign,
    pub style: TextStyle,
    pub decor: Option<FieldDecor>,
}

impl TextPainter {
    pub fn new(
        content: TextContent,
        origin: (i32, i32),
        align: VerticalAlign,
        style: TextStyle,
        decor: Option<FieldDecor>,
    ) -> Self {
        Self {
            content,
            origin,
            align,
            style,
            decor,
        }
    }

    pub fn text_origin(&self, rect: Rect, layout_height: u32) -> (i32, i32) {
        (
            rect.x + self.origin.0,
            rect.y + self.origin.1 + self.align.offset(rect.height, layout_height) as i32,
        )
    }
}

impl CanvasPainter for TextPainter {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
        let (text, anchor, caret, preedit) = match &self.content {
            TextContent::Static(text) => (text.as_str(), 0, 0, ""),
            TextContent::Editing(snapshot) => (
                snapshot.display.as_str(),
                snapshot.anchor,
                snapshot.caret,
                snapshot.preedit.as_str(),
            ),
        };
        let rect = ctx.rect();
        let max_width = Some(text_max_width(rect.width, self.origin.0));
        let Ok(layout) = ctx.layout(text, &self.style, max_width) else {
            return Vec::new();
        };
        let (ox, oy) = self.text_origin(rect, layout.size.height);
        let mut commands = Vec::new();

        if let Some(decor) = self.decor
            && decor.focus_ring
            && decor.focused
        {
            let left = rect.x + decor.ring_inset.0;
            let top = rect.y + decor.ring_inset.1;
            let right = rect.x + rect.width as i32 - decor.ring_inset.0;
            let bottom = rect.y + rect.height as i32 - decor.ring_inset.1;
            commands.extend(edge_rects(left, top, right, bottom, 2, COLOR_FOCUS));
            commands.extend(edge_rects(
                left + 2,
                top + 2,
                right - 2,
                bottom - 2,
                1,
                COLOR_BG,
            ));
            commands.extend(edge_rects(
                left + 3,
                top + 3,
                right - 3,
                bottom - 3,
                1,
                COLOR_BORDER,
            ));
        }

        for selection in layout.selection(anchor, caret) {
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

        if !preedit.is_empty() {
            let start = caret.saturating_sub(preedit.len());
            for underline in layout.selection(start, caret) {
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

        if let Some(decor) = self.decor
            && decor.focused
            && decor.caret
        {
            let area = layout.caret_area(caret);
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
