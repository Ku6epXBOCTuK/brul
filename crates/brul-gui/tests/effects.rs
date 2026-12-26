use std::time::Duration;

use brul_gui::{EffectSpec, Size, TextEngine, Widget, WidgetId, WidgetTree};

fn effect(animated: bool) -> EffectSpec {
    EffectSpec {
        name: "cover",
        params: [[0.0; 4]; 16],
        animated,
    }
}

#[test]
fn effect_reaches_the_snapshot() {
    let child = Widget::column(Vec::new()).effect(effect(false));
    let mut tree = WidgetTree::new(Widget::column(vec![child]));
    let mut engine = TextEngine::new();
    tree.layout(
        &mut engine,
        Size {
            width: 16,
            height: 16,
        },
        1.0,
    )
    .expect("layout");

    let snapshot = tree.snapshot().expect("snapshot");
    assert_eq!(snapshot.items.len(), 2);
    assert_eq!(
        snapshot.items[1].effect.as_ref().map(|e| e.name),
        Some("cover")
    );
    assert_eq!(snapshot.items[0].effect, None);
}

#[test]
fn clock_advances_without_dirtying_the_snapshot() {
    let child = Widget::column(Vec::new()).effect(effect(true));
    let mut tree = WidgetTree::new(Widget::column(vec![child]));

    assert!(tree.animating());
    assert!(tree.take_dirty().is_full());
    assert!(!tree.advance(Duration::from_millis(16)));
    assert!(tree.take_dirty().is_empty());
    assert!(tree.animating());
}

#[test]
fn turning_off_an_animated_effect_stops_animating() {
    let child = Widget::column(Vec::new()).effect(effect(true));
    let id = child.id();
    let root = Widget::column(vec![child]);
    let root_id = root.id();
    let mut tree = WidgetTree::new(root);

    assert!(tree.animating());
    assert!(tree.set_effect(id, effect(false)));
    assert!(!tree.animating());
    assert!(tree.replace_children(root_id, 0, 1, vec![]));
    assert!(!tree.animating());
}

#[test]
fn removing_an_animated_effect_node_stops_animating() {
    let child = Widget::column(Vec::new()).effect(effect(true));
    let root = Widget::column(vec![child]);
    let root_id = root.id();
    let mut tree = WidgetTree::new(root);

    assert!(tree.animating());
    assert!(tree.replace_children(root_id, 0, 1, vec![]));
    assert!(!tree.animating());
}

#[test]
fn reconciliation_updates_visual_animation_state() {
    let id = WidgetId::new(7);
    let child = || Widget::column(Vec::new()).with_id(id).effect(effect(true));
    let root = Widget::column(vec![child()]);
    let root_id = root.id();
    let mut tree = WidgetTree::new(root);

    assert!(tree.animating());
    assert!(tree.replace_all_children(
        root_id,
        vec![Widget::column(Vec::new()).with_id(id).effect(effect(false))]
    ));
    assert!(!tree.animating());
    assert!(tree.replace_all_children(root_id, vec![child()]));
    assert!(tree.animating());
}
