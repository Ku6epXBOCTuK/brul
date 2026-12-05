use brul_gui::{
    Dimension, EditBuffer, ImeApplyOutcome, ImeKind, KeyCode, KeyModifiers, KeyPress, LayoutStyle,
    LineBreakMode, PhysicalKeyCode, RawEvent, RawUiEvent, Size, TextEngine, Widget, WidgetTree,
    apply_ime, normalize_paste,
};

fn fixed(width: u32, height: u32) -> LayoutStyle {
    LayoutStyle {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
        ..LayoutStyle::default()
    }
}

fn laid_out(root: Widget) -> WidgetTree {
    let mut tree = WidgetTree::new(root);
    let mut engine = TextEngine::new();
    tree.layout(
        &mut engine,
        Size {
            width: 100,
            height: 100,
        },
        1.0,
    )
    .expect("layout");
    tree
}

#[test]
fn a_key_press_without_a_focused_field_still_reaches_the_window() {
    let plain = Widget::text("x").with_layout(fixed(40, 20));
    let mut tree = laid_out(Widget::column(vec![plain]).with_layout(fixed(100, 40)));

    assert_eq!(
        tree.raw_key("a"),
        vec![
            RawUiEvent::window(RawEvent::key(KeyPress::from("a"), KeyModifiers::default(),)).into()
        ]
    );
}

#[test]
fn a_physical_code_reaches_the_window_event() {
    let plain = Widget::text("x").with_layout(fixed(40, 20));
    let mut tree = laid_out(Widget::column(vec![plain]).with_layout(fixed(100, 40)));
    let key = KeyPress {
        code: KeyCode::Character("q".to_owned()),
        physical: Some(PhysicalKeyCode::KeyQ),
    };

    assert_eq!(
        tree.raw_key(key.clone()),
        vec![RawUiEvent::window(RawEvent::key(key, KeyModifiers::default())).into()]
    );
}

#[test]
fn text_layout_is_available_for_text_elements() {
    let text = Widget::text("hello").with_layout(fixed(80, 20));
    let id = text.id();
    let tree = laid_out(Widget::column(vec![text]).with_layout(fixed(100, 40)));
    let layout = tree.text_layout(id).expect("layout");
    assert!(layout.size.height > 0);
}

#[test]
fn caret_at_pixel_works_for_text_elements() {
    let text = Widget::text("hello").with_layout(fixed(80, 20));
    let id = text.id();
    let tree = laid_out(Widget::column(vec![text]).with_layout(fixed(100, 40)));
    let caret = tree.caret_at_pixel(id, 0, 0).expect("caret");
    assert_eq!(caret, 0);
    let end = tree.caret_at_pixel(id, 1000, 0).expect("caret");
    assert_eq!(end, "hello".len());
}

#[test]
fn caret_area_at_works_for_text_elements() {
    let text = Widget::text("hello").with_layout(fixed(80, 20));
    let id = text.id();
    let tree = laid_out(Widget::column(vec![text]).with_layout(fixed(100, 40)));
    let area = tree.caret_area_at(id, 0).expect("caret area");
    assert!(area.height >= 1);
}

#[test]
fn line_navigation_works_for_text_elements() {
    let text = Widget::text("ab\ncd").with_layout(fixed(80, 40));
    let id = text.id();
    let tree = laid_out(Widget::column(vec![text]).with_layout(fixed(100, 60)));
    assert_eq!(tree.line_start(id, 4), Some(3));
    assert_eq!(tree.line_end(id, 0), Some(2));
}

#[test]
fn external_buffer_can_drive_geometry_without_input_content() {
    let text = Widget::text("hello").with_layout(fixed(80, 20));
    let id = text.id();
    let tree = laid_out(Widget::column(vec![text]).with_layout(fixed(100, 40)));

    let mut buffer = EditBuffer::from_text("hello");
    buffer.set_caret(2);
    buffer.set_anchor(2);

    let layout = tree.text_layout(id).expect("layout");
    assert_eq!(layout.line_start(buffer.caret()), 0);
    assert_eq!(tree.caret_at_pixel(id, 0, 0), Some(0));
    assert!(tree.caret_area_at(id, buffer.caret()).is_some());

    let pasted = normalize_paste("a\r\nb", LineBreakMode::Strip);
    buffer.insert_replacing_selection(&pasted);
    assert_eq!(buffer.text(), "heabllo");

    let outcome = apply_ime(
        &mut buffer,
        &ImeKind::Commit("!".into()),
        LineBreakMode::Strip,
    );
    assert!(matches!(outcome, ImeApplyOutcome::TextChanged { .. }));
}
