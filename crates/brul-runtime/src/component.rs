use std::cell::RefCell;
use std::rc::Rc;

use brul_gui::ThemeIndex;

use super::ComponentHandle;
use super::binding::{PropBinding, PropExpression};
use super::build::Build;
use super::core::Component;
use super::error::ViewError;
use super::slot::{SlotArgument, Slots};
use super::structure::{Built, View};

pub struct PropArgument {
    pub name: &'static str,
    pub expression: PropExpression,
}

pub struct Instance<'a, A = ()> {
    pub theme: ThemeIndex,
    pub view: View<A>,
    pub name: &'static str,
    pub props: &'a [PropArgument],
    pub slots: &'a [SlotArgument<A>],
}

pub fn instance<A>(
    build: &mut Build<A>,
    parent: &ComponentHandle,
    instance: Instance<'_, A>,
) -> Result<Built, ViewError> {
    let graph = parent.borrow().handle();
    let component: ComponentHandle = Rc::new(RefCell::new(Component::new(graph)));
    build.register_component(Rc::clone(&component));
    for argument in instance.props {
        let value = argument.expression.evaluate(&mut parent.borrow_mut())?;
        value.write(&mut component.borrow_mut(), argument.name)?;
    }
    let slots = (!instance.slots.is_empty()).then(|| {
        Rc::new(Slots {
            component: Rc::clone(parent),
            scope: *parent.borrow().scope(),
            parent: build.slots(),
            entries: instance.slots.to_vec(),
        })
    });
    let previous = build.replace_slots(slots);
    let rendered = (instance.view)(instance.theme, build, &component);
    build.replace_slots(previous);
    let mut built = rendered?;
    bind(&mut built, parent, &component, instance.props);
    Ok(built)
}

fn bind(
    built: &mut Built,
    parent: &ComponentHandle,
    component: &ComponentHandle,
    props: &[PropArgument],
) {
    let widget = built.widget.id();
    for argument in props {
        built.props.push(PropBinding {
            widget,
            target: Rc::clone(component),
            name: argument.name,
            expression: argument.expression.clone(),
            scope: *parent.borrow().scope(),
            component: Rc::clone(parent),
        });
    }
}
