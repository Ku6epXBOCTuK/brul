use std::rc::Rc;

use brul::gui::{
    Align, BorderMode, CanvasSpec, Dimension, Display, EventTarget, Justify, LayoutStyle, Paint,
    Sides, StyleSet, StyleState, TextAlign, TextStyle, TrackSize, VerticalAlign, Widget,
    WidgetStyle, WidgetStylePatch,
};
use brul::policy::{
    __BRUL_ATTACH_POINTER, __BRUL_ATTACH_SCROLL, __brul_attach_pointer_apply,
    __brul_attach_pointer_cleanup, __brul_attach_pointer_raw_event, __brul_attach_scroll_apply,
    __brul_attach_scroll_cleanup, __brul_attach_scroll_raw_event,
};
use brul::{
    Backend, Background, Built, Capability, ComponentHandle, Dispatch, Dyn, HookResult, Hooks,
    RawEventSet, RawKind, StateId, UiEvent, ViewError, WindowConfig, WindowDef, WindowSettings,
};

use crate::app::raw_event;
use crate::layout::*;
use crate::model::Column;

pub const DEFAULT_TITLE: &str = "Field notes";
pub const DEFAULT_NOTE: &str = "Editable notes\nWrap, select, copy/paste, undo, and IME preedit.\nThe table below keeps every row virtual.";

pub fn window() -> WindowDef {
    WindowDef {
        name: "table",
        config: WindowConfig::from(WindowSettings {
            title: "Table probe".to_owned(),
            width: WIDTH,
            height: HEIGHT,
            header_height: 0,
            frameless: false,
            background: Background::solid(COLOR_BG.into()),
            visible: true,
            centered: false,
            position: None,
            scroll: false,
            icon: None,
            backend: Backend::Gpu,
        }),
        view,
        setup: |_| {},
    }
}

fn text_style(size: f32, align: TextAlign) -> TextStyle {
    let mut style = TextStyle::new(size);
    style.family = Some("Segoe UI".to_owned());
    style.weight = 400;
    style.align = align;
    style
}

pub fn body_text_style() -> TextStyle {
    text_style(FONT_SIZE, TextAlign::Left)
}

pub fn small_text_style() -> TextStyle {
    text_style(SMALL_FONT, TextAlign::Center)
}

fn centered_style() -> WidgetStyle {
    WidgetStyle {
        text: COLOR_TEXT,
        vertical_align: VERTICAL_ALIGN,
        ..WidgetStyle::default()
    }
}

fn focus_patch() -> WidgetStylePatch {
    WidgetStylePatch {
        background: Some(Paint::Color(COLOR_FOCUS)),
        ..WidgetStylePatch::default()
    }
}

fn border(color: brul::gui::Color) -> brul::gui::BorderColors {
    brul::gui::BorderColors::all(color)
}

fn title_widget() -> Widget {
    Widget::canvas(CanvasSpec::new())
        .with_id(ID_TITLE)
        .focusable(true)
        .with_layout(LayoutStyle {
            width: Dimension::Px(TITLE_WIDTH),
            height: Dimension::Px(TOP_HEIGHT),
            border_width: Sides::all(1),
            ..LayoutStyle::default()
        })
        .with_styles(
            StyleSet::new(WidgetStyle {
                background: Paint::Color(COLOR_FIELD),
                border: border(COLOR_BORDER),
                border_radius: 4,
                ..centered_style()
            })
            .with(StyleState::Focused, focus_patch()),
        )
}

fn note_widget() -> Widget {
    Widget::canvas(CanvasSpec::new())
        .with_id(ID_NOTE)
        .focusable(true)
        .with_layout(LayoutStyle {
            width: Dimension::Px(USABLE_WIDTH),
            height: Dimension::Px(NOTE_HEIGHT),
            ..LayoutStyle::default()
        })
        .with_styles(
            StyleSet::new(WidgetStyle {
                background: Paint::Color(COLOR_FIELD),
                vertical_align: CANVAS_TEXT_ALIGN,
                ..WidgetStyle::default()
            })
            .with(StyleState::Focused, focus_patch()),
        )
}

