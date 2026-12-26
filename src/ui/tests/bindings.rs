use super::*;
use brul_gui::Image;
use dispatch::typed_noop_seeds;

#[test]
pub(super) fn the_effect_of_a_removed_branch_dies_with_its_widget() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let (component, built, structures, queue) =
        generated_built(bound_view, ThemeIndex::new(0), shown_and_label, graph)
            .expect("launch succeeds");
    let mut ui: Ui = Ui::assemble(component, built, ThemeIndex::new(0), structures, queue);
    reactive.flush();
    let assembled = reactive.live_nodes();

    ui.component
        .borrow_mut()
        .slot::<bool>("shown", false)
        .unwrap()
        .set(true);
    reactive.flush();
    ui.settle().expect("settle");
    assert_eq!(reactive.live_nodes(), assembled + 1);

    ui.component
        .borrow_mut()
        .slot::<bool>("shown", false)
        .unwrap()
        .set(false);
    reactive.flush();
    ui.settle().expect("settle");
    assert_eq!(reactive.live_nodes(), assembled);
}

pub(super) fn declared(name: &'static str, value: String) -> ComponentHandle {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let mut component = Component::new(graph);
    component.slot::<String>(name, value).expect("declared");
    Rc::new(RefCell::new(component))
}

pub(super) fn prop(
    component: &ComponentHandle,
    target: &ComponentHandle,
    name: &'static str,
    expression: brul_runtime::PropExpression,
) -> PropBinding {
    PropBinding {
        widget: Widget::text("").id(),
        target: Rc::clone(target),
        name,
        expression,
        scope: Scope::default(),
        component: Rc::clone(component),
    }
}

pub(super) fn child_with_property(name: &'static str, value: String) -> ComponentHandle {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let mut component = Component::new(graph);
    component
        .slot::<String>(name, value)
        .expect("declared property");
    Rc::new(RefCell::new(component))
}

#[test]
pub(super) fn a_prop_binding_writes_the_property_of_the_child() {
    let source = declared("colour", "red".to_owned());
    let target = child_with_property("accent", "blue".to_owned());
    apply_prop(&prop(
        &source,
        &target,
        "accent",
        brul_runtime::PropExpression::Text(text!("colour")),
    ));
    assert_eq!(
        target
            .borrow_mut()
            .slot::<String>("accent", String::new())
            .expect("read back")
            .get(),
        "red"
    );
}

#[test]
pub(super) fn a_prop_binding_skips_a_value_of_the_wrong_type() {
    let source = declared("colour", "red".to_owned());
    let target = child_with_property("accent", "blue".to_owned());
    apply_prop(&prop(
        &source,
        &target,
        "accent",
        brul_runtime::PropExpression::Flag(Rc::new(|_: &mut Component| Ok(true))),
    ));
    assert_eq!(
        target
            .borrow_mut()
            .slot::<String>("accent", String::new())
            .expect("read back")
            .get(),
        "blue"
    );
}

#[test]
pub(super) fn a_failing_prop_expression_leaves_the_child_unchanged() {
    let source = declared("colour", "red".to_owned());
    let target = child_with_property("accent", "blue".to_owned());
    apply_prop(&prop(
        &source,
        &target,
        "accent",
        brul_runtime::PropExpression::Text(Rc::new(|component: &mut Component| {
            component.set_state_text("missing", "red")?;
            Ok(String::new())
        })),
    ));
    assert_eq!(
        target
            .borrow_mut()
            .slot::<String>("accent", String::new())
            .expect("read back")
            .get(),
        "blue"
    );
}

