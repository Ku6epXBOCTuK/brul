use brul_gui::{
    BorderMode, Color, Dimension, Dirty, Frame, LayoutStyle, Paint, Scene, Size, StyleSet,
    StyleState, TextEngine, Widget, WidgetId, WidgetStyle, WidgetStylePatch, WidgetTree,
};

const SIZE: Size = Size {
    width: 80,
    height: 60,
};

const LIST: WidgetId = WidgetId::new(999);

fn rendered(snapshot: &Scene, engine: &mut TextEngine) -> Vec<u8> {
    let mut frame = Frame::new(SIZE.width, SIZE.height);
    frame.paint(snapshot, engine, &Dirty::all(), 1.0);
    frame.pixels().to_vec()
}

fn scroll_list() -> (WidgetTree, Vec<WidgetId>, TextEngine) {
    let ids: Vec<WidgetId> = (1..=10).map(WidgetId::new).collect();
    let rows = ids
        .iter()
        .enumerate()
        .map(|(index, &id)| {
            Widget::text(format!("row {index}"))
                .with_id(id)
                .focusable(true)
                .with_layout(LayoutStyle {
                    width: Dimension::Px(80),
                    height: Dimension::Px(20),
                    ..LayoutStyle::default()
                })
                .with_styles(StyleSet::new(WidgetStyle::default()).with(
                    StyleState::Focused,
                    WidgetStylePatch {
                        background: Some(Paint::Color(Color::rgb(20, 40, 60))),
                        ..WidgetStylePatch::default()
                    },
                ))
        })
        .collect();
    let list = Widget::column(rows)
        .with_id(LIST)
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
    tree.layout(&mut engine, SIZE, 1.0).expect("layout");
    (tree, ids, engine)
}

#[test]
fn visual_scroll_keeps_layout_and_matches_a_fresh_frame() {
    let (mut tree, ids, mut engine) = scroll_list();
    tree.take_dirty();
    assert!(tree.scroll_by(LIST, 40));
    let incremental = tree.snapshot().expect("snapshot").clone();
    let dirty = tree.take_dirty();
    assert!(
        dirty.geometry().next().is_some() && dirty.visual().next().is_none() && !dirty.is_full(),
        "expected a geometry-only frame, got {dirty:?}"
    );

    assert!(tree.set_visible(ids[0], false));
    assert!(tree.set_visible(ids[0], true));
    let full = tree.snapshot().expect("snapshot").clone();

    assert_eq!(
        rendered(&incremental, &mut engine),
        rendered(&full, &mut engine)
    );
}

#[test]
fn focus_change_marks_only_the_focused_widget() {
    let (mut tree, ids, engine) = scroll_list();
    tree.take_dirty();
    assert!(tree.set_focused(Some(ids[2])));
    let snapshot = tree.snapshot().expect("snapshot").clone();
    let dirty = tree.take_dirty();
    assert_eq!(dirty.visual().collect::<Vec<_>>(), vec![ids[2]]);
    assert!(dirty.geometry().next().is_none());

    assert!(tree.set_focused(Some(ids[3])));
    let snapshot_after = tree.snapshot().expect("snapshot").clone();
    assert!(!snapshot_after.item(ids[2]).expect("previous").state.focused);
    assert!(snapshot_after.item(ids[3]).expect("next").state.focused);
    assert_eq!(
        snapshot.item(ids[1]).expect("unrelated").style,
        snapshot_after.item(ids[1]).expect("unrelated").style
    );
    assert_ne!(
        snapshot.item(ids[2]).expect("previous").style,
        snapshot_after.item(ids[2]).expect("previous").style
    );
    assert_ne!(
        snapshot.item(ids[3]).expect("next").style,
        snapshot_after.item(ids[3]).expect("next").style
    );
    let _ = engine;
}

