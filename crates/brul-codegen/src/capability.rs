use std::collections::HashMap;

use brul_case::pascal;
use brul_command::Kind;
use brul_syntax::ast::{ExprKind, Position};
use brul_syntax::error::Error;
use brul_syntax::types::Type;
use brul_widget_schema::{Prop, Widget};
use syn::{FnArg, ItemFn, Pat};

use crate::error_at;
use crate::schema::{BuiltinEvent, BuiltinProp};

#[derive(Clone, Debug)]
pub struct CapabilityProp {
    pub name: String,
    pub ty: Type,
    pub default: Option<ExprKind>,
}

#[derive(Clone, Debug)]
pub struct CapabilityEvent {
    pub name: String,
    pub params: Vec<Type>,
}

#[derive(Clone, Debug)]
pub struct CapabilityParam {
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct HooksSpec {
    pub params: Vec<CapabilityParam>,
    pub descriptor: String,
}

#[derive(Clone, Debug)]
pub struct CapabilitySpec {
    pub name: String,
    pub view: Option<String>,
    pub props: Vec<CapabilityProp>,
    pub events: Vec<CapabilityEvent>,
    pub hooks: Option<HooksSpec>,
    pub builtin: bool,
}

pub type CapabilityTable = HashMap<String, CapabilitySpec>;

pub const POLICY_NAMES: [&str; 4] = ["editor", "keyboard", "pointer", "scroll"];

pub(crate) fn builtins() -> CapabilityTable {
    let mut table = CapabilityTable::new();
    for &widget in Widget::ALL {
        let Some(view) = view(widget) else {
            continue;
        };
        let props = widget
            .props()
            .iter()
            .map(|prop| CapabilityProp {
                name: prop.name().to_owned(),
                ty: prop.ty(),
                default: default(widget, *prop),
            })
            .collect();
        let events = widget
            .events()
            .iter()
            .map(|event| CapabilityEvent {
                name: event.name().to_owned(),
                params: event.params(),
            })
            .collect();
        let spec = CapabilitySpec {
            name: widget.name().to_owned(),
            view: Some(view.to_owned()),
            props,
            events,
            hooks: None,
            builtin: true,
        };
        table.insert(spec.name.clone(), spec);
    }
    for name in POLICY_NAMES {
        let descriptor = format!(
            "::brul::policy::{}",
            brul_capability::attach_policy_spec(name)
        );
        let spec = CapabilitySpec {
            name: name.to_owned(),
            view: None,
            props: Vec::new(),
            events: Vec::new(),
            hooks: Some(HooksSpec {
                params: Vec::new(),
                descriptor,
            }),
            builtin: true,
        };
        table.insert(spec.name.clone(), spec);
    }
    table
}

fn view(widget: Widget) -> Option<&'static str> {
    match widget {
        Widget::Video => Some("::brul::video::view"),
        Widget::WebView => Some("::brul::webview::view"),
        Widget::Canvas => Some("::brul::canvas::view"),
        _ => None,
    }
}

fn default(widget: Widget, prop: Prop) -> Option<ExprKind> {
    (widget == Widget::Canvas && prop == Prop::Animated).then_some(ExprKind::Bool(false))
}

pub(crate) fn collect_into(
    capabilities: &mut CapabilityTable,
    function: &ItemFn,
) -> Result<(), Error> {
    let spec = if brul_capability::is_widget(function) {
        parse_view(function)?
    } else {
        parse_hooks(function)?
    };
    if let Some(existing) = capabilities.get(&spec.name) {
        let replaceable = existing.builtin
            && existing.view.is_none()
            && existing.hooks.is_some()
            && !spec.builtin
            && spec.view.is_none()
            && spec.hooks.is_some();
        if !replaceable {
            return Err(at(format!(
                "capability '{}' is registered twice",
                spec.name
            )));
        }
    }
    capabilities.insert(spec.name.clone(), spec);
    Ok(())
}