pub(super) fn themed_view(
    theme: ThemeIndex,
    _build: &mut Build,
    _component: &ComponentHandle,
) -> Result<Built, ViewError> {
    Ok(Built {
        widget: Widget::text(theme.get().to_string()),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

#[test]
pub(super) fn a_theme_change_is_applied_to_the_tree() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();

    let (component, built, structures, queue) =
        generated_built(themed_view, ThemeIndex::new(0), typed_noop_seeds, graph).expect("launch");
    let mut ui: Ui = Ui::assemble(component, built, ThemeIndex::new(0), structures, queue);
    ui.set_theme(TestTheme::Dark.into());
    assert_eq!(ui.theme(), TestTheme::Dark.into());
    assert_eq!(ui.tree.borrow().theme(), TestTheme::Dark.into());
}

pub(super) fn binding(
    component: &ComponentHandle,
    widget: WidgetId,
    target: BindingTarget,
) -> Binding {
    Binding::new(component, widget, target)
}

pub(super) fn image_view(
    theme: ThemeIndex,
    _build: &mut Build,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    if theme == ThemeIndex::new(1) {
        return Err(unknown_theme());
    }
    let widget = Widget::image(Texture::empty());
    let id = widget.id();
    Ok(Built {
        widget,
        bindings: vec![binding(
            component,
            id,
            BindingTarget::Image(Rc::new(|_: &mut Component| {
                Ok(Image::from_bytes(brul_test_fixtures::TINT_PNG).expect("fixture image"))
            })),
        )],
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

#[test]
pub(super) fn an_image_binding_reaches_the_tree_through_ui() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();

    let (component, built, structures, queue) =
        generated_built(image_view, ThemeIndex::new(0), typed_noop_seeds, graph).expect("launch");
    let ui: Ui = Ui::assemble(component, built, ThemeIndex::new(0), structures, queue);
    let mut engine = TextEngine::new();
    let mut tree = ui.tree.borrow_mut();

    tree.layout(
        &mut engine,
        Size {
            width: 100,
            height: 100,
        },
        1.0,
    )
    .expect("layout");
    let snapshot = tree.snapshot().expect("snapshot");
    let node = snapshot.items.first().expect("node");

    assert!(node.width > 1);
}

pub(super) fn state_after(targets: [BindingTarget; 6]) -> (Vec<WidgetId>, WidgetTree) {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let mut component = Component::new(graph);
    component.slot("title", "hi".to_owned()).unwrap();
    component.slot("on", true).unwrap();
    component.slot("off", false).unwrap();
    component.slot("x", 4.0_f64).unwrap();
    component.slot("y", 6.0_f64).unwrap();
    let component = Rc::new(RefCell::new(component));
    let widgets: Vec<Widget> = (0..targets.len())
        .map(|index| Widget::text(index.to_string()))
        .collect();
    let ids: Vec<WidgetId> = widgets.iter().map(Widget::id).collect();
    let mut tree = WidgetTree::new(Widget::view(Direction::Column, widgets));
    for (index, target) in targets.into_iter().enumerate() {
        let binding = binding(&component, ids[index], target);
        let pending = runtime::evaluate(&binding);
        runtime::write(pending, binding.widget, &mut tree);
    }
    (ids, tree)
}

#[test]
pub(super) fn every_binding_target_writes_its_own_state() {
    let targets = [
        BindingTarget::Text(text!("title")),
        BindingTarget::Checked(flag!("on")),
        BindingTarget::Selected(flag!("on")),
        BindingTarget::Disabled(flag!("on")),
        BindingTarget::Visible(flag!("off")),
        BindingTarget::Offset {
            x: Some(number!("x")),
            y: Some(number!("y")),
        },
    ];
    let (ids, mut tree) = state_after(targets);
    assert!(!tree.set_text(ids[0], "hi".to_owned()));
    let state = tree.state(ids[1]).expect("state");
    assert!(state.checked);
    assert!(tree.state(ids[2]).expect("state").selected);
    assert!(tree.state(ids[3]).expect("state").disabled);
    assert!(!tree.state(ids[4]).expect("state").visible);
    let mut engine = TextEngine::new();
    tree.layout(
        &mut engine,
        Size {
            width: 200,
            height: 200,
        },
        1.0,
    )
    .expect("layout");
    let snapshot = tree.snapshot().expect("snapshot");
    let node = snapshot.item(ids[5]).cloned().expect("node");
    assert_eq!((node.x, node.y), (4, 6));
}
