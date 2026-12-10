use super::*;

fn context(
    tree: Rc<RefCell<WidgetTree>>,
    target: EventTarget,
    state: &'static str,
) -> CapabilityContext {
    context_with_queue(tree, target, state, EventQueue::default())
}

fn context_with_queue(
    tree: Rc<RefCell<WidgetTree>>,
    target: EventTarget,
    state: &'static str,
    queue: EventQueue,
) -> CapabilityContext {
    let reactive = brul_reactive::Reactive::new();
    let graph = reactive.handle();
    CapabilityContext::new(
        Services::default(),
        tree,
        target,
        StateId::source("test", state),
        Rc::new(RefCell::new(Component::new(graph))),
        None,
        queue,
    )
}

#[test]
fn an_image_binding_loads_the_file_once() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../brul-gui/tests/fixtures/tint.png"
    );
    let (binding, textures) = image_binding(Value::Image(path.into()));
    let first = evaluate(&binding, &textures);
    let second = evaluate(&binding, &textures);
    let (Write::Image(Some(first)), Write::Image(Some(second))) = (first, second) else {
        panic!("the fixture must load");
    };

    assert!(first.ptr_eq(&second));
    assert!(first.width() > 1);
    assert_eq!(textures.borrow().loaded.len(), 1);
}

#[test]
fn an_image_binding_decodes_an_embedded_resource() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../brul-gui/tests/fixtures/tint.png"
    ))
    .unwrap();
    let (binding, textures) = image_binding(Value::image_bytes(&bytes));

    let Write::Image(Some(image)) = evaluate(&binding, &textures) else {
        panic!("the fixture must decode");
    };
    assert!(image.width() > 1);
    assert!(textures.borrow().loaded.is_empty());
}

#[test]
fn an_image_binding_ignores_a_missing_file() {
    let (binding, textures) = image_binding(Value::Image("no-such-image.png".into()));

    assert!(matches!(evaluate(&binding, &textures), Write::Image(None)));
    assert!(textures.borrow().loaded.is_empty());
}

#[test]
fn an_image_binding_remembers_a_missing_file() {
    let (binding, textures) = image_binding(Value::Image("no-such-image.png".into()));

    evaluate(&binding, &textures);
    assert!(matches!(evaluate(&binding, &textures), Write::Image(None)));
    assert_eq!(textures.borrow().failed.len(), 1);
}

#[test]
fn an_image_binding_shows_an_empty_texture_for_null() {
    let (binding, textures) = image_binding(Value::Null);
    let Write::Image(Some(texture)) = evaluate(&binding, &textures) else {
        panic!("null must be an empty texture");
    };

    assert_eq!((texture.width(), texture.height()), (1, 1));
}

#[test]
fn a_window_target_has_no_element() {
    let tree = Rc::new(RefCell::new(WidgetTree::new(Widget::text(""))));
    let context = context(tree, EventTarget::Window, "one");
    assert!(context.try_element().is_none());
}

#[test]
fn attach_primitives_query_focus_and_flags() {
    let target = Widget::text("abc").focusable(true);
    let id = target.id();
    let root = Widget::row(vec![target, Widget::text("label")]);
    let root_id = root.id();
    let tree = Rc::new(RefCell::new(WidgetTree::new(root)));
    let queue = EventQueue::default();
    let context = context_with_queue(
        Rc::clone(&tree),
        EventTarget::Widget(id),
        "nine",
        queue.clone(),
    );

    let element = context.element();
    assert_eq!(context.focused(), None);
    assert!(context.focus(Some(id)));
    assert_eq!(context.focused(), Some(id));
    assert!(element.focused());
    assert!(context.focusables().contains(&id));
    assert_eq!(context.path_to(id), vec![root_id, id]);
    assert_eq!(context.ancestors(id), vec![root_id]);
    assert_eq!(context.modal_scope(), None);
    assert!(context.within_scope(root_id, id));

    assert!(element.set_hovered(true));
    assert!(element.hovered());
    assert!(element.set_pressed(true));
    assert!(element.pressed());

    context.emit_event(UiEvent::widget(id, Event::click()));
    let Pending::Ui(event) = queue.take().expect("ui event") else {
        panic!("a semantic event was expected");
    };
    assert_eq!(event.target, EventTarget::Widget(id));
    assert!(queue.take().is_none());
}

#[test]
fn build_addresses_any_widget_and_hits_the_active_path() {
    let disabled = Widget::text("no")
        .with_layout(LayoutStyle {
            width: Dimension::Px(40),
            height: Dimension::Px(20),
            ..LayoutStyle::default()
        })
        .disabled(true);
    let target = Widget::text("yes").with_layout(LayoutStyle {
        width: Dimension::Px(40),
        height: Dimension::Px(20),
        ..LayoutStyle::default()
    });
    let input_id = target.id();
    let root = Widget::row(vec![disabled, target]).with_layout(LayoutStyle {
        width: Dimension::Px(100),
        height: Dimension::Px(100),
        ..LayoutStyle::default()
    });
    let root_id = root.id();
    let tree = Rc::new(RefCell::new(WidgetTree::new(root)));
    tree.borrow_mut()
        .layout(
            &mut TextEngine::new(),
            Size {
                width: 100,
                height: 100,
            },
            1.0,
        )
        .expect("layout");

    let context = context(Rc::clone(&tree), EventTarget::Window, "hits");

    assert!(context.try_element().is_none());
    assert_eq!(
        context.element_for(input_id).map(|e| e.id()),
        Some(input_id)
    );
    assert_eq!(context.hit(5, 5), Some(root_id));
    assert_eq!(context.hit(45, 5), Some(input_id));
}

