use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use brul_gpu::effect::EffectDef;
use brul_gui::{Class, EffectSpec, Image, ThemeIndex, WidgetId, WidgetTree};
use brul_reactive::{EffectScope, ReactiveHandle};
use log::error;

use super::ComponentHandle;
use super::core::{Component, CoreError, Scope};
use super::paint::{set_effect, set_flag, set_offset, set_text, set_texture};

pub trait Expression<T> {
    fn call(&self, component: &mut Component) -> Result<T, CoreError>;
}

impl<F, T> Expression<T> for F
where
    F: Fn(&mut Component) -> Result<T, CoreError>,
{
    fn call(&self, component: &mut Component) -> Result<T, CoreError> {
        self(component)
    }
}

pub type ImageExpression = Rc<dyn Expression<Image>>;
pub type TextExpression = Rc<dyn Expression<String>>;
pub type FlagExpression = Rc<dyn Expression<bool>>;
pub type NumberExpression = Rc<dyn Expression<f64>>;
pub type ClassResolver = fn(ThemeIndex, &str) -> Option<Class>;

#[derive(Clone)]
pub enum PropExpression {
    Number(NumberExpression),
    Text(TextExpression),
    Flag(FlagExpression),
}

#[derive(Clone, Debug)]
pub enum PropValue {
    Number(f64),
    Text(String),
    Flag(bool),
}

impl PropValue {
    pub fn write(self, component: &mut Component, name: &'static str) -> Result<(), CoreError> {
        match self {
            Self::Number(value) => component.slot::<f64>(name, 0.0)?.set(value),
            Self::Text(value) => component.slot::<String>(name, String::new())?.set(value),
            Self::Flag(value) => component.slot::<bool>(name, false)?.set(value),
        }
        Ok(())
    }
}

impl PropExpression {
    pub fn evaluate(&self, component: &mut Component) -> Result<PropValue, CoreError> {
        Ok(match self {
            Self::Number(expression) => PropValue::Number(expression.call(component)?),
            Self::Text(expression) => PropValue::Text(expression.call(component)?),
            Self::Flag(expression) => PropValue::Flag(expression.call(component)?),
        })
    }
}

#[derive(Clone)]
pub struct Binding {
    pub widget: WidgetId,
    pub target: BindingTarget,
    pub scope: Scope,
    pub component: ComponentHandle,
}

impl Binding {
    pub fn new(component: &ComponentHandle, widget: WidgetId, target: BindingTarget) -> Self {
        Self {
            widget,
            target,
            scope: *component.borrow().scope(),
            component: Rc::clone(component),
        }
    }
}

#[derive(Clone)]
pub struct PropBinding {
    pub widget: WidgetId,
    pub target: ComponentHandle,
    pub name: &'static str,
    pub expression: PropExpression,
    pub scope: Scope,
    pub component: ComponentHandle,
}

#[derive(Clone)]
pub enum BindingTarget {
    Text(TextExpression),
    Image(ImageExpression),
    Checked(FlagExpression),
    Selected(FlagExpression),
    Disabled(FlagExpression),
    Visible(FlagExpression),
    Offset {
        x: Option<NumberExpression>,
        y: Option<NumberExpression>,
    },
    Class {
        resolver: ClassResolver,
        expression: TextExpression,
    },
    Effect {
        def: EffectDef,
        args: Vec<NumberExpression>,
    },
}

pub struct Bindings {
    _scope: EffectScope,
}

impl Bindings {
    pub fn new(
        graph: ReactiveHandle,
        bindings: &[Binding],
        tree: &Rc<RefCell<WidgetTree>>,
    ) -> Self {
        let scope = graph.scope();
        for binding in bindings {
            let binding = binding.clone();
            let tree = Rc::clone(tree);
            let graph = graph.clone();
            scope.run(|| {
                graph.effect(move || {
                    let pending = evaluate(&binding);
                    write(pending, binding.widget, &mut tree.borrow_mut());
                });
            });
        }
        Self { _scope: scope }
    }
}