#[test]
fn replace_all_children_reuses_nodes_for_paint_changes() {
    let ids = [WidgetId::new(1), WidgetId::new(2)];
    let root_id = WidgetId::new(100);
    let cell = |id, color| {
        Widget::column(Vec::new())
            .with_id(id)
            .with_layout(LayoutStyle {
                width: Dimension::Px(40),
                height: Dimension::Px(20),
                ..LayoutStyle::default()
            })
            .with_styles(
                StyleSet::new(WidgetStyle {
                    background: Paint::Color(color),
                    ..WidgetStyle::default()
                })
                .with(
                    StyleState::Hovered,
                    WidgetStylePatch {
                        background: Some(Paint::Color(Color::rgb(0, 0, 255))),
                        ..WidgetStylePatch::default()
                    },
                ),
            )
    };
    let red = Color::rgb(255, 0, 0);
    let green = Color::rgb(0, 255, 0);
    let mut tree = WidgetTree::new(
        Widget::column(vec![cell(ids[0], red), cell(ids[1], green)]).with_id(root_id),
    );
    let mut engine = TextEngine::new();
    tree.layout(&mut engine, SIZE, 1.0).expect("layout");
    tree.take_dirty();
    let before = tree.snapshot().expect("snapshot").clone();

    let updated = Widget::column(vec![cell(ids[0], green), cell(ids[1], green)]).with_id(root_id);
    assert!(tree.replace_all_children(root_id, updated.into_children()));
    assert_eq!(tree.take_dirty().visual().collect::<Vec<_>>(), vec![ids[0]]);
    let incremental = tree.snapshot().expect("snapshot").clone();
    assert_eq!(
        before.item(ids[1]).expect("unchanged").style,
        incremental.item(ids[1]).expect("unchanged").style
    );
    assert_ne!(
        before.item(ids[0]).expect("changed").style,
        incremental.item(ids[0]).expect("changed").style
    );

    let mut fresh = WidgetTree::new(
        Widget::column(vec![cell(ids[0], green), cell(ids[1], green)]).with_id(root_id),
    );
    fresh.layout(&mut engine, SIZE, 1.0).expect("layout");
    let full = fresh.snapshot().expect("snapshot").clone();
    assert_eq!(
        rendered(&incremental, &mut engine),
        rendered(&full, &mut engine)
    );

    let reordered = Widget::column(vec![cell(ids[1], green), cell(ids[0], green)]).with_id(root_id);
    assert!(tree.replace_all_children(root_id, reordered.into_children()));
    assert_eq!(tree.take_dirty(), Dirty::all());
    assert!(tree.contains(ids[0]));
    assert!(tree.contains(ids[1]));
    tree.layout(&mut engine, SIZE, 1.0).expect("layout");
    let snapshot = tree.snapshot().expect("snapshot");
    assert!(snapshot.item(ids[1]).expect("second").y < snapshot.item(ids[0]).expect("first").y);
}

#[test]
fn grid_lines_follow_visual_scroll_without_relayout() {
    let color = Color::rgba(84, 105, 140, 180);
    let cell = |id: u32, width: u32| {
        Widget::text("x")
            .with_id(WidgetId::new(id))
            .with_layout(LayoutStyle {
                width: Dimension::Px(width),
                height: Dimension::Px(20),
                ..LayoutStyle::default()
            })
    };
    let mut cells = Vec::new();
    for row in 0..4 {
        cells.push(cell(row * 2 + 1, 7));
        cells.push(cell(row * 2 + 2, 3));
    }
    let list = Widget::row(cells)
        .with_id(LIST)
        .with_border_mode(BorderMode::GridLines)
        .with_layout(LayoutStyle {
            width: Dimension::Px(10),
            height: Dimension::Px(60),
            display: brul_gui::Display::Grid,
            grid_template_columns: vec![brul_gui::TrackSize::Px(7.0), brul_gui::TrackSize::Px(3.0)],
            grid_template_rows: vec![brul_gui::TrackSize::Px(20.0); 4],
            grid_line_width: 1,
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            scroll: true,
            grid_line_color: color,
            ..WidgetStyle::default()
        }));
    let mut tree = WidgetTree::new(list);
    let mut engine = TextEngine::new();
    tree.layout(&mut engine, SIZE, 1.0).expect("layout");
    tree.take_dirty();
    assert!(tree.scroll_by(LIST, 20));
    let incremental = tree.snapshot().expect("snapshot").clone();
    let dirty = tree.take_dirty();
    assert!(
        dirty.geometry().next().is_some() && dirty.visual().next().is_none() && !dirty.is_full(),
        "expected a geometry-only frame, got {dirty:?}"
    );

    assert!(tree.set_visible(WidgetId::new(1), false));
    assert!(tree.set_visible(WidgetId::new(1), true));
    let full = tree.snapshot().expect("snapshot").clone();
    assert_eq!(
        rendered(&incremental, &mut engine),
        rendered(&full, &mut engine)
    );
}
