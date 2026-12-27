use super::*;
#[test]
pub(super) fn pointer_click_bubbles_from_leaf_to_root() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let text = Widget::text("ok").with_layout(fixed(40, 20));
    let text_id = text.id();
    let child = Widget::column(vec![text]).with_layout(fixed(80, 80));
    let child_id = child.id();
    let root = Widget::column(vec![child]).with_layout(fixed(100, 100));
    let root_id = root.id();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![pointer(&component), observer(&component)],
        Size {
            width: 100,
            height: 100,
        },
    );

    let modifiers = KeyModifiers::default();
    ui.dispatch_raw(&[
        raw(text_id, RawEvent::press(5, 5, modifiers)),
        raw(child_id, RawEvent::press(5, 5, modifiers)),
        raw(root_id, RawEvent::press(5, 5, modifiers)),
    ])
    .expect("dispatch");
    assert!(seen().is_empty());

    ui.dispatch_raw(&[
        raw(text_id, RawEvent::release(5, 5, modifiers)),
        raw(child_id, RawEvent::release(5, 5, modifiers)),
        raw(root_id, RawEvent::release(5, 5, modifiers)),
    ])
    .expect("dispatch");
    assert_eq!(seen(), ["click", "click", "click"]);
    let tree = ui.tree.borrow();
    for id in [text_id, child_id, root_id] {
        assert!(!tree.pressed(id));
    }
}

#[test]
pub(super) fn pointer_press_moves_focus_and_blurs_the_previous_widget() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let first = Widget::text("first")
        .focusable(true)
        .with_layout(fixed(40, 20));
    let first_id = first.id();
    let second = Widget::text("second")
        .focusable(true)
        .with_layout(fixed(40, 20));
    let second_id = second.id();
    let root = Widget::column(vec![first, second]).with_layout(fixed(100, 100));
    let root_id = root.id();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![pointer(&component), observer(&component)],
        Size {
            width: 100,
            height: 100,
        },
    );
    assert!(ui.tree.borrow_mut().set_focused(Some(first_id)));
    SEEN.with(|seen| seen.borrow_mut().clear());

    ui.dispatch_raw(&[raw(
        second_id,
        RawEvent::press(5, 25, KeyModifiers::default()),
    )])
    .expect("dispatch");
    assert_eq!(ui.tree.borrow().focused_id(), Some(second_id));
    assert_eq!(seen(), ["blur", "focus"]);

    SEEN.with(|seen| seen.borrow_mut().clear());
    ui.dispatch_raw(&[raw(
        root_id,
        RawEvent::press(95, 95, KeyModifiers::default()),
    )])
    .expect("dispatch");
    assert_eq!(ui.tree.borrow().focused_id(), None);
    assert_eq!(seen(), ["blur"]);
}

#[test]
pub(super) fn pointer_cancel_clears_pressed_without_clicking() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let root = Widget::column(vec![]).with_layout(fixed(100, 100));
    let id = root.id();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![pointer(&component), observer(&component)],
        Size {
            width: 100,
            height: 100,
        },
    );

    ui.dispatch_raw(&[raw(id, RawEvent::press(5, 5, KeyModifiers::default()))])
        .expect("dispatch");
    assert!(ui.tree.borrow().pressed(id));

    ui.dispatch_raw(&[raw(id, RawEvent::pointer_cancel())])
        .expect("dispatch");
    assert!(!ui.tree.borrow().pressed(id));
    assert!(seen().is_empty());
}

#[test]
pub(super) fn scroll_refreshes_hover_through_the_pointer_policy() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let first = Widget::text("one").with_layout(fixed(80, 80));
    let first_id = first.id();
    let second = Widget::text("two").with_layout(fixed(80, 80));
    let second_id = second.id();
    let list = Widget::column(vec![first, second])
        .with_layout(fixed(80, 80))
        .with_styles(StyleSet::new(WidgetStyle {
            clip: true,
            scroll: true,
            ..WidgetStyle::default()
        }));
    let list_id = list.id();
    let root = Widget::column(vec![list]).with_layout(fixed(80, 100));
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![pointer(&component)],
        Size {
            width: 80,
            height: 100,
        },
    );

    let events = ui
        .tree
        .borrow_mut()
        .pointer_raw_moved(10, 10)
        .expect("move");
    ui.dispatch(&events).expect("dispatch move");
    assert!(ui.tree.borrow().hovered(first_id));

    assert!(ui.tree.borrow_mut().scroll_by(list_id, 80));
    ui.settle().expect("settle");
    assert!(!ui.tree.borrow().hovered(first_id));
    assert!(ui.tree.borrow().hovered(second_id));
}

