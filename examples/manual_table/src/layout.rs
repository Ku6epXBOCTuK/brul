use brul::gui::{Color, VerticalAlign, WidgetId};

use crate::model::Column;

pub const WIDTH: u32 = 1000;
pub const HEIGHT: u32 = 700;
pub const PADDING: i32 = 12;
pub const GAP: u32 = 10;
pub const TOP_HEIGHT: u32 = 36;
pub const NOTE_HEIGHT: u32 = 150;
pub const HEADER_HEIGHT: u32 = 36;
pub const BODY_HEIGHT: u32 = 424;
pub const ROW_HEIGHT: u32 = 34;
pub const BUTTON_SIZE: u32 = 36;
pub const BUTTON_GAP: u32 = 6;
pub const FONT_SIZE: f32 = 14.0;
pub const SMALL_FONT: f32 = 13.0;
pub const SLOTS: usize = 14;

pub const USABLE_WIDTH: u32 = WIDTH - 2 * PADDING as u32;
pub const TITLE_WIDTH: u32 = 420;
pub const COLUMN_WIDTHS: [u32; 4] = [64, 708, 112, 92];
pub const COLUMN_X: [i32; 4] = [12, 76, 784, 896];
pub const BUTTON_X: [i32; 5] = [784, 826, 868, 910, 952];
pub const BUTTON_Y: i32 = 12;
pub const NOTE_Y: i32 = 58;
pub const HEADER_Y: i32 = 218;
pub const BODY_Y: i32 = 264;

pub const COLOR_BG: Color = Color::rgb(15, 19, 27);
pub const COLOR_PANEL: Color = Color::rgb(26, 33, 46);
pub const COLOR_FIELD: Color = Color::rgb(36, 46, 64);
pub const COLOR_BORDER: Color = Color::rgb(84, 105, 140);
pub const COLOR_TEXT: Color = Color::rgb(230, 237, 250);
pub const COLOR_MUTED: Color = Color::rgb(148, 166, 199);
pub const COLOR_HEADER: Color = Color::rgb(46, 59, 82);
pub const COLOR_ROW_A: Color = Color::rgb(28, 36, 48);
pub const COLOR_ROW_B: Color = Color::rgb(33, 43, 59);
pub const COLOR_HOVER: Color = Color::rgb(71, 92, 133);
pub const COLOR_SELECTION: Color = Color::rgb(61, 102, 163);
pub const COLOR_CARET: Color = Color::rgb(245, 250, 255);
pub const COLOR_FOCUS: Color = Color::rgb(212, 212, 214);
pub const COLOR_BUTTON: Color = Color::rgb(51, 64, 89);
pub const COLOR_BUTTON_HOVER: Color = Color::rgb(74, 94, 135);
pub const COLOR_BUTTON_ACTIVE: Color = Color::rgb(38, 54, 84);
pub const COLOR_BUTTON_DISABLED: Color = Color::rgb(33, 38, 51);

pub const VERTICAL_ALIGN: VerticalAlign = VerticalAlign::Center;
pub const CANVAS_TEXT_ALIGN: VerticalAlign = VerticalAlign::Top;
pub const TITLE_TEXT_ORIGIN: (i32, i32) = (9, 6);
pub const NOTE_TEXT_ORIGIN: (i32, i32) = (10, 10);
pub const CELL_TEXT_ORIGIN: (i32, i32) = (7, 3);
pub const CELL_RING_INSET: (i32, i32) = (3, 1);

pub fn text_max_width(width: u32, origin_x: i32) -> f32 {
    (width as i32 - 2 * origin_x).max(1) as f32
}

pub const fn cell_content_width(column: Column) -> u32 {
    COLUMN_WIDTHS[column.index()].saturating_sub(2)
}

pub const ID_TITLE: WidgetId = WidgetId::new(10_001);
pub const ID_BUTTON_BASE: u32 = 10_010;
pub const ID_NOTE: WidgetId = WidgetId::new(10_020);
pub const ID_HEADER_BASE: u32 = 10_030;
pub const ID_BODY: WidgetId = WidgetId::new(10_040);
pub const ID_SLOT_BASE: u32 = 10_050;
pub const ID_CELL_BASE: u32 = 10_100;

pub const fn button_id(index: usize) -> WidgetId {
    WidgetId::new(ID_BUTTON_BASE + index as u32)
}

pub const fn header_id(column: usize) -> WidgetId {
    WidgetId::new(ID_HEADER_BASE + column as u32)
}

pub const fn slot_id(slot: usize) -> WidgetId {
    WidgetId::new(ID_SLOT_BASE + slot as u32)
}

pub const fn cell_id(slot: usize, column: usize) -> WidgetId {
    WidgetId::new(ID_CELL_BASE + (slot * 4 + column) as u32)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Button {
    Add,
    Delete,
    Sort,
    Undo,
    Redo,
}

impl Button {
    pub const ALL: [Self; 5] = [Self::Add, Self::Delete, Self::Sort, Self::Undo, Self::Redo];

    pub const fn index(self) -> usize {
        match self {
            Self::Add => 0,
            Self::Delete => 1,
            Self::Sort => 2,
            Self::Undo => 3,
            Self::Redo => 4,
        }
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Delete => "-",
            Self::Sort => "S",
            Self::Undo => "U",
            Self::Redo => "R",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Title,
    Note,
    Button(Button),
    Header(Column),
    Cell { slot: usize, column: Column },
    Body,
    None,
}

pub fn control_of(id: WidgetId) -> Control {
    let n = id.get();
    if n == ID_TITLE.get() {
        return Control::Title;
    }
    if n == ID_NOTE.get() {
        return Control::Note;
    }
    if (ID_BUTTON_BASE..ID_BUTTON_BASE + 5).contains(&n) {
        return Control::Button(Button::ALL[(n - ID_BUTTON_BASE) as usize]);
    }
    if (ID_HEADER_BASE..ID_HEADER_BASE + 4).contains(&n) {
        return Control::Header(Column::ALL[(n - ID_HEADER_BASE) as usize]);
    }
    if n == ID_BODY.get() || (ID_SLOT_BASE..ID_SLOT_BASE + SLOTS as u32).contains(&n) {
        return Control::Body;
    }
    if (ID_CELL_BASE..ID_CELL_BASE + (SLOTS * 4) as u32).contains(&n) {
        let index = (n - ID_CELL_BASE) as usize;
        return Control::Cell {
            slot: index / 4,
            column: Column::ALL[index % 4],
        };
    }
    Control::None
}

pub fn button_rect(button: Button) -> (i32, i32, u32, u32) {
    (BUTTON_X[button.index()], BUTTON_Y, BUTTON_SIZE, BUTTON_SIZE)
}

pub fn column_at(x: i32) -> Column {
    for column in Column::ALL {
        let left = COLUMN_X[column.index()];
        if (left..left + COLUMN_WIDTHS[column.index()] as i32).contains(&x) {
            return column;
        }
    }
    Column::Status
}
