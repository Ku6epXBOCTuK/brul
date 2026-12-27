use super::*;
use crate::{
    BorderColors, BorderMode, BorderWidths, Color, Dimension, Display, LayoutStyle, Size, StyleSet,
    TextEngine, TrackSize, VerticalAlign, Widget, WidgetId, WidgetStyle, WidgetTree,
};

fn text_snapshot() -> Scene {
    let root = Widget::column(vec![Widget::text("ab")]);
    let mut engine = TextEngine::new();
    let mut tree = WidgetTree::new(root);
    tree.layout(
        &mut engine,
        Size {
            width: 120,
            height: 80,
        },
        1.0,
    )
    .expect("layout");
    tree.snapshot().expect("snapshot").clone()
}

fn text_node(snapshot: &mut Scene) -> &mut SceneItem {
    snapshot.items.last_mut().expect("text")
}

fn draw(snapshot: &Scene, dirty: &Dirty) -> Vec<DrawCommand> {
    let mut engine = TextEngine::new();
    let mut positions = Vec::new();
    let mut commands = Vec::new();
    draw_commands(
        snapshot,
        dirty,
        &mut engine,
        1.0,
        &mut positions,
        &mut commands,
    );
    commands
}

#[test]
fn vertical_align_offsets_glyphs() {
    let mut snapshot = text_snapshot();
    let node = text_node(&mut snapshot);
    node.content_x = 5;
    node.content_y = 7;
    node.content_height = 40;
    node.style.vertical_align = VerticalAlign::Center;
    let SnapshotContent::Text { layout: Some(text) } = &node.content else {
        panic!("text layout");
    };
    let first = text.glyphs[0];
    let height = text.size.height;

    let commands = draw(&snapshot, &Dirty::all());

    let offset = VerticalAlign::Center.offset(40, height) as i32;
    let glyph = commands
        .iter()
        .find_map(|command| match command {
            DrawCommand::Glyph(glyph) => Some(*glyph),
            _ => None,
        })
        .expect("glyph");
    assert_eq!((glyph.x, glyph.y), (5 + first.x, 7 + first.y + offset));
}

#[test]
fn dirty_limits_commands_to_the_listed_node() {
    let snapshot = text_snapshot();
    let first = snapshot.items[0].id;
    let dirty = Dirty::from_ids(vec![first]);

    let commands = draw(&snapshot, &dirty);

    assert!(commands.iter().all(|command| command.item() == 0));
}

fn segment_snapshot() -> Scene {
    let root = Widget::row(vec![
        Widget::text("a").with_id(WidgetId::new(101)),
        Widget::text("b").with_id(WidgetId::new(102)),
    ])
    .with_id(WidgetId::new(100))
    .with_border_mode(BorderMode::GridLines)
    .with_layout(LayoutStyle {
        width: Dimension::Px(80),
        height: Dimension::Px(40),
        display: Display::Grid,
        grid_template_columns: vec![TrackSize::Px(40.0); 2],
        grid_template_rows: vec![TrackSize::Px(40.0); 1],
        border_width: BorderWidths::all(1),
        grid_line_width: 1,
        ..LayoutStyle::default()
    })
    .with_styles(StyleSet::new(WidgetStyle {
        border: BorderColors::all(Color::rgb(84, 105, 140)),
        grid_line_color: Color::rgb(220, 60, 40),
        ..WidgetStyle::default()
    }));
    let mut engine = TextEngine::new();
    let mut tree = WidgetTree::new(root);
    tree.layout(
        &mut engine,
        Size {
            width: 120,
            height: 80,
        },
        1.0,
    )
    .expect("layout");
    tree.snapshot().expect("snapshot").clone()
}

#[test]
fn dirty_commands_match_the_full_subsequence_with_segments() {
    let scene = segment_snapshot();
    assert!(scene.items.iter().any(|item| item.segment.is_some()));
    let full = draw(&scene, &Dirty::all());
    let mut dirty = Dirty::default();
    dirty.extend_geometry([WidgetId::new(100), WidgetId::new(100)]);
    dirty.extend_visual([WidgetId::new(101), WidgetId::new(101)]);

    let patch = draw(&scene, &dirty);

    let expected: Vec<_> = full
        .iter()
        .filter(|command| {
            let item = &scene.items[command.item()];
            dirty.contains(item.id) || dirty.contains(item.owner)
        })
        .map(|command| {
            (
                command.item(),
                command.clip(),
                std::mem::discriminant(command),
            )
        })
        .collect();
    let actual: Vec<_> = patch
        .iter()
        .map(|command| {
            (
                command.item(),
                command.clip(),
                std::mem::discriminant(command),
            )
        })
        .collect();
    assert_eq!(actual, expected);
    assert!(!patch.is_empty());
    assert!(patch.len() < full.len());
}

#[test]
fn dirty_ids_deduplicate_and_check_membership() {
    let first = WidgetId::new(10);
    let second = WidgetId::new(20);
    let mut dirty = Dirty::from_ids([second, first, second, first]);

    assert_eq!(dirty.visual().count(), 2);
    assert!(dirty.contains(first));
    assert!(dirty.contains(second));
    assert!(!dirty.contains(WidgetId::new(30)));
    assert!(!dirty.is_full());
    assert!(!dirty.is_clock());

    dirty.clear();
    assert!(dirty.is_empty());
    assert!(!dirty.contains(first));
}

#[test]
fn image_tint_is_resolved_once() {
    let texture = Texture::from_rgba(1, 1, &[255, 255, 255, 255])
        .expect("texture")
        .with_tint(Color::rgb(10, 20, 30));
    let mut snapshot = text_snapshot();
    let node = text_node(&mut snapshot);
    node.content_width = 4;
    node.content_height = 5;
    node.style.tint = Some(Color::rgb(40, 50, 60));
    node.content = SnapshotContent::Image {
        image: Image::from(texture),
    };

    let commands = draw(&snapshot, &Dirty::all());

    let image = commands
        .iter()
        .find_map(|command| match command {
            DrawCommand::Image(image) => Some(image),
            _ => None,
        })
        .expect("image");
    assert_eq!(
        image.tint,
        Some(Color::rgb(10, 20, 30).multiply(Color::rgb(40, 50, 60)))
    );
}
