use super::*;
use crate::{Size, TextEngine, VerticalAlign, Widget, WidgetTree};

fn text_snapshot() -> WidgetSnapshot {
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

fn text_node(snapshot: &mut WidgetSnapshot) -> &mut WidgetSnapshotNode {
    snapshot.nodes.last_mut().expect("text")
}

fn draw(snapshot: &WidgetSnapshot, dirty: &Dirty) -> Vec<DrawCommand> {
    let mut engine = TextEngine::new();
    let mut commands = Vec::new();
    draw_commands(snapshot, dirty, &mut engine, 1.0, &mut commands);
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
    let first = snapshot.nodes[0].id;
    let dirty = Dirty {
        full: false,
        ids: vec![first],
    };

    let commands = draw(&snapshot, &dirty);

    assert!(commands.iter().all(|command| match command {
        DrawCommand::Shape(shape) => shape.node == 0,
        DrawCommand::Glyph(glyph) => glyph.node == 0,
        DrawCommand::Rect(rect) => rect.node == 0,
        DrawCommand::Image(image) => image.node == 0,
    }));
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
