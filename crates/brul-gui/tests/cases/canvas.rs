use std::rc::Rc;
use std::time::Duration;

use brul_gui::{
    CanvasPainter, CanvasSpec, CaretArea, Color, Dimension, Dirty, DrawCommand, LayoutStyle,
    PaintCommand, PaintCtx, PaintGlyph, PaintRect, Size, SnapshotContent, StyleSet, TextEngine,
    TextStyle, Widget, WidgetStyle, WidgetTree, draw_commands,
};

struct ShapingPainter;

impl CanvasPainter for ShapingPainter {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
        let layout = ctx
            .layout("ab", &TextStyle::new(16.0), None)
            .expect("paint context shaper");
        layout
            .glyphs
            .iter()
            .map(|glyph| {
                PaintCommand::Glyph(PaintGlyph {
                    x: ctx.rect().x + glyph.x,
                    y: ctx.rect().y + glyph.y,
                    slot: glyph.slot,
                    tint: None,
                })
            })
            .collect()
    }
}

struct Probe;

impl CanvasPainter for Probe {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
        let rect = ctx.rect();
        vec![PaintCommand::Rect(PaintRect {
            rect: [rect.x, rect.y, rect.width as i32, rect.height as i32],
            color: Color::rgb(255, 0, 0),
        })]
    }
}