#[test]
fn an_element_exposes_text_and_scroll_primitives() {
    let text = Widget::text("ab\ncd").with_layout(LayoutStyle {
        width: Dimension::Px(80),
        height: Dimension::Px(40),
        ..LayoutStyle::default()
    });
    let id = text.id();
    let root = Widget::column(vec![text]).with_layout(LayoutStyle {
        width: Dimension::Px(100),
        height: Dimension::Px(100),
        ..LayoutStyle::default()
    });
    let root_id = root.id();
    let tree = Rc::new(RefCell::new(WidgetTree::new(root)));
    tree.borrow_mut()
        .layout(
            &mut TextEngine::new(),
            Size {
                width: 100,
                height: 100,
            },
            1.0,
        )
        .expect("layout");
    tree.borrow_mut().set_root_scroll(true);

    let context = context(Rc::clone(&tree), EventTarget::Widget(id), "text");

    let element = context.element();
    assert_eq!(element.line_start(3), Some(3));
    assert_eq!(element.line_end(3), Some(5));
    assert!(element.caret_above(3).is_some());
    assert!(element.caret_below(0).is_some());
    assert!(!element.scrollable());
    assert_eq!(context.nearest_scrollable(id), Some(root_id));
    context.enter_modal_scope();
    assert_eq!(context.focused(), None);
}

#[test]
fn clearing_focus_on_another_element_keeps_the_focused_one() {
    let first = Widget::text("a").focusable(true);
    let first_id = first.id();
    let second = Widget::text("b").focusable(true);
    let second_id = second.id();
    let root = Widget::row(vec![first, second]);
    let tree = Rc::new(RefCell::new(WidgetTree::new(root)));
    let context = context(tree, EventTarget::Window, "focus");

    assert!(context.focus(Some(first_id)));
    assert!(
        !context
            .element_for(second_id)
            .expect("second")
            .set_focused(false)
    );
    assert_eq!(context.focused(), Some(first_id));
    assert!(
        context
            .element_for(first_id)
            .expect("first")
            .set_focused(false)
    );
    assert_eq!(context.focused(), None);
}

#[test]
fn a_capability_can_queue_a_raw_event() {
    let widget = Widget::text("");
    let id = widget.id();
    let tree = Rc::new(RefCell::new(WidgetTree::new(widget)));
    let queue = EventQueue::default();
    let context = context_with_queue(tree, EventTarget::Window, "raw", queue.clone());
    context.emit_raw_event(RawUiEvent::widget(
        id,
        RawEvent::key_noop(KeyPress::from("Backspace"), KeyModifiers::default()),
    ));

    let Pending::Raw(event) = queue.take().expect("raw event") else {
        panic!("a raw event was expected");
    };
    assert_eq!(event.target, EventTarget::Widget(id));
    assert!(matches!(event.event, RawEvent::KeyNoop { .. }));
    assert!(queue.take().is_none());
}

#[test]
fn an_element_maps_pixels_to_a_caret_position() {
    let text = Widget::text("ab").with_layout(LayoutStyle {
        width: Dimension::Px(80),
        height: Dimension::Px(20),
        ..LayoutStyle::default()
    });
    let id = text.id();
    let root = Widget::column(vec![text]).with_layout(LayoutStyle {
        width: Dimension::Px(100),
        height: Dimension::Px(40),
        ..LayoutStyle::default()
    });
    let tree = Rc::new(RefCell::new(WidgetTree::new(root)));
    tree.borrow_mut()
        .layout(
            &mut TextEngine::new(),
            Size {
                width: 100,
                height: 100,
            },
            1.0,
        )
        .expect("layout");

    let context = context(Rc::clone(&tree), EventTarget::Widget(id), "ten");

    assert_eq!(context.element().caret_at_pixel(1000, 5), Some(2));
}

#[test]
fn the_clipboard_port_is_typed_and_optional() {
    let reactive = brul_reactive::Reactive::new();
    let graph = reactive.handle();
    struct MemoryClipboard(RefCell<Option<ClipboardData>>);

    impl Clipboard for MemoryClipboard {
        fn read(&self) -> Option<ClipboardData> {
            self.0.borrow().clone()
        }

        fn write(&self, data: &ClipboardData) {
            *self.0.borrow_mut() = Some(data.clone());
        }
    }

    let tree = Rc::new(RefCell::new(WidgetTree::new(Widget::text(""))));
    let state = StateId::source("test", "clipboard");
    let component = Rc::new(RefCell::new(Component::new(graph)));
    let build = |services| {
        CapabilityContext::new(
            services,
            Rc::clone(&tree),
            EventTarget::Window,
            state,
            Rc::clone(&component),
            None,
            EventQueue::default(),
        )
    };

    let without = build(Services::default());
    without.set_clipboard(&ClipboardData::from(String::from("copied")));
    assert!(without.clipboard().is_none());

    let with = build(Services {
        clipboard: Some(Rc::new(MemoryClipboard(RefCell::new(None)))),
        ..Services::default()
    });
    with.set_clipboard(&ClipboardData::from(String::from("copied")));
    assert!(matches!(with.clipboard(), Some(ClipboardData::Text(text)) if text == "copied"));
}
