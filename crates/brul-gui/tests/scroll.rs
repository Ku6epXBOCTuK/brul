use brul_gui::{
    Dimension, LayoutStyle, Size, StyleSet, TextEngine, Widget, WidgetStyle, WidgetTree,
};

fn laid_out(root: Widget, viewport: Size) -> WidgetTree {
    let mut tree = WidgetTree::new(root);
    let mut engine = TextEngine::new();
    tree.layout(&mut engine, viewport, 1.0).expect("layout");
    tree
}

fn viewport_style() -> StyleSet {
    StyleSet::new(WidgetStyle {
        clip: true,
        scroll: true,
        ..WidgetStyle::default()
    })
}

#[test]
fn a_virtual_extent_reaches_the_last_row_without_children_for_every_row() {
    const ROW_HEIGHT: u32 = 34;
    const ROWS: u32 = 100_000;
    const SLOTS: usize = 14;
    const VIEWPORT_HEIGHT: u32 = 424;

    let slots: Vec<Widget> = (0..SLOTS)
        .map(|_| {
            Widget::text("").with_layout(LayoutStyle {
                height: Dimension::Px(ROW_HEIGHT),
                ..LayoutStyle::default()
            })
        })
        .collect();
    let viewport = Widget::column(slots)
        .with_layout(LayoutStyle {
            width: Dimension::Px(976),
            height: Dimension::Px(VIEWPORT_HEIGHT),
            ..LayoutStyle::default()
        })
        .with_styles(viewport_style());
    let id = viewport.id();
    let mut tree = laid_out(
        viewport,
        Size {
            width: 1000,
            height: 700,
        },
    );

    assert!(tree.scrollable(id));
    assert!(tree.set_scroll_extent(id, Some(ROWS * ROW_HEIGHT)));
    assert_eq!(tree.scroll_offset(id), 0);

    let max = ROWS * ROW_HEIGHT - VIEWPORT_HEIGHT;
    assert!(tree.scroll_by(id, max as i32 + 1000));
    assert_eq!(tree.scroll_offset(id), max as i32);
    assert!(!tree.scroll_by(id, 1000));
    assert_eq!(tree.scroll_offset(id), max as i32);

    assert!(tree.set_scroll_extent(id, Some(200 * ROW_HEIGHT)));
    assert_eq!(
        tree.scroll_offset(id),
        200 * ROW_HEIGHT as i32 - VIEWPORT_HEIGHT as i32
    );
}

#[test]
fn a_non_scrollable_widget_rejects_virtual_extent_and_scroll() {
    let text = Widget::text("plain");
    let id = text.id();
    let mut tree = laid_out(
        text,
        Size {
            width: 100,
            height: 100,
        },
    );

    assert!(!tree.scrollable(id));
    assert!(!tree.set_scroll_extent(id, Some(1000)));
    assert!(!tree.scroll_by(id, 10));
    assert_eq!(tree.scroll_offset(id), 0);
}
