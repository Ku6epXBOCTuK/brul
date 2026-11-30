use brul_case::constant;
use brul_syntax::ast::{Expr, Position};
use brul_syntax::error::Error;
use brul_syntax::markup::{Arg, Element};
use brul_syntax::style::EffectRule;
use brul_syntax::types::Type;
use brul_widget_schema::Prop;

use crate::capability::CapabilitySpec;
use crate::error_at;
use crate::schema::{BindingTargetKind, BuiltinProp};
use crate::window::AttachParam;

use super::CodegenContext;
use super::Emit;
use super::Frame;
use super::Out;
use super::classes;
use super::events;
use super::expression;

use super::{ScopeInfo, StateKey, child};

use super::element::Content;

pub(super) fn content_binding(
    out: &mut Out<'_>,
    content: Option<Content>,
    name: &str,
    emit: &Emit<'_>,
    frame: Frame<'_>,
) -> Result<(), Error> {
    let Some(content) = content else {
        return Ok(());
    };
    let (target, expression, ty) = content.target();
    let closure = if ty == brul_syntax::types::Type::Image {
        expression::closure(
            &expression,
            &emit.expr_context(),
            &emit.scope_defs,
            frame.scope,
        )?
    } else {
        expression::typed_closure(
            &expression,
            &emit.expr_context(),
            &emit.scope_defs,
            frame.scope,
            &ty,
        )?
    };
    out.line(format_args!(
        "bindings.push(brul::Binding::new(component, {name}.id(), brul::BindingTarget::{target}({closure})));"
    ));
    Ok(())
}

pub(super) fn effect_binding(
    out: &mut Out<'_>,
    rule: &EffectRule,
    name: &str,
    emit: &Emit<'_>,
    frame: Frame<'_>,
) -> Result<(), Error> {
    let mut args = Vec::with_capacity(rule.args.len());
    for expression in &rule.args {
        args.push(expression::typed_closure(
            expression,
            &emit.expr_context(),
            &emit.scope_defs,
            frame.scope,
            &brul_syntax::types::Type::Number,
        )?);
    }
    out.line(format_args!(
        "bindings.push(brul::Binding::new(component, {name}.id(), brul::BindingTarget::Effect {{ def: crate::BRUL_EFFECT_{}, args: vec![{}] }}));",
        constant(&rule.name),
        args.join(", ")
    ));
    Ok(())
}

pub(super) fn handler_bindings(
    out: &mut Out<'_>,
    handlers: &[events::HandlerSpec],
    name: &str,
    script: &str,
) {
    for handler in handlers {
        let call = super::script::event_call(script, &handler.function);
        out.line(format_args!(
            "handlers.push(brul::Handler::new(component, Some({name}.id()), brul::EventKind::{:?}, {call}));",
            handler.event
        ));
    }
}

pub(super) fn attachment_bindings(
    out: &mut Out<'_>,
    element: &Element,
    widget: &str,
    context: &CodegenContext<'_>,
    scopes: &[ScopeInfo],
    scope: Option<usize>,
) -> Result<(), Error> {
    let target = format!("brul::EventTarget::Widget({widget}.id())");
    for arg in &element.args {
        if let Arg::Attach {
            name,
            params,
            position,
        } = arg
        {
            let path = child(&element.name, &format!("attach:{name}"));
            let id = context
                .state_ids
                .borrow_mut()
                .register(context.base, &path)
                .map_err(|error| error_at(*position, error))?;
            let params: Vec<AttachParam> = params
                .iter()
                .map(|(name, value)| AttachParam {
                    name: name.clone(),
                    value: value.clone(),
                })
                .collect();
            hooks_binding(
                out,
                HooksSpec {
                    name,
                    params: &params,
                    position: *position,
                    target: &target,
                    id: &id,
                    context,
                    scopes,
                    scope,
                },
            )?;
        }
    }
    Ok(())
}

pub(super) struct HooksSpec<'a> {
    pub(super) name: &'a str,
    pub(super) params: &'a [AttachParam],
    pub(super) position: Position,
    pub(super) target: &'a str,
    pub(super) id: &'a StateKey,
    pub(super) context: &'a CodegenContext<'a>,
    pub(super) scopes: &'a [ScopeInfo],
    pub(super) scope: Option<usize>,
}

