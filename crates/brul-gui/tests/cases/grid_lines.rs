use brul_gui::{
    BorderColors, BorderMode, BorderWidths, Color, Dimension, Dirty, Display, DrawCommand, Frame,
    LayoutStyle, Padding, Size, StyleSet, StyleState, TextEngine, TrackSize, Widget, WidgetError,
    WidgetId, WidgetStyle, WidgetStylePatch, WidgetTree, draw_commands,
};

const FRAME_COLOR: Color = Color::rgba(84, 105, 140, 255);
const LINE_COLOR: Color = Color::rgba(220, 60, 40, 180);
const HOVER_LINE: Color = Color::rgb(255, 80, 20);

fn cell(id: WidgetId, width: u32, height: u32) -> Widget {
    Widget::text("x")
        .with_id(id)
        .with_layout(LayoutStyle {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
            border_width: BorderWidths::all(1),
            padding: Padding::all(2),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            border: BorderColors::all(Color::rgb(10, 20, 30)),
            ..WidgetStyle::default()
        }))
}

fn grid(outer: u32, line: u32, line_color: Color, opacity: f32) -> (WidgetTree, [WidgetId; 4]) {
    let ids = [
        WidgetId::new(101),
        WidgetId::new(102),
        WidgetId::new(103),
        WidgetId::new(104),
    ];
    let cells = vec![
        cell(ids[0], 40, 20),
        cell(ids[1], 40, 20),
        cell(ids[2], 40, 20),
        cell(ids[3], 40, 20),
    ];
    let root = Widget::row(cells)
        .with_id(WidgetId::new(100))
        .with_border_mode(BorderMode::GridLines)
        .with_layout(LayoutStyle {
            width: Dimension::Px(80),
            height: Dimension::Px(40),
            display: Display::Grid,
            grid_template_columns: vec![TrackSize::Px(40.0); 2],
            grid_template_rows: vec![TrackSize::Px(20.0); 2],
            border_width: BorderWidths::all(outer),
            grid_line_width: line,
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            border: BorderColors::all(FRAME_COLOR),
            grid_line_color: line_color,
            opacity,
            ..WidgetStyle::default()
        }));
    let mut styles = StyleSet::new(WidgetStyle {
        border: BorderColors::all(FRAME_COLOR),
        grid_line_color: line_color,
        opacity,
        ..WidgetStyle::default()
    });
    styles = styles.with(
        StyleState::Hovered,
        WidgetStylePatch {
            grid_line_color: Some(HOVER_LINE),
            ..WidgetStylePatch::default()
        },
    );
    (WidgetTree::new(root.with_styles(styles)), ids)
}

fn layout(tree: &mut WidgetTree) {
    let mut engine = TextEngine::new();
    tree.layout(
        &mut engine,
        Size {
            width: 80,
            height: 40,
        },
        1.0,
    )
    .expect("layout");
}

fn segments(tree: &mut WidgetTree) -> Vec<brul_gui::BorderSegment> {
    tree.snapshot()
        .expect("snapshot")
        .items
        .iter()
        .filter_map(|item| item.segment)
        .collect()
}

fn assert_disjoint(segments: &[brul_gui::BorderSegment]) {
    for (index, left) in segments.iter().enumerate() {
        for right in segments.iter().skip(index + 1) {
            let overlap_x = left.rect.x < right.rect.x + right.rect.width as i32
                && right.rect.x < left.rect.x + left.rect.width as i32;
            let overlap_y = left.rect.y < right.rect.y + right.rect.height as i32
                && right.rect.y < left.rect.y + left.rect.height as i32;
            assert!(
                !(overlap_x && overlap_y),
                "overlap: {:?}, {:?}",
                left,
                right
            );
        }
    }
}

#[test]
fn outer_frame_and_inner_lines_use_independent_width_and_color() {
    let (mut tree, ids) = grid(2, 1, LINE_COLOR, 1.0);
    layout(&mut tree);
    let snapshot = tree.snapshot().expect("snapshot").clone();
    for id in ids {
        assert_eq!(
            snapshot.item(id).expect("cell").border,
            brul_gui::Border::empty()
        );
    }
    let lines = segments(&mut tree);
    assert_disjoint(&lines);
    assert!(lines.iter().all(|line| line.color == LINE_COLOR));
    assert!(
        lines
            .iter()
            .all(|line| line.rect.width <= 1 || line.rect.height <= 1)
    );

    let mut engine = TextEngine::new();
    let mut positions = Vec::new();
    let mut commands = Vec::new();
    draw_commands(
        &snapshot,
        &Dirty::all(),
        &mut engine,
        1.0,
        &mut positions,
        &mut commands,
    );
    assert!(commands.iter().any(|command| matches!(
        command,
        DrawCommand::Shape(shape)
            if shape.rect.border == brul_gui::Border::new(
                BorderWidths::all(2),
                BorderColors::all(FRAME_COLOR)
            )
    )));
    let mut frame = Frame::with_background(80, 40, Color::rgb(1, 2, 3));
    frame.paint(&snapshot, &mut engine, &Dirty::all(), 1.0);
    let crossing = lines
        .iter()
        .find(|line| {
            line.rect.x <= 42
                && 42 < line.rect.x + line.rect.width as i32
                && line.rect.y <= 22
                && 22 < line.rect.y + line.rect.height as i32
        })
        .expect("horizontal owns crossing");
    assert_eq!(crossing.rect.width, 76);
    assert_eq!(crossing.rect.height, 1);
}