#[test]
pub(super) fn pointer_enter_and_leave_update_hover() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let root = Widget::column(vec![]).with_layout(fixed(100, 100));
    let id = root.id();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![pointer(&component)],
        Size {
            width: 100,
            height: 100,
        },
    );

    ui.dispatch_raw(&[raw(id, RawEvent::pointer_enter())])
        .expect("dispatch");
    assert!(ui.tree.borrow().hovered(id));
    ui.dispatch_raw(&[raw(id, RawEvent::pointer_leave())])
        .expect("dispatch");
    assert!(!ui.tree.borrow().hovered(id));
}

pub(super) fn scrollable_list() -> (Widget, WidgetId) {
    let first = Widget::text("one").with_layout(fixed(80, 60));
    let first_id = first.id();
    let list = Widget::column(vec![first, Widget::text("two").with_layout(fixed(80, 60))])
        .with_layout(fixed(80, 80))
        .with_styles(StyleSet::new(WidgetStyle {
            clip: true,
            scroll: true,
            ..WidgetStyle::default()
        }));
    (list, first_id)
}

#[test]
pub(super) fn wheel_scrolls_the_nearest_scrollable_ancestor() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (list, first_id) = scrollable_list();
    let root = Widget::column(vec![list]).with_layout(fixed(80, 100));
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![scroll(&component)],
        Size {
            width: 80,
            height: 100,
        },
    );

    ui.dispatch_raw(&[raw(
        first_id,
        RawEvent::wheel(0, 0, 40, KeyModifiers::default()),
    )])
    .expect("dispatch");

    {
        let mut tree = ui.tree.borrow_mut();
        tree.layout(
            &mut TextEngine::new(),
            Size {
                width: 80,
                height: 100,
            },
            1.0,
        )
        .expect("relayout");
    }
    let mut tree = ui.tree.borrow_mut();
    let snapshot = tree.snapshot().expect("snapshot");
    assert!(snapshot.item(first_id).expect("first").y < 0);
}

#[test]
pub(super) fn wheel_inside_a_modal_does_not_scroll_the_content_below() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (list, first_id) = scrollable_list();
    let card = Widget::text("dialog").with_layout(fixed(20, 20));
    let card_id = card.id();
    let dialog = Widget::column(vec![card])
        .with_z_order(ZOrder::Overlay)
        .modal(true);
    let root = Widget::column(vec![list, dialog]).with_layout(fixed(80, 100));
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![scroll(&component)],
        Size {
            width: 80,
            height: 100,
        },
    );

    ui.dispatch_raw(&[raw(
        card_id,
        RawEvent::wheel(0, 0, 40, KeyModifiers::default()),
    )])
    .expect("dispatch");

    let mut tree = ui.tree.borrow_mut();
    let snapshot = tree.snapshot().expect("snapshot");
    assert_eq!(snapshot.item(first_id).expect("first").y, 0);
}

#[test]
pub(super) fn wheel_scrolls_the_root_when_root_scrolling_is_enabled() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let child = Widget::text("one").with_layout(fixed(80, 120));
    let child_id = child.id();
    let root = Widget::column(vec![child]).with_layout(fixed(80, 100));
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![scroll(&component)],
        Size {
            width: 80,
            height: 100,
        },
    );
    ui.tree.borrow_mut().set_root_scroll(true);

    ui.dispatch_raw(&[raw(
        child_id,
        RawEvent::wheel(0, 0, 30, KeyModifiers::default()),
    )])
    .expect("dispatch");

    {
        let mut tree = ui.tree.borrow_mut();
        tree.layout(
            &mut TextEngine::new(),
            Size {
                width: 80,
                height: 100,
            },
            1.0,
        )
        .expect("relayout");
    }
    let mut tree = ui.tree.borrow_mut();
    let snapshot = tree.snapshot().expect("snapshot");
    assert!(snapshot.item(child_id).expect("child").y < 0);
}

fn declared_events(source: &str) -> (EventSet, RawEventSet) {
    let file: syn::File = syn::parse_str(source).expect("policy source");
    let function = file
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Fn(function) if brul_capability::is_attach(function) => Some(function),
            _ => None,
        })
        .expect("attachment");
    let attribute = brul_capability::attach_attribute(function).expect("attach attribute");
    let arguments = brul_capability::attach_attr(attribute).expect("attach arguments");
    let semantic = arguments.events.semantic.into_iter().collect::<Vec<_>>();
    let raw = arguments.events.raw.into_iter().collect::<Vec<_>>();
    (
        EventSet::from_kinds(&semantic),
        RawEventSet::from_kinds(&raw),
    )
}

