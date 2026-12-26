use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use brul_gui::{ChildSpec, Widget, WidgetId, WidgetTree};
use brul_script::Value;

use crate::{RowInfo, RowKey};

pub fn apply_each(
    tree: &mut WidgetTree,
    parent: WidgetId,
    new_widget: Widget,
    new_rows: &[RowInfo],
) -> bool {
    let mut children: Vec<Option<Widget>> =
        new_widget.into_children().into_iter().map(Some).collect();
    let mut desired = Vec::with_capacity(new_rows.len());
    for row in new_rows {
        match row.fresh {
            Some(at) => {
                let Some(widget) = children.get_mut(at).and_then(Option::take) else {
                    return false;
                };
                desired.push(ChildSpec::New(Box::new(widget)));
            }
            None => desired.push(ChildSpec::Keep(row.widget)),
        }
    }
    tree.set_children_by_id(parent, desired)
}

pub struct RowMatcher<'a> {
    old: &'a [RowInfo],
    taken: Vec<bool>,
    keyed: HashMap<u64, Vec<usize>>,
}

impl<'a> RowMatcher<'a> {
    pub fn new(old: &'a [RowInfo]) -> Self {
        let mut keyed: HashMap<u64, Vec<usize>> = HashMap::new();
        for (index, row) in old.iter().enumerate() {
            if let RowKey::Explicit(key) = &row.key {
                keyed.entry(fingerprint(key)).or_default().push(index);
            }
        }
        Self {
            old,
            taken: vec![false; old.len()],
            keyed,
        }
    }

    pub fn take(&mut self, key: &RowKey, index: usize) -> Option<usize> {
        let RowKey::Explicit(key) = key else {
            if !self.taken.get(index).copied().unwrap_or(true)
                && self
                    .old
                    .get(index)
                    .is_some_and(|old| matches!(old.key, RowKey::Index(_)))
            {
                self.taken[index] = true;
                return Some(index);
            }
            return None;
        };

        let at = self
            .keyed
            .get(&fingerprint(key))?
            .iter()
            .copied()
            .find(|&at| {
                !self.taken[at] && matches!(&self.old[at].key, RowKey::Explicit(old) if old == key)
            })?;
        self.taken[at] = true;
        Some(at)
    }
}

