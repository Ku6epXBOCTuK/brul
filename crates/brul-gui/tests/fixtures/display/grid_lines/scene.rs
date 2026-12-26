use brul_gui::{
    BorderColors, BorderMode, BorderWidths, Color, Dimension, Display, LayoutStyle, Paint, Size,
    StyleSet, StyleState, TextEngine, TrackSize, Widget, WidgetId, WidgetStyle, WidgetStylePatch,
    WidgetTree,
};

use super::DisplayScene;

const BACKGROUND: Color = Color::rgb(20, 24, 34);
const FRAME: Color = Color::rgb(84, 105, 140);
const LINE: Color = Color::rgba(230, 90, 50, 180);
const HOVER_LINE: Color = Color::rgba(255, 190, 60, 220);

pub struct Scene;

fn cell(id: u32, width: u32) -> Widget {
    Widget::text("")
        .with_id(WidgetId::new(id))
        .with_layout(LayoutStyle {
            width: Dimension::Px(width),
            height: Dimension::Px(17),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            background: Paint::Color(BACKGROUND),
            border: BorderColors::all(Color::rgb(10, 20, 30)),
            ..WidgetStyle::default()
        }))
}

impl DisplayScene for Scene {
    fn size() -> Size {
        Size {
            width: 48,
            height: 55,
        }
    }

    fn root() -> Widget {
        let mut cells = Vec::new();
        for row in 0..3 {
            for (column, width) in [4u32, 4, 36].into_iter().enumerate() {
                cells.push(cell(1 + (row * 3 + column) as u32, width));
            }
        }
        Widget::row(cells)
            .with_id(WidgetId::new(10))
            .with_border_mode(BorderMode::GridLines)
            .with_layout(LayoutStyle {
                width: Dimension::Px(48),
                height: Dimension::Px(55),
                display: Display::Grid,
                grid_template_columns: vec![
                    TrackSize::Px(4.0),
                    TrackSize::Px(4.0),
                    TrackSize::Px(36.0),
                ],
                grid_template_rows: vec![TrackSize::Px(17.0); 3],
                border_width: BorderWidths::all(2),
                grid_line_width: 2,
                ..LayoutStyle::default()
            })
            .with_styles(
                StyleSet::new(WidgetStyle {
                    background: Paint::Color(Color::rgb(20, 24, 34)),
                    border: BorderColors::all(FRAME),
                    grid_line_color: LINE,
                    ..WidgetStyle::default()
                })
                .with(
                    StyleState::Hovered,
                    WidgetStylePatch {
                        grid_line_color: Some(HOVER_LINE),
                        ..WidgetStylePatch::default()
                    },
                ),
            )
    }

    fn prepare(_tree: &mut WidgetTree, _engine: &mut TextEngine) {}
}