#[test]
pub(super) fn builtin_hook_masks_match_the_attach_attributes() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    for (source, hooks) in [
        (
            include_str!("../../../crates/brul-kit/src/render.rs"),
            canvas_editor(&component),
        ),
        (include_str!("../keyboard.rs"), keyboard(&component)),
        (include_str!("../pointer.rs"), pointer(&component)),
        (include_str!("../scroll.rs"), scroll(&component)),
    ] {
        let (events, raw_events) = declared_events(source);
        assert_eq!(hooks.events, events);
        assert_eq!(hooks.raw_events, raw_events);
    }
}

#[test]
pub(super) fn a_click_in_a_disabled_subtree_does_not_click() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let child = Widget::text("no").disabled(true).with_layout(fixed(40, 20));
    let root = Widget::column(vec![child]).with_layout(fixed(80, 40));
    let root_id = root.id();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![pointer(&component), observer(&component)],
        Size {
            width: 80,
            height: 40,
        },
    );
    let modifiers = KeyModifiers::default();

    ui.dispatch_raw(&[raw(root_id, RawEvent::press(5, 5, modifiers))])
        .expect("dispatch press");
    ui.dispatch_raw(&[raw(root_id, RawEvent::release(5, 5, modifiers))])
        .expect("dispatch release");

    assert_eq!(seen(), ["click"]);
}

#[test]
pub(super) fn an_inner_scroll_container_wins_over_the_root() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (list, first_id) = scrollable_list();
    let root = Widget::column(vec![list]).with_layout(fixed(80, 100));
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![scroll(&component)],
        Size {
            width: 80,
            height: 100,
        },
    );
    ui.tree.borrow_mut().set_root_scroll(true);

    ui.dispatch_raw(&[raw(
        first_id,
        RawEvent::wheel(0, 0, 40, KeyModifiers::default()),
    )])
    .expect("dispatch");

    ui.tree
        .borrow_mut()
        .layout(
            &mut TextEngine::new(),
            Size {
                width: 80,
                height: 100,
            },
            1.0,
        )
        .expect("relayout");
    let mut tree = ui.tree.borrow_mut();
    let snapshot = tree.snapshot().expect("snapshot");
    assert!(snapshot.item(first_id).expect("first").y < 0);
}

#[test]
pub(super) fn a_list_inside_a_modal_layer_still_scrolls() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (list, first_id) = scrollable_list();
    let dialog = Widget::column(vec![list])
        .with_z_order(ZOrder::Overlay)
        .modal(true);
    let root = Widget::column(vec![dialog]).with_layout(fixed(80, 100));
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![scroll(&component)],
        Size {
            width: 80,
            height: 100,
        },
    );

    ui.dispatch_raw(&[raw(
        first_id,
        RawEvent::wheel(0, 0, 40, KeyModifiers::default()),
    )])
    .expect("dispatch");

    ui.tree
        .borrow_mut()
        .layout(
            &mut TextEngine::new(),
            Size {
                width: 80,
                height: 100,
            },
            1.0,
        )
        .expect("relayout");
    let mut tree = ui.tree.borrow_mut();
    let snapshot = tree.snapshot().expect("snapshot");
    assert!(snapshot.item(first_id).expect("first").y < 0);
}

#[test]
pub(super) fn wheel_reaches_content_through_a_plain_layer() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (list, first_id) = scrollable_list();
    let card = Widget::text("dialog").with_layout(fixed(20, 20));
    let layer = Widget::column(vec![card]).with_z_order(ZOrder::Overlay);
    let root = Widget::column(vec![list, layer]).with_layout(fixed(80, 100));
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    let mut ui = assemble_laid_out(
        root,
        vec![scroll(&component)],
        Size {
            width: 80,
            height: 100,
        },
    );

    let target = ui
        .tree
        .borrow()
        .hit(60, 60)
        .expect("hit")
        .map_or(EventTarget::Window, EventTarget::Widget);
    ui.dispatch_raw(&[RawUiEvent::at(
        target,
        RawEvent::wheel(0, 0, 40, KeyModifiers::default()),
    )])
    .expect("dispatch");

    ui.tree
        .borrow_mut()
        .layout(
            &mut TextEngine::new(),
            Size {
                width: 80,
                height: 100,
            },
            1.0,
        )
        .expect("relayout");
    let mut tree = ui.tree.borrow_mut();
    let snapshot = tree.snapshot().expect("snapshot");
    assert!(snapshot.item(first_id).expect("first").y < 0);
}