fn button_widget(button: Button) -> Widget {
    let base = StyleSet::new(WidgetStyle {
        background: Paint::Color(COLOR_BUTTON),
        border: border(COLOR_BORDER),
        text: COLOR_TEXT,
        vertical_align: VerticalAlign::Center,
        border_radius: 4,
        ..WidgetStyle::default()
    })
    .with(
        StyleState::Hovered,
        WidgetStylePatch {
            background: Some(Paint::Color(COLOR_BUTTON_HOVER)),
            ..WidgetStylePatch::default()
        },
    )
    .with(
        StyleState::Pressed,
        WidgetStylePatch {
            background: Some(Paint::Color(COLOR_BUTTON_ACTIVE)),
            ..WidgetStylePatch::default()
        },
    )
    .with(
        StyleState::Disabled,
        WidgetStylePatch {
            background: Some(Paint::Color(COLOR_BUTTON_DISABLED)),
            text: Some(COLOR_MUTED),
            ..WidgetStylePatch::default()
        },
    )
    .with(StyleState::Focused, focus_patch());

    Widget::styled_text(button.glyph(), small_text_style())
        .with_id(button_id(button.index()))
        .focusable(true)
        .with_layout(LayoutStyle {
            width: Dimension::Px(BUTTON_SIZE),
            height: Dimension::Px(BUTTON_SIZE),
            border_width: Sides::all(1),
            ..LayoutStyle::default()
        })
        .with_styles(base)
}

fn header_widget(column: Column) -> Widget {
    let index = column.index();
    Widget::styled_text(column.label(), body_text_style())
        .with_id(header_id(index))
        .with_layout(LayoutStyle {
            width: Dimension::Px(GRID_COLUMN_WIDTHS[index]),
            height: Dimension::Px(HEADER_HEIGHT - 2),
            padding: Sides {
                left: 7,
                top: 6,
                ..Sides::default()
            },
            ..LayoutStyle::default()
        })
        .with_styles(
            StyleSet::new(WidgetStyle {
                background: Paint::Color(COLOR_HEADER),
                ..centered_style()
            })
            .with(
                StyleState::Hovered,
                WidgetStylePatch {
                    background: Some(Paint::Color(COLOR_HOVER)),
                    ..WidgetStylePatch::default()
                },
            ),
        )
}

fn cell_widget(slot: usize, column: Column) -> Widget {
    let index = column.index();
    let row = if slot % 2 == 0 {
        COLOR_ROW_A
    } else {
        COLOR_ROW_B
    };
    Widget::styled_text("", body_text_style())
        .with_id(cell_id(slot, index))
        .focusable(true)
        .with_layout(LayoutStyle {
            width: Dimension::Px(GRID_COLUMN_WIDTHS[index]),
            height: Dimension::Px(ROW_HEIGHT),
            padding: Sides {
                left: CELL_TEXT_ORIGIN.0 as u32,
                top: CELL_TEXT_ORIGIN.1 as u32,
                ..Sides::default()
            },
            ..LayoutStyle::default()
        })
        .with_styles(
            StyleSet::new(WidgetStyle {
                background: Paint::Color(row),
                ..centered_style()
            })
            .with(
                StyleState::Hovered,
                WidgetStylePatch {
                    background: Some(Paint::Color(COLOR_HOVER)),
                    ..WidgetStylePatch::default()
                },
            )
            .with(StyleState::Focused, focus_patch()),
        )
}

fn editor_widget() -> Widget {
    Widget::canvas(CanvasSpec::new())
        .with_id(ID_EDITOR)
        .with_layout(LayoutStyle {
            width: Dimension::Px(USABLE_WIDTH - 2),
            height: Dimension::Px(ROW_HEIGHT),
            ..LayoutStyle::default()
        })
}

fn apply(context: &brul::CapabilityContext, _params: &[Dyn]) -> Result<(), ViewError> {
    crate::app::attach(context)
}

fn ignore_event(_: &brul::CapabilityContext, _: &UiEvent) -> HookResult {
    Ok(Dispatch::CONTINUE)
}