fn fingerprint(key: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use brul_gui::{CaretArea, Direction, Dirty, Size, TextEngine, WidgetStyle};

    use crate::Value;

    fn child_ids(tree: &mut WidgetTree) -> Vec<WidgetId> {
        tree.snapshot()
            .expect("snapshot")
            .items
            .iter()
            .map(|item| item.id)
            .skip(1)
            .collect()
    }

    fn row(key: Option<Value>, item: &str, widget: WidgetId) -> RowInfo {
        RowInfo {
            key: key.map_or(RowKey::Index(0), RowKey::Explicit),
            item: Value::String(item.into()),
            widget,
            component: Rc::new(RefCell::new(crate::Component::new(
                crate::Reactive::new().handle(),
            ))),
            fresh: None,
        }
    }

    fn matched(old: &[RowInfo], keys: Vec<Option<Value>>, items: &[&str]) -> Vec<RowInfo> {
        let mut matcher = RowMatcher::new(old);
        keys.into_iter()
            .enumerate()
            .map(|(index, key)| {
                let key = key.map_or(RowKey::Index(index), RowKey::Explicit);
                let reuse = matcher.take(&key, index);
                let mut info = row(
                    match key {
                        RowKey::Explicit(value) => Some(value),
                        RowKey::Index(_) => None,
                    },
                    items[index],
                    WidgetId::new(100 + index as u32),
                );
                if let Some(at) = reuse {
                    info.widget = old[at].widget;
                    info.component = old[at].component.clone();
                } else {
                    info.fresh = Some(index);
                }
                info
            })
            .collect()
    }

    #[test]
    fn apply_each_keeps_live_nodes_for_reused_rows() {
        let first_id = WidgetId::new(1);
        let first = Widget::text("a").with_id(first_id).focusable(true);
        let parent_id = WidgetId::new(100);
        let root = Widget::view(Direction::Column, vec![first]).with_id(parent_id);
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
        tree.set_focused(Some(first_id));
        tree.set_hovered(first_id, true);
        tree.set_ime_caret_area(
            first_id,
            Some(CaretArea {
                x: 0,
                y: 0,
                width: 4,
                height: 10,
            }),
        );
        let before = tree.ime_caret_area(first_id);
        let _ = tree.take_dirty();

        let old = [row(None, "a", first_id)];
        let new = matched(&old, vec![None], &["b"]);
        assert_eq!(new[0].widget, first_id);
        assert_eq!(new[0].fresh, None);
        assert!(apply_each(
            &mut tree,
            parent_id,
            Widget::view(Direction::Column, Vec::new()),
            &new
        ));

        assert!(tree.take_dirty().is_empty());
        assert_eq!(tree.focused(), Some(first_id));
        assert!(tree.hovered(first_id));
        assert_eq!(tree.ime_caret_area(first_id), before);
    }

    #[test]
    fn apply_each_reorders_keyed_rows_without_rebuilding_them() {
        let first_id = WidgetId::new(1);
        let second_id = WidgetId::new(2);
        let root = Widget::view(
            Direction::Column,
            vec![
                Widget::text("a").with_id(first_id),
                Widget::text("b").with_id(second_id),
            ],
        )
        .with_id(WidgetId::new(100));
        let parent = root.id();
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
        let _ = tree.take_dirty();

        let old = [
            row(Some(Value::Number(1.0)), "a", first_id),
            row(Some(Value::Number(2.0)), "b", second_id),
        ];
        let new = matched(
            &old,
            vec![Some(Value::Number(2.0)), Some(Value::Number(1.0))],
            &["b", "a"],
        );
        assert!(apply_each(
            &mut tree,
            parent,
            Widget::view(Direction::Column, Vec::new()),
            &new
        ));
        assert_eq!(tree.take_dirty(), Dirty::all());
        assert_eq!(child_ids(&mut tree), vec![second_id, first_id]);
    }

    #[test]
    fn apply_each_inserts_fresh_rows_and_removes_absent_ones() {
        let first_id = WidgetId::new(1);
        let fresh_id = WidgetId::new(3);
        let root = Widget::view(Direction::Column, vec![Widget::text("a").with_id(first_id)])
            .with_id(WidgetId::new(100));
        let parent = root.id();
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
        let _ = tree.take_dirty();

        let old = [row(None, "a", first_id)];
        let mut new = matched(&old, vec![None, None], &["a", "b"]);
        new[1].widget = fresh_id;
        new[1].fresh = Some(0);
        assert!(apply_each(
            &mut tree,
            parent,
            Widget::view(Direction::Column, vec![Widget::text("b").with_id(fresh_id)]),
            &new
        ));
        assert_eq!(tree.take_dirty(), Dirty::all());
        tree.layout(
            &mut engine,
            Size {
                width: 100,
                height: 100,
            },
            1.0,
        )
        .expect("layout");
        assert_eq!(child_ids(&mut tree), vec![first_id, fresh_id]);

        let removed = matched(&old, Vec::new(), &[]);
        assert!(apply_each(
            &mut tree,
            parent,
            Widget::view(Direction::Column, Vec::new()),
            &removed
        ));
        assert_eq!(tree.take_dirty(), Dirty::all());
        tree.layout(
            &mut engine,
            Size {
                width: 100,
                height: 100,
            },
            1.0,
        )
        .expect("layout");
        assert!(child_ids(&mut tree).is_empty());
        assert!(!tree.contains(first_id));
        assert!(!tree.contains(fresh_id));
    }

    #[test]
    fn a_matcher_reuses_keyed_rows_when_their_items_change() {
        let old = [row(Some(Value::Number(1.0)), "a", WidgetId::new(1))];
        let mut matcher = RowMatcher::new(&old);
        let key = RowKey::Explicit(Value::Number(1.0));
        assert_eq!(matcher.take(&key, 0), Some(0));
    }

    #[test]
    fn a_matcher_reuses_unkeyed_rows_when_their_items_change() {
        let old = [row(None, "a", WidgetId::new(1))];
        let mut matcher = RowMatcher::new(&old);
        assert_eq!(matcher.take(&RowKey::Index(0), 0), Some(0));
        assert_eq!(matcher.take(&RowKey::Index(0), 0), None);
    }

    #[test]
    fn a_matcher_ignores_the_position_of_a_keyed_row() {
        let old = [
            row(Some(Value::Number(1.0)), "a", WidgetId::new(1)),
            row(Some(Value::Number(2.0)), "b", WidgetId::new(2)),
        ];
        let mut matcher = RowMatcher::new(&old);
        let key = RowKey::Explicit(Value::Number(2.0));
        assert_eq!(matcher.take(&key, 0), Some(1));
        assert_eq!(matcher.take(&key, 1), None);
    }

    #[test]
    fn a_matcher_takes_a_keyed_row_only_once() {
        let old = [row(Some(Value::Number(1.0)), "a", WidgetId::new(1))];
        let mut matcher = RowMatcher::new(&old);
        let key = RowKey::Explicit(Value::Number(1.0));
        assert_eq!(matcher.take(&key, 0), Some(0));
        assert_eq!(matcher.take(&key, 1), None);
    }

    #[test]
    fn a_keyed_row_does_not_take_an_unkeyed_widget() {
        let old = [row(None, "a", WidgetId::new(1))];
        let mut matcher = RowMatcher::new(&old);
        assert_eq!(matcher.take(&RowKey::Explicit(Value::Number(1.0)), 0), None);
    }

    #[test]
    fn an_unkeyed_row_does_not_take_a_keyed_widget() {
        let old = [row(Some(Value::Number(1.0)), "a", WidgetId::new(1))];
        let mut matcher = RowMatcher::new(&old);
        assert_eq!(matcher.take(&RowKey::Index(0), 0), None);
    }

    #[test]
    fn apply_each_rejects_a_missing_live_row() {
        let root = Widget::view(Direction::Column, Vec::new()).with_id(WidgetId::new(100));
        let parent = root.id();
        let mut tree = WidgetTree::new(root);
        let rows = [row(None, "a", WidgetId::new(99))];
        assert!(!apply_each(
            &mut tree,
            parent,
            Widget::view(Direction::Column, Vec::new()),
            &rows
        ));
    }

    #[test]
    fn a_kept_row_preserves_its_transition() {
        let id = WidgetId::new(7);
        let parent = WidgetId::new(100);
        let styled = || {
            Widget::column(Vec::new())
                .with_id(id)
                .with_layout(brul_gui::LayoutStyle {
                    width: brul_gui::Dimension::Px(50),
                    height: brul_gui::Dimension::Px(50),
                    ..brul_gui::LayoutStyle::default()
                })
                .with_styles(
                    brul_gui::StyleSet::new(WidgetStyle::default())
                        .with(
                            brul_gui::StyleState::Hovered,
                            brul_gui::WidgetStylePatch {
                                background: Some(brul_gui::Paint::Color(brul_gui::Color::WHITE)),
                                ..brul_gui::WidgetStylePatch::default()
                            },
                        )
                        .with_transitions(brul_gui::Transitions {
                            background: Some(Duration::from_millis(300)),
                            ..brul_gui::Transitions::default()
                        }),
                )
        };
        let root = Widget::column(vec![styled()]).with_id(parent);
        let mut tree = WidgetTree::new(root);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 50,
                height: 50,
            },
            1.0,
        )
        .expect("layout");
        tree.set_hovered(id, true);
        assert!(tree.animating());
        let _ = tree.take_dirty();

        let old = [row(None, "a", id)];
        let new = matched(&old, vec![None], &["a"]);
        assert!(apply_each(
            &mut tree,
            parent,
            Widget::view(Direction::Column, Vec::new()),
            &new
        ));
        assert!(tree.animating());
        assert!(tree.take_dirty().is_empty());
    }

    #[test]
    fn widget_id_derive_is_stable_and_disjoint_from_auto_ids() {
        let auto = Widget::text("x").id();
        let derived = WidgetId::derive(auto, 42, 3);
        assert_eq!(derived, WidgetId::derive(auto, 42, 3));
        assert_ne!(derived, WidgetId::derive(auto, 42, 4));
        assert_ne!(derived, WidgetId::derive(auto, 43, 3));
        assert!(derived.get() >= 0x8000_0000);
        assert!(auto.get() < 0x8000_0000);
    }
}
