use std::cell::RefCell;
use std::rc::Rc;

use brul::gui::ThemeIndex;
use brul::{Component, ComponentHandle, CoreError};

thread_local! {
    static SEEN: RefCell<Option<(f64, String)>> = const { RefCell::new(None) };
}

#[brul::widget(name = "Gauge")]
pub fn gauge(
    _theme: ThemeIndex,
    _build: &mut brul::Build,
    _component: &ComponentHandle,
    value: f64,
    label: String,
) -> Result<brul::Built, brul::ViewError> {
    SEEN.with(|seen| *seen.borrow_mut() = Some((value, label.clone())));
    Ok(brul::Built {
        widget: brul::gui::Widget::text(format!("{label}: {value}")),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn number(component: &mut Component) -> Result<f64, CoreError> {
    Ok(component.slot::<f64>("value", 0.0)?.get())
}

fn text(component: &mut Component) -> Result<String, CoreError> {
    Ok(component.slot::<String>("label", String::new())?.get())
}

#[test]
fn a_registered_widget_receives_its_props() {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let parent: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    parent
        .borrow_mut()
        .slot::<f64>("value", 42.0)
        .expect("value declared");
    parent
        .borrow_mut()
        .slot::<String>("label", "load".to_owned())
        .expect("label declared");
    let mut build = brul::Build::new(brul::Services::default());
    let props = [
        brul::PropArgument {
            name: "value",
            expression: brul::PropExpression::Number(Rc::new(number)),
        },
        brul::PropArgument {
            name: "label",
            expression: brul::PropExpression::Text(Rc::new(text)),
        },
    ];

    let built = brul::instance(
        &mut build,
        &parent,
        brul::Instance {
            theme: ThemeIndex::new(0),
            view: __brul_widget_gauge,
            name: "Gauge",
            props: &props,
            slots: &[],
        },
    )
    .expect("the widget builds");

    assert!(built.bindings.is_empty());
    let seen = SEEN.with(|seen| seen.borrow().clone());
    assert_eq!(seen, Some((42.0, "load".to_owned())));
}