fn canvas(spec: CanvasSpec, opacity: f32) -> Widget {
    Widget::canvas(spec)
        .with_layout(LayoutStyle {
            width: Dimension::Px(32),
            height: Dimension::Px(24),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(WidgetStyle {
            opacity,
            ..WidgetStyle::default()
        }))
}

fn tree(root: Widget) -> WidgetTree {
    let mut engine = TextEngine::new();
    let mut tree = WidgetTree::new(root);
    tree.layout(
        &mut engine,
        Size {
            width: 64,
            height: 64,
        },
        1.0,
    )
    .expect("layout");
    tree.take_dirty();
    tree
}

fn draw(snapshot: &brul_gui::WidgetSnapshot, dirty: &Dirty) -> Vec<DrawCommand> {
    let mut engine = TextEngine::new();
    let mut commands = Vec::new();
    draw_commands(snapshot, dirty, &mut engine, 1.0, &mut commands);
    commands
}

#[test]
fn painter_commands_get_node_index_and_opacity() {
    let canvas = canvas(CanvasSpec::new(), 0.5);
    let id = canvas.id();
    let mut tree = tree(Widget::column(vec![canvas]));
    tree.set_painter(id, Rc::new(Probe));

    let snapshot = tree.snapshot().expect("snapshot");
    let commands = draw(snapshot, &Dirty::all());

    match commands.as_slice() {
        [DrawCommand::Rect(command)] => {
            assert_eq!(command.node, 1);
            assert_eq!(command.rect, [0, 0, 32, 24]);
            assert_eq!(command.color, Color::rgb(255, 0, 0));
            assert_eq!(command.opacity, 0.5);
        }
        other => panic!("expected one canvas rect, got {} commands", other.len()),
    }
}

#[test]
fn a_painter_can_shape_text_through_the_paint_context() {
    let canvas = canvas(CanvasSpec::new(), 1.0);
    let id = canvas.id();
    let mut tree = tree(Widget::column(vec![canvas]));
    tree.set_painter(id, Rc::new(ShapingPainter));

    let snapshot = tree.snapshot().expect("snapshot");
    let commands = draw(snapshot, &Dirty::all());
    assert_eq!(commands.len(), 2);
    assert!(
        commands
            .iter()
            .all(|command| matches!(command, DrawCommand::Glyph(_)))
    );
}

#[test]
fn canvas_clips_painter_output_to_content() {
    let canvas = canvas(CanvasSpec::new(), 1.0);
    let id = canvas.id();
    let mut tree = tree(Widget::column(vec![canvas]));
    tree.set_painter(id, Rc::new(Probe));

    let snapshot = tree.snapshot().expect("snapshot");
    let node = snapshot
        .nodes
        .iter()
        .find(|node| node.id == id)
        .expect("canvas");
    assert_eq!(node.clips.len(), 1);
    assert!(matches!(
        node.content,
        SnapshotContent::Canvas { painter: Some(_) }
    ));
}

#[test]
fn painted_canvas_is_dirty_only_when_marked() {
    let canvas = canvas(CanvasSpec::new(), 1.0);
    let id = canvas.id();
    let mut tree = tree(Widget::column(vec![canvas]));
    tree.set_painter(id, Rc::new(Probe));
    let dirty = tree.take_dirty();
    assert!(!dirty.full);
    assert!(dirty.ids.contains(&id));

    let snapshot = tree.snapshot().expect("snapshot");
    let commands = draw(
        snapshot,
        &Dirty {
            full: false,
            ids: Vec::new(),
        },
    );
    assert!(commands.is_empty());

    let commands = draw(
        snapshot,
        &Dirty {
            full: false,
            ids: vec![id],
        },
    );
    assert!(matches!(commands.as_slice(), [DrawCommand::Rect(_)]));
}

#[test]
fn removing_painter_drops_canvas_commands() {
    let canvas = canvas(CanvasSpec::new(), 1.0);
    let id = canvas.id();
    let mut tree = tree(Widget::column(vec![canvas]));
    tree.set_painter(id, Rc::new(Probe));
    let snapshot = tree.snapshot().expect("snapshot");
    let commands = draw(snapshot, &Dirty::all());
    assert!(!commands.is_empty());

    tree.remove_painter(id);
    let snapshot = tree.snapshot().expect("snapshot");
    let commands = draw(snapshot, &Dirty::all());
    assert!(commands.is_empty());
}

#[test]
fn replacing_a_painter_does_not_remove_the_new_one_when_the_old_guard_drops() {
    let canvas = canvas(CanvasSpec::new(), 1.0);
    let id = canvas.id();
    let mut tree = tree(Widget::column(vec![canvas]));
    let first = tree.set_painter(id, Rc::new(Probe));
    let second = tree.set_painter(id, Rc::new(ShapingPainter));

    tree.remove_painter_token(id, first);
    let snapshot = tree.snapshot().expect("snapshot");
    let commands = draw(snapshot, &Dirty::all());
    assert_eq!(commands.len(), 2);
    assert!(
        commands
            .iter()
            .all(|command| matches!(command, DrawCommand::Glyph(_)))
    );

    tree.remove_painter_token(id, second);
    let snapshot = tree.snapshot().expect("snapshot");
    assert!(draw(snapshot, &Dirty::all()).is_empty());
}

#[test]
fn a_focusable_canvas_can_report_its_own_ime_caret_area() {
    let canvas = canvas(CanvasSpec::new(), 1.0).focusable(true);
    let id = canvas.id();
    let mut tree = tree(Widget::column(vec![canvas]));
    let area = CaretArea {
        x: 3,
        y: 4,
        width: 1,
        height: 18,
    };
    assert!(tree.caret_area().is_none());
    assert!(tree.set_ime_caret_area(id, Some(area)));
    assert!(tree.caret_area().is_none());

    assert!(tree.set_focused(Some(id)));
    assert_eq!(tree.caret_area(), Some(area));
    assert_eq!(tree.ime_caret_area(id), Some(area));

    assert!(tree.set_ime_caret_area(id, None));
    assert!(tree.caret_area().is_none());
}

#[test]
fn replacing_the_root_drops_registered_ime_areas() {
    let canvas = canvas(CanvasSpec::new(), 1.0);
    let id = canvas.id();
    let mut tree = tree(Widget::column(vec![canvas]));
    assert!(tree.set_ime_caret_area(
        id,
        Some(CaretArea {
            x: 1,
            y: 2,
            width: 1,
            height: 3,
        })
    ));

    tree.replace_root(Widget::text("replacement"));

    assert!(tree.ime_caret_area(id).is_none());
    assert!(tree.caret_area().is_none());
}

#[test]
fn animated_canvas_keeps_frames() {
    let canvas_widget = canvas(CanvasSpec::new().animated(true), 1.0);
    let id = canvas_widget.id();
    let mut canvas_tree = tree(Widget::column(vec![canvas_widget]));
    assert!(canvas_tree.animating());
    assert!(canvas_tree.advance(Duration::from_millis(16)));
    assert!(canvas_tree.take_dirty().ids.contains(&id));

    let plain = canvas(CanvasSpec::new(), 1.0);
    let plain_tree = tree(Widget::column(vec![plain]));
    assert!(!plain_tree.animating());
}