#[test]
fn alpha_and_opacity_blend_each_line_once() {
    let (mut tree, _) = grid(1, 1, LINE_COLOR, 0.5);
    layout(&mut tree);
    let snapshot = tree.snapshot().expect("snapshot").clone();
    let expected_alpha = ((f32::from(LINE_COLOR.a) * 0.5).round() as u8).min(LINE_COLOR.a);
    assert!(
        segments(&mut tree)
            .iter()
            .all(|line| line.color.a == expected_alpha)
    );

    let mut engine = TextEngine::new();
    let mut frame = Frame::with_background(80, 40, Color::rgb(10, 20, 30));
    frame.paint(&snapshot, &mut engine, &Dirty::all(), 1.0);
    let expected = blend(
        &[10, 20, 30],
        &[LINE_COLOR.r, LINE_COLOR.g, LINE_COLOR.b],
        expected_alpha,
    );
    let mut hits = 0;
    for y in 0..40 {
        for x in 0..80 {
            if pixel(&frame, x, y) == expected {
                hits += 1;
            }
        }
    }
    assert!(hits > 0, "single-blended line pixels are present");
}

fn pixel(frame: &Frame, x: u32, y: u32) -> [u8; 4] {
    let at = (y * 80 + x) as usize * 4;
    frame.pixels()[at..at + 4].try_into().expect("rgba")
}

fn blend(background: &[u8; 3], foreground: &[u8; 3], alpha: u8) -> [u8; 4] {
    let a = f32::from(alpha) / 255.0;
    let mix = |i: usize| {
        (f32::from(foreground[i]) * a + f32::from(background[i]) * (1.0 - a)).round() as u8
    };
    [mix(0), mix(1), mix(2), 255]
}

#[test]
fn hover_rebuilds_only_line_color_incrementally() {
    let (mut tree, _) = grid(2, 1, LINE_COLOR, 1.0);
    layout(&mut tree);
    let mut engine = TextEngine::new();
    let mut positions = Vec::new();
    let mut commands = Vec::new();
    draw_commands(
        tree.snapshot().expect("snapshot"),
        &Dirty::all(),
        &mut engine,
        1.0,
        &mut positions,
        &mut commands,
    );
    let before = commands.len();

    tree.set_hovered(WidgetId::new(100), true);
    let patch = tree.take_dirty();
    assert!(!patch.is_full());
    draw_commands(
        tree.snapshot().expect("snapshot"),
        &patch,
        &mut engine,
        1.0,
        &mut positions,
        &mut commands,
    );
    assert_eq!(commands.len(), before);
    assert!(
        segments(&mut tree)
            .iter()
            .all(|line| line.color == HOVER_LINE)
    );
    assert!(commands.iter().any(|command| matches!(
        command,
        DrawCommand::Shape(shape) if shape.rect.fill == brul_gui::Paint::Color(HOVER_LINE)
    )));
}

#[test]
fn grid_lines_require_a_dense_grid_container() {
    let mut engine = TextEngine::new();
    let plain =
        Widget::row(vec![cell(WidgetId::new(1), 40, 20)]).with_border_mode(BorderMode::GridLines);
    assert_eq!(
        WidgetTree::new(plain).layout(
            &mut engine,
            Size {
                width: 80,
                height: 40
            },
            1.0
        ),
        Err(WidgetError::InvalidGridLines)
    );

    let gapped = Widget::row(vec![cell(WidgetId::new(1), 40, 20)])
        .with_border_mode(BorderMode::GridLines)
        .with_layout(LayoutStyle {
            display: Display::Grid,
            gap: 4,
            ..LayoutStyle::default()
        });
    assert_eq!(
        WidgetTree::new(gapped).layout(
            &mut engine,
            Size {
                width: 80,
                height: 40
            },
            1.0
        ),
        Err(WidgetError::InvalidGridLines)
    );

    let spanned = cell(WidgetId::new(1), 40, 20).with_layout(LayoutStyle {
        grid_column: brul_gui::GridLine {
            start: brul_gui::LinePlacement::Span(2),
            end: None,
        },
        ..LayoutStyle::default()
    });
    let container = Widget::row(vec![spanned])
        .with_border_mode(BorderMode::GridLines)
        .with_layout(LayoutStyle {
            display: Display::Grid,
            ..LayoutStyle::default()
        });
    assert_eq!(
        WidgetTree::new(container).layout(
            &mut engine,
            Size {
                width: 80,
                height: 40
            },
            1.0
        ),
        Err(WidgetError::InvalidGridLines)
    );
}
