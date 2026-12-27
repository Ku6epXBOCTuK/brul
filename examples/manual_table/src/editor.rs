use brul::CapabilityContext;
use brul::gui::{
    CanvasPainter, PaintCommand, PaintCtx, PaintGlyph, PaintRect, RawUiEvent, Rect, TextStyle,
    VerticalAlign,
};
use brul::kit::InputChange;
use brul::policy::InputState;

use crate::layout::{COLOR_CARET, COLOR_SELECTION, COLOR_TEXT, text_max_width};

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

    pub fn input<A>(&mut self, context: &CapabilityContext<A>, event: &RawUiEvent) -> InputChange {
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
    Empty,
    Static(String),
    Editing(InputSnapshot),
}

pub fn text_vertical_offset(
    origin_y: i32,
    align: VerticalAlign,
    rect: Rect,
    layout_height: u32,
) -> i32 {
    let height = rect.height.saturating_sub(origin_y.max(0) as u32);
    align.offset(height, layout_height) as i32
}

pub fn text_origin(
    origin: (i32, i32),
    align: VerticalAlign,
    rect: Rect,
    layout_height: u32,
) -> (i32, i32) {
    (
        rect.x + origin.0,
        rect.y + origin.1 + text_vertical_offset(origin.1, align, rect, layout_height),
    )
}

#[derive(Clone, Debug)]
pub struct TextPainter {
    pub content: TextContent,
    pub origin: (i32, i32),
    pub align: VerticalAlign,
    pub style: TextStyle,
    pub caret: bool,
}

impl TextPainter {
    pub fn new(
        content: TextContent,
        origin: (i32, i32),
        align: VerticalAlign,
        style: TextStyle,
        caret: bool,
    ) -> Self {
        Self {
            content,
            origin,
            align,
            style,
            caret,
        }
    }
}

impl CanvasPainter for TextPainter {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
        let (text, anchor, caret, preedit) = match &self.content {
            TextContent::Empty => return Vec::new(),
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
        let (ox, oy) = text_origin(self.origin, self.align, rect, layout.size.height);
        let mut commands = Vec::new();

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

        if self.caret {
            let area = layout.caret_area(caret);
            commands.push(PaintCommand::Rect(PaintRect {
                rect: [ox + area.x, oy + area.y, 2, area.height as i32],
                color: COLOR_CARET,
            }));
        }
        commands
    }
}