pub enum Write {
    Text(Option<String>),
    Image(Option<Image>),
    Checked(Option<bool>),
    Selected(Option<bool>),
    Disabled(Option<bool>),
    Visible(Option<bool>),
    Offset(Option<i32>, Option<i32>),
    Class {
        name: Option<String>,
        resolver: ClassResolver,
    },
    Effect(Option<Box<EffectSpec>>),
}

pub fn evaluate(binding: &Binding) -> Write {
    binding.component.borrow_mut().set_scope(binding.scope);
    let component = &binding.component;
    match &binding.target {
        BindingTarget::Text(expression) => Write::Text(evaluated(component, expression.as_ref())),
        BindingTarget::Image(expression) => Write::Image(evaluated(component, expression.as_ref())),
        BindingTarget::Checked(expression) => {
            Write::Checked(evaluated(component, expression.as_ref()))
        }
        BindingTarget::Selected(expression) => {
            Write::Selected(evaluated(component, expression.as_ref()))
        }
        BindingTarget::Disabled(expression) => {
            Write::Disabled(evaluated(component, expression.as_ref()))
        }
        BindingTarget::Visible(expression) => {
            Write::Visible(evaluated(component, expression.as_ref()))
        }
        BindingTarget::Offset { x, y } => Write::Offset(
            offset_value(component, x.as_deref()),
            offset_value(component, y.as_deref()),
        ),
        BindingTarget::Class {
            resolver,
            expression,
        } => Write::Class {
            name: class_value(component, expression),
            resolver: *resolver,
        },
        BindingTarget::Effect { def, args } => {
            Write::Effect(effect_value(component, *def, args).map(Box::new))
        }
    }
}

pub fn write(write: Write, widget: WidgetId, tree: &mut WidgetTree) {
    match write {
        Write::Text(value) => set_text(tree, widget, value),
        Write::Image(value) => set_texture(tree, widget, value),
        Write::Checked(value) => set_flag(tree, widget, value, WidgetTree::set_checked),
        Write::Selected(value) => set_flag(tree, widget, value, WidgetTree::set_selected),
        Write::Disabled(value) => set_flag(tree, widget, value, WidgetTree::set_disabled),
        Write::Visible(value) => set_flag(tree, widget, value, WidgetTree::set_visible),
        Write::Offset(x, y) => set_offset(tree, widget, x, y),
        Write::Class { name, resolver } => {
            if let Some(name) = &name
                && !tree.has_class_name(name, Some(resolver))
            {
                UNKNOWN_CLASSES.with(|seen| {
                    if seen.borrow_mut().insert(name.clone()) {
                        error!("unknown class {name}");
                    }
                });
            }
            tree.apply_class_name(widget, name, Some(resolver));
        }
        Write::Effect(value) => set_effect(tree, widget, value.map(|value| *value)),
    }
}

fn evaluated<T>(component: &RefCell<Component>, expression: &dyn Expression<T>) -> Option<T> {
    match expression.call(&mut component.borrow_mut()) {
        Ok(value) => Some(value),
        Err(error) => {
            error!("binding expression failed: {error}");
            None
        }
    }
}

fn effect_value(
    component: &RefCell<Component>,
    def: EffectDef,
    args: &[NumberExpression],
) -> Option<EffectSpec> {
    let mut values = Vec::with_capacity(args.len());
    for expression in args {
        values.push(evaluated(component, expression.as_ref())?);
    }
    match def.pack(&values) {
        Ok(params) => Some(EffectSpec {
            name: def.name,
            params,
            animated: def.animated,
        }),
        Err(error) => {
            error!("effect parameters failed: {error}");
            None
        }
    }
}

thread_local! {
    static UNKNOWN_CLASSES: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

fn class_value(component: &RefCell<Component>, expression: &TextExpression) -> Option<String> {
    let name = evaluated(component, expression.as_ref())?;
    (!name.is_empty()).then_some(name)
}

fn pixels(value: f64) -> Option<i32> {
    if !value.is_finite() || value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        return None;
    }
    Some(value.round() as i32)
}

pub(crate) fn offset_value(
    component: &RefCell<Component>,
    expression: Option<&dyn Expression<f64>>,
) -> Option<i32> {
    let Some(expression) = expression else {
        return Some(0);
    };
    evaluated(component, expression).and_then(pixels)
}