fn parse_view(function: &ItemFn) -> Result<CapabilitySpec, Error> {
    let attribute = brul_capability::widget_attribute(function).expect("widget attribute");
    let arguments =
        brul_capability::widget_attr(attribute).map_err(|error| at(error.to_string()))?;
    let name = arguments
        .name
        .unwrap_or_else(|| pascal(&function.sig.ident.to_string()));
    let mut inputs = function.sig.inputs.iter();
    for _ in 0..3 {
        if !matches!(inputs.next(), Some(FnArg::Typed(_))) {
            return Err(at("a widget takes theme, build and component first"));
        }
    }
    let mut props = Vec::new();
    for input in inputs {
        let FnArg::Typed(argument) = input else {
            return Err(at("a widget has no receiver"));
        };
        let Pat::Ident(pattern) = &*argument.pat else {
            return Err(at("a widget prop needs a name"));
        };
        let ty = prop_type(brul_command::kind(&argument.ty))?;
        props.push(CapabilityProp {
            name: pattern.ident.to_string(),
            ty,
            default: None,
        });
    }
    let events = arguments
        .events
        .into_iter()
        .map(|event| {
            let params = event
                .params
                .into_iter()
                .map(|param| {
                    Type::from_name(&param)
                        .ok_or_else(|| at(format!("unknown event parameter type '{param}'")))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(CapabilityEvent {
                name: event.name,
                params,
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(CapabilitySpec {
        name,
        view: Some(format!(
            "crate::{}",
            brul_capability::widget_shim(&function.sig.ident)
        )),
        props,
        events,
        hooks: None,
        builtin: false,
    })
}

fn parse_hooks(function: &ItemFn) -> Result<CapabilitySpec, Error> {
    let attribute = brul_capability::attach_attribute(function).expect("attach attribute");
    let arguments =
        brul_capability::attach_attr(attribute).map_err(|error| at(error.to_string()))?;
    let Some(name) = arguments.name else {
        return Err(at("an attachment needs a `name`"));
    };
    let mut inputs = function.sig.inputs.iter();
    if !matches!(inputs.next(), Some(FnArg::Typed(_))) {
        return Err(at("an attachment takes a context first"));
    }
    let mut params = Vec::new();
    for input in inputs {
        let FnArg::Typed(argument) = input else {
            return Err(at("an attachment has no receiver"));
        };
        let Pat::Ident(pattern) = &*argument.pat else {
            return Err(at("an attachment param needs a name"));
        };
        if !matches!(
            brul_command::kind(&argument.ty),
            Kind::String | Kind::Number | Kind::Bool
        ) {
            return Err(at("an attachment param must be Number, String or Bool"));
        }
        params.push(CapabilityParam {
            name: pattern.ident.to_string(),
        });
    }
    let spec = brul_capability::attach_spec_ident(&function.sig.ident);
    Ok(CapabilitySpec {
        name,
        view: None,
        props: Vec::new(),
        events: Vec::new(),
        hooks: Some(HooksSpec {
            params,
            descriptor: format!("crate::{spec}"),
        }),
        builtin: false,
    })
}

fn prop_type(kind: Kind) -> Result<Type, Error> {
    match kind {
        Kind::String => Ok(Type::String),
        Kind::Number => Ok(Type::Number),
        Kind::Bool => Ok(Type::Bool),
        Kind::Value => Ok(Type::Object),
        Kind::Null | Kind::Other => Err(at("a widget prop must be Number, String, Bool or Object")),
    }
}

fn at(message: impl Into<String>) -> Error {
    error_at(Position { line: 1, column: 1 }, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_views_come_from_the_catalog() {
        let specs = builtins();
        for widget in [Widget::Video, Widget::WebView, Widget::Canvas] {
            let spec = specs.get(widget.name()).expect("builtin view");
            assert_eq!(spec.props.len(), widget.props().len());
            assert_eq!(spec.events.len(), widget.events().len());
            for (built, expected) in spec.props.iter().zip(widget.props()) {
                assert_eq!(built.name, expected.name());
            }
            for (built, expected) in spec.events.iter().zip(widget.events()) {
                assert_eq!(built.name, expected.name());
            }
        }
    }

    fn attach(source: &str) -> ItemFn {
        syn::parse_str(source).expect("attach function")
    }

    #[test]
    fn builtin_policies_are_hooks_only_in_canonical_order() {
        let specs = builtins();
        for name in POLICY_NAMES {
            let spec = specs.get(name).expect("builtin policy");
            assert!(spec.builtin);
            assert!(spec.view.is_none());
            let hooks = spec.hooks.as_ref().expect("hooks");
            assert_eq!(
                hooks.descriptor,
                format!(
                    "::brul::policy::{}",
                    brul_capability::attach_policy_spec(name)
                )
            );
            assert!(hooks.params.is_empty());
        }
        assert!(specs["Video"].builtin);
        assert!(specs["Video"].view.is_some());
        assert!(specs["WebView"].builtin);
        assert!(specs["WebView"].view.is_some());
        assert!(specs["Canvas"].builtin);
        assert!(specs["Canvas"].view.is_some());
        assert_eq!(
            specs["Canvas"].props[0].default,
            Some(ExprKind::Bool(false))
        );
    }

    #[test]
    fn a_user_attach_replaces_a_builtin_policy() {
        let mut specs = builtins();
        let function = attach(
            "#[brul::attach(name = \"editor\", raw_events(Key))]\n\
             pub fn custom(ctx: &CapabilityContext) -> Result<Editor, ViewError> { Ok(Editor) }",
        );
        collect_into(&mut specs, &function).expect("override");
        let spec = &specs["editor"];
        assert!(!spec.builtin);
        assert!(
            spec.hooks
                .as_ref()
                .is_some_and(|hooks| hooks.descriptor.starts_with("crate::__BRUL_ATTACH_"))
        );
    }

    #[test]
    fn a_user_attach_cannot_replace_a_view_or_another_user_spec() {
        let mut specs = builtins();
        let view: ItemFn = syn::parse_str(
            "#[brul::widget(name = \"Video\")]\n\
             pub fn video(theme: &Theme, build: &mut Build, component: ComponentHandle, source: String) {}",
        )
        .expect("view function");
        let error = collect_into(&mut specs, &view).expect_err("view collision");
        assert!(error.to_string().contains("registered twice"));

        let first = attach(
            "#[brul::attach(name = \"custom\")]\n\
             pub fn custom(ctx: &CapabilityContext) -> Result<Custom, ViewError> { Ok(Custom) }",
        );
        collect_into(&mut specs, &first).expect("first attachment");
        let second = attach(
            "#[brul::attach(name = \"custom\")]\n\
             pub fn other(ctx: &CapabilityContext) -> Result<Custom, ViewError> { Ok(Custom) }",
        );
        assert!(collect_into(&mut specs, &second).is_err());
    }
}