pub fn view(
    _theme: brul::ThemeIndex,
    build: &mut brul::Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let rows = component
        .borrow()
        .read("rows")
        .ok()
        .and_then(|value| match value {
            brul::Value::Number(number) => Some(number.max(0.0) as usize),
            _ => None,
        })
        .unwrap_or(100_000);
    component.borrow_mut().set_state(rows);
    build.capability(Capability::hooks(Hooks {
        target: EventTarget::Window,
        state: StateId::source("brul", "scroll"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply: __brul_attach_scroll_apply,
        event: ignore_event,
        raw_event: __brul_attach_scroll_raw_event,
        cleanup: __brul_attach_scroll_cleanup,
        events: __BRUL_ATTACH_SCROLL.events,
        raw_events: __BRUL_ATTACH_SCROLL.raw_events,
    }))?;
    build.capability(Capability::hooks(Hooks {
        target: EventTarget::Window,
        state: StateId::source("table", "app"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply,
        event: ignore_event,
        raw_event,
        cleanup: crate::app::cleanup,
        events: brul::EventSet::empty(),
        raw_events: RawEventSet::from_kinds(RawKind::ALL),
    }))?;
    build.capability(Capability::hooks(Hooks {
        target: EventTarget::Window,
        state: StateId::source("brul", "pointer"),
        component: Rc::clone(component),
        params: Vec::new(),
        apply: __brul_attach_pointer_apply,
        event: ignore_event,
        raw_event: __brul_attach_pointer_raw_event,
        cleanup: __brul_attach_pointer_cleanup,
        events: __BRUL_ATTACH_POINTER.events,
        raw_events: __BRUL_ATTACH_POINTER.raw_events,
    }))?;

    let buttons = Button::ALL.into_iter().map(button_widget).collect();
    let top = Widget::row(vec![
        title_widget(),
        Widget::row(buttons).with_layout(LayoutStyle {
            width: Dimension::Px(204),
            height: Dimension::Px(TOP_HEIGHT),
            gap: BUTTON_GAP,
            align: Align::Center,
            ..LayoutStyle::default()
        }),
    ])
    .with_layout(LayoutStyle {
        width: Dimension::Px(USABLE_WIDTH),
        height: Dimension::Px(TOP_HEIGHT),
        justify: Justify::SpaceBetween,
        align: Align::Center,
        ..LayoutStyle::default()
    });

    let grid_columns = || {
        GRID_COLUMN_WIDTHS
            .iter()
            .map(|&width| TrackSize::Px(width as f64))
            .collect()
    };

    let header = Widget::row(Column::ALL.into_iter().map(header_widget).collect())
        .with_border_mode(BorderMode::GridLines)
        .with_layout(LayoutStyle {
            width: Dimension::Px(USABLE_WIDTH),
            height: Dimension::Px(HEADER_HEIGHT),
            display: Display::Grid,
            grid_template_columns: grid_columns(),
            grid_template_rows: vec![TrackSize::Px((HEADER_HEIGHT - 2) as f64)],
            border_width: Sides::all(GRID_BORDER),
            grid_line_width: GRID_BORDER,
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            border: border(COLOR_BORDER),
            grid_line_color: COLOR_BORDER,
            ..WidgetStyle::default()
        }));

    let mut cells = Vec::with_capacity(SLOTS * Column::ALL.len());
    for slot in 0..SLOTS {
        cells.extend(
            Column::ALL
                .into_iter()
                .map(|column| cell_widget(slot, column)),
        );
    }
    let grid = Widget::row(cells)
        .with_id(ID_GRID)
        .with_border_mode(BorderMode::GridLines)
        .with_layout(LayoutStyle {
            width: Dimension::Px(USABLE_WIDTH),
            height: Dimension::Px(BODY_HEIGHT),
            display: Display::Grid,
            grid_template_columns: grid_columns(),
            grid_template_rows: vec![TrackSize::Px(ROW_HEIGHT as f64); SLOTS],
            border_width: Sides {
                top: GRID_TOP_BORDER,
                ..Sides::all(GRID_BORDER)
            },
            grid_line_width: GRID_BORDER,
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            border: border(COLOR_BORDER),
            grid_line_color: COLOR_BORDER,
            ..WidgetStyle::default()
        }));

    let body = Widget::column(vec![grid, editor_widget()])
        .with_id(ID_BODY)
        .with_layout(LayoutStyle {
            width: Dimension::Px(USABLE_WIDTH),
            height: Dimension::Px(BODY_HEIGHT),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            clip: true,
            scroll: true,
            ..WidgetStyle::default()
        }));

    let table = Widget::column(vec![header, body]).with_layout(LayoutStyle {
        width: Dimension::Px(USABLE_WIDTH),
        align: Align::Stretch,
        ..LayoutStyle::default()
    });

    let root = Widget::column(vec![top, note_widget(), table]).with_layout(LayoutStyle {
        width: Dimension::Px(WIDTH),
        height: Dimension::Px(HEIGHT),
        padding: Sides {
            left: PADDING as u32,
            top: PADDING as u32,
            right: PADDING as u32,
            bottom: PADDING as u32,
        },
        gap: GAP,
        flex_direction: brul::gui::Direction::Column,
        align: Align::Stretch,
        ..LayoutStyle::default()
    });

    Ok(Built {
        widget: root.with_styles(StyleSet::new(WidgetStyle {
            background: Paint::Color(COLOR_BG),
            ..WidgetStyle::default()
        })),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

pub fn names() -> &'static [&'static str] {
    &["rows", "scroll", "focus", "sort"]
}

pub fn seeds() -> Vec<(&'static str, brul::Value)> {
    vec![
        ("rows", brul::Value::from(100_000.0)),
        ("scroll", brul::Value::from(0.0)),
        ("focus", brul::Value::from("note")),
        ("sort", brul::Value::from("none")),
    ]
}
