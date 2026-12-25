use brul_gui::{
    BorderColors, BorderMode, BorderWidths, Color, Dimension, Dirty, DrawCommand, LayoutStyle,
    Size, StyleSet, StyleState, TextEngine, Widget, WidgetId, WidgetStyle, WidgetStylePatch,
    WidgetTree, draw_commands,
};

const HOVER: Color = Color::rgb(255, 80, 20);

fn cell(id: WidgetId, width: u32, height: u32, color: Color) -> Widget {
    Widget::text("x")
        .with_id(id)
        .with_layout(LayoutStyle {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
            border_width: BorderWidths::all(1),
            ..LayoutStyle::default()
        })
        .with_styles(
            StyleSet::new(WidgetStyle {
                border: BorderColors::all(color),
                ..WidgetStyle::default()
            })
            .with(
                StyleState::Hovered,
                WidgetStylePatch {
                    border_left: Some(HOVER),
                    border_top: Some(HOVER),
                    border_right: Some(HOVER),
                    border_bottom: Some(HOVER),
                    ..WidgetStylePatch::default()
                },
            ),
        )
}

fn grid() -> (WidgetTree, [WidgetId; 4]) {
    let ids = [
        WidgetId::new(101),
        WidgetId::new(102),
        WidgetId::new(103),
        WidgetId::new(104),
    ];
    let color = Color::rgb(84, 105, 140);
    let rows = vec![
        Widget::row(vec![
            cell(ids[0], 40, 20, color),
            cell(ids[1], 40, 20, color),
        ]),
        Widget::row(vec![
            cell(ids[2], 40, 20, color),
            cell(ids[3], 40, 20, color),
        ]),
    ];
    let root = Widget::column(rows)
        .with_border_mode(BorderMode::Collapsed)
        .with_layout(LayoutStyle {
            width: Dimension::Px(80),
            height: Dimension::Px(40),
            ..LayoutStyle::default()
        });
    (WidgetTree::new(root), ids)
}

fn shapes(commands: &[DrawCommand]) -> Vec<&brul_gui::Rect> {
    commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Shape(shape) => Some(&shape.rect),
            _ => None,
        })
        .collect()
}

#[test]
fn collapsed_borders_are_resolved_once_from_layout_boxes() {
    let (mut tree, ids) = grid();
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
    let snapshot = tree.snapshot().expect("snapshot");

    for id in ids {
        assert_eq!(
            snapshot.item(id).expect("cell").border,
            brul_gui::Border::empty()
        );
    }
    let segments: Vec<_> = snapshot
        .items
        .iter()
        .filter(|item| item.is_segment())
        .collect();
    assert!(!segments.is_empty());
    assert!(segments.iter().all(|item| item.owner == segments[0].owner));

    let mut commands = Vec::new();
    draw_commands(snapshot, &Dirty::all(), &mut engine, 1.0, &mut commands);
    let rects = shapes(&commands);
    assert!(!rects.is_empty());
    assert_eq!(
        rects
            .iter()
            .filter(|rect| rect.y == 20 && rect.height == 1 && rect.x == 0 && rect.width == 80)
            .count(),
        1
    );
    for (index, left) in rects.iter().enumerate() {
        for right in rects.iter().skip(index + 1) {
            let overlap = left.x < right.x + right.width as i32
                && right.x < left.x + left.width as i32
                && left.y < right.y + right.height as i32
                && right.y < left.y + left.height as i32;
            assert!(!overlap, "overlapping border segments: {left:?}, {right:?}");
        }
    }
}

#[test]
fn collapsed_borders_follow_hover_changes() {
    let (mut tree, ids) = grid();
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
    tree.set_hovered(ids[0], true);
    let snapshot = tree.snapshot().expect("snapshot");
    assert!(
        snapshot
            .items
            .iter()
            .filter_map(|item| item.segment)
            .any(|segment| segment.color == HOVER)
    );
}

#[test]
fn visual_scroll_moves_hit_test_without_relayout() {
    let mut rows = Vec::new();
    for row in 0..10 {
        rows.push(
            Widget::text(format!("row {row}"))
                .with_id(WidgetId::new(row + 1))
                .with_layout(LayoutStyle {
                    width: Dimension::Px(80),
                    height: Dimension::Px(20),
                    ..LayoutStyle::default()
                }),
        );
    }
    let list = Widget::column(rows)
        .with_id(WidgetId::new(999))
        .with_layout(LayoutStyle {
            width: Dimension::Px(80),
            height: Dimension::Px(60),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            scroll: true,
            ..WidgetStyle::default()
        }));
    let mut tree = WidgetTree::new(list);
    let mut engine = TextEngine::new();
    tree.layout(
        &mut engine,
        Size {
            width: 80,
            height: 60,
        },
        1.0,
    )
    .expect("layout");
    assert_eq!(tree.hit(10, 10).expect("hit"), Some(WidgetId::new(1)));

    assert!(tree.scroll_by(WidgetId::new(999), 40));
    let snapshot = tree.snapshot().expect("snapshot");
    assert_eq!(snapshot.item(WidgetId::new(1)).expect("first").y, -40);
    assert_eq!(tree.hit(10, 10).expect("hit"), Some(WidgetId::new(3)));
}