pub(super) fn hooks_binding(out: &mut Out<'_>, spec: HooksSpec<'_>) -> Result<(), Error> {
    let HooksSpec {
        name,
        params,
        position,
        target,
        id,
        context,
        scopes,
        scope,
    } = spec;
    let Some(spec) = context.capabilities.specs.get(name) else {
        return Err(error_at(position, format!("unknown attachment '{name}'")));
    };
    let CapabilitySpec::Hooks {
        params: expected_params,
        descriptor,
        ..
    } = spec
    else {
        return Err(error_at(
            position,
            format!("capability '{name}' has no hooks"),
        ));
    };
    let mut expressions = Vec::with_capacity(expected_params.len());
    for expected in expected_params {
        let Some(given) = params
            .iter()
            .find(|given| given.name == expected.name.as_str())
        else {
            return Err(error_at(
                position,
                format!("attachment '{name}' needs a '{}' parameter", expected.name),
            ));
        };
        expressions.push(expression::closure(
            &given.value,
            &context.expr_context(),
            scopes,
            scope,
        )?);
    }
    if params.len() != expected_params.len() {
        return Err(error_at(
            position,
            format!(
                "attachment '{name}' takes {} parameters",
                expected_params.len()
            ),
        ));
    }
    out.start(format_args!(
        "let _ = build.capability(brul::Capability::hooks(brul::Hooks {{\n"
    ));
    out.indented(|out| {
        out.line(format_args!("target: {target},"));
        out.line(format_args!("state: {},", id.literal()));
        out.line(format_args!("component: std::rc::Rc::clone(component),"));
        out.line(format_args!("params: vec![{}],", expressions.join(", ")));
        out.line(format_args!("apply: {descriptor}.apply,"));
        out.line(format_args!("event: {descriptor}.event,"));
        out.line(format_args!("raw_event: {descriptor}.raw_event,"));
        out.line(format_args!("cleanup: {descriptor}.cleanup,"));
        out.line(format_args!("events: {descriptor}.events,"));
        out.line(format_args!("raw_events: {descriptor}.raw_events,"));
        Ok::<(), Error>(())
    })?;
    out.line(format_args!("}}));"));
    Ok(())
}

pub(super) struct PropArg<'a> {
    pub name: &'a str,
    pub ty: Type,
    pub value: &'a Expr,
}

pub(super) fn class_value(element: &Element) -> Option<&Expr> {
    element.args.iter().find_map(|arg| match arg {
        Arg::Named { name, value } if name == "class" => Some(value),
        _ => None,
    })
}

pub(super) fn collect_props<'a>(
    spec: &CapabilitySpec,
    element: &'a Element,
) -> Result<Vec<PropArg<'a>>, Error> {
    let mut props = Vec::new();
    for arg in &element.args {
        let Arg::Named { name, value } = arg else {
            continue;
        };
        if name == "class" {
            continue;
        }
        if props
            .iter()
            .any(|prop: &PropArg<'_>| prop.name == name.as_str())
        {
            return Err(error_at(
                value.position,
                format!("property '{name}' is set twice"),
            ));
        }
        let Some(definition) = spec.props().iter().find(|item| item.name == *name) else {
            if brul_widget_schema::Prop::from_name(name).is_none()
                && !matches!(spec, CapabilitySpec::View { .. })
            {
                return Err(error_at(
                    value.position,
                    format!("parameter '{name}' is not supported yet"),
                ));
            }
            return Err(error_at(
                value.position,
                format!("widget '{}' has no property '{name}'", spec.name()),
            ));
        };
        props.push(PropArg {
            name: name.as_str(),
            ty: definition.ty.clone(),
            value,
        });
    }
    Ok(props)
}

pub(super) fn parameters(
    out: &mut Out<'_>,
    element: &Element,
    name: &str,
    emit: &mut Emit<'_>,
    frame: Frame<'_>,
    spec: &CapabilitySpec,
) -> Result<(), Error> {
    let mut x = None;
    let mut y = None;
    let mut class = class_value(element);
    for prop in collect_props(spec, element)? {
        let Some(catalog) = Prop::from_name(prop.name) else {
            continue;
        };
        let Some(target) = catalog.binding() else {
            continue;
        };
        match target {
            BindingTargetKind::Class => {
                class = Some(prop.value);
                continue;
            }
            BindingTargetKind::Offset => {
                match catalog {
                    Prop::X => x = Some(prop.value),
                    Prop::Y => y = Some(prop.value),
                    _ => continue,
                }
                continue;
            }
            BindingTargetKind::Checked
            | BindingTargetKind::Selected
            | BindingTargetKind::Disabled
            | BindingTargetKind::Visible => {}
        }
        let closure = expression::typed_closure(
            prop.value,
            &emit.expr_context(),
            &emit.scope_defs,
            frame.scope,
            &prop.ty,
        )?;
        out.line(format_args!(
            "bindings.push(brul::Binding::new(component, {name}.id(), {}({closure})));",
            target.as_str()
        ));
    }
    if x.is_some() || y.is_some() {
        let x = optional_expression(x, emit, frame)?;
        let y = optional_expression(y, emit, frame)?;
        out.line(format_args!(
            "bindings.push(brul::Binding::new(component, {name}.id(), brul::BindingTarget::Offset {{ x: {x}, y: {y} }}));"
        ));
    }
    if let Some(value) = class {
        *emit.dynamic_classes = true;
        let table = classes::table(emit.context.resource_prefix);
        out.line(format_args!(
            "bindings.push(brul::Binding::new(component, {name}.id(), brul::BindingTarget::Class {{ table: {table}, expression: {} }}));",
            expression::closure(value, &emit.expr_context(), &emit.scope_defs, frame.scope)?
        ));
    }
    Ok(())
}

fn optional_expression(
    value: Option<&Expr>,
    emit: &Emit<'_>,
    frame: Frame<'_>,
) -> Result<String, Error> {
    Ok(match value {
        Some(item) => format!(
            "Some({})",
            expression::typed_closure(
                item,
                &emit.expr_context(),
                &emit.scope_defs,
                frame.scope,
                &brul_syntax::types::Type::Number,
            )?
        ),
        None => "None".to_owned(),
    })
}
