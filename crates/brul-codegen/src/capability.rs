use std::collections::HashMap;

use brul_case::pascal;
use brul_command::Kind;
use brul_syntax::ast::{ExprKind, Position};
use brul_syntax::error::Error;
use brul_syntax::types::Type;
use brul_widget_schema::{Prop, Widget};
use syn::{FnArg, ItemFn, Pat};

use crate::error_at;
use crate::schema::BuiltinType;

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

const POLICY_PREFIX: &str = "::brul::policy::";

#[derive(Clone, Debug)]
pub enum CapabilitySpec {
    View {
        name: String,
        view: String,
        props: Vec<CapabilityProp>,
        events: Vec<CapabilityEvent>,
    },
    Hooks {
        name: String,
        params: Vec<CapabilityParam>,
        descriptor: String,
    },
    Primitive {
        name: String,
        widget: Widget,
        props: Vec<CapabilityProp>,
        events: Vec<CapabilityEvent>,
    },
}

impl CapabilitySpec {
    pub fn name(&self) -> &str {
        match self {
            Self::View { name, .. } | Self::Hooks { name, .. } | Self::Primitive { name, .. } => {
                name
            }
        }
    }

    pub fn props(&self) -> &[CapabilityProp] {
        match self {
            Self::View { props, .. } | Self::Primitive { props, .. } => props,
            Self::Hooks { .. } => &[],
        }
    }

    pub fn events(&self) -> &[CapabilityEvent] {
        match self {
            Self::View { events, .. } | Self::Primitive { events, .. } => events,
            Self::Hooks { .. } => &[],
        }
    }

    pub fn descriptor(&self) -> Option<&str> {
        match self {
            Self::Hooks { descriptor, .. } => Some(descriptor),
            _ => None,
        }
    }
}

pub type CapabilityTable = HashMap<String, CapabilitySpec>;

pub const POLICY_NAMES: [&str; 3] = ["keyboard", "pointer", "scroll"];

pub(crate) fn builtins() -> CapabilityTable {
    let mut table = CapabilityTable::new();
    for &widget in Widget::ALL {
        let props = widget
            .props()
            .iter()
            .map(|prop| CapabilityProp {
                name: prop.name().to_owned(),
                ty: prop.ty().syntax(),
                default: default(widget, *prop),
            })
            .collect();
        let events = widget
            .events()
            .iter()
            .map(|event| CapabilityEvent {
                name: event.name().to_owned(),
                params: event
                    .params()
                    .iter()
                    .copied()
                    .map(BuiltinType::syntax)
                    .collect(),
            })
            .collect();
        let name = widget.to_string();
        let spec = match view(widget) {
            Some(view) => CapabilitySpec::View {
                name,
                view: view.to_owned(),
                props,
                events,
            },
            None => CapabilitySpec::Primitive {
                name,
                widget,
                props,
                events,
            },
        };
        table.insert(spec.name().to_owned(), spec);
    }
    for name in POLICY_NAMES {
        let spec = CapabilitySpec::Hooks {
            name: name.to_owned(),
            params: Vec::new(),
            descriptor: format!(
                "{POLICY_PREFIX}{}",
                brul_capability::attach_policy_spec(name)
            ),
        };
        table.insert(spec.name().to_owned(), spec);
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
    (widget == Widget::Canvas && matches!(prop, Prop::Animated | Prop::Focusable))
        .then_some(ExprKind::Bool(false))
}

pub(crate) fn collect_attach_into(
    capabilities: &mut CapabilityTable,
    function: &ItemFn,
    descriptor: String,
) -> Result<(), Error> {
    let spec = parse_hooks(function, descriptor)?;
    insert(capabilities, spec)
}

fn insert(capabilities: &mut CapabilityTable, spec: CapabilitySpec) -> Result<(), Error> {
    let name = spec.name().to_owned();
    if capabilities.contains_key(&name) {
        let replacing_policy =
            POLICY_NAMES.contains(&name.as_str()) && matches!(spec, CapabilitySpec::Hooks { .. });
        if !replacing_policy {
            return Err(at(format!("capability '{name}' is registered twice")));
        }
    }
    capabilities.insert(name, spec);
    Ok(())
}

pub(crate) fn collect_into(
    capabilities: &mut CapabilityTable,
    function: &ItemFn,
) -> Result<(), Error> {
    let spec = parse_view(function)?;
    insert(capabilities, spec)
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
    Ok(CapabilitySpec::View {
        name,
        view: format!(
            "crate::{}",
            brul_capability::widget_shim(&function.sig.ident)
        ),
        props,
        events,
    })
}

fn parse_hooks(function: &ItemFn, descriptor: String) -> Result<CapabilitySpec, Error> {
    let attribute = brul_capability::attach_attribute(function).expect("attach attribute");
    let _arguments =
        brul_capability::attach_attr(attribute).map_err(|error| at(error.to_string()))?;
    let name = function.sig.ident.to_string();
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
    Ok(CapabilitySpec::Hooks {
        name,
        params,
        descriptor,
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
    fn every_builtin_widget_has_a_spec_from_the_catalog() {
        let specs = builtins();
        for &widget in Widget::ALL {
            let name = widget.to_string();
            let spec = specs.get(&name).expect("builtin widget");
            assert_eq!(spec.name(), name.as_str());
            assert_eq!(spec.props().len(), widget.props().len());
            assert_eq!(spec.events().len(), widget.events().len());
            for (built, expected) in spec.props().iter().zip(widget.props()) {
                assert_eq!(built.name, expected.name());
                assert_eq!(built.ty, expected.ty().syntax());
            }
            for (built, expected) in spec.events().iter().zip(widget.events()) {
                assert_eq!(built.name, expected.name());
                assert_eq!(
                    built.params,
                    expected
                        .params()
                        .iter()
                        .copied()
                        .map(BuiltinType::syntax)
                        .collect::<Vec<_>>()
                );
            }
            assert_eq!(
                matches!(spec, CapabilitySpec::View { .. }),
                view(widget).is_some()
            );
        }
    }

    #[test]
    fn builtin_policies_are_hook_only_in_canonical_order() {
        let specs = builtins();
        for name in POLICY_NAMES {
            let CapabilitySpec::Hooks {
                descriptor, params, ..
            } = specs.get(name).expect("builtin policy")
            else {
                panic!("builtin policy must be a hook");
            };
            assert_eq!(
                descriptor,
                &format!(
                    "{POLICY_PREFIX}{}",
                    brul_capability::attach_policy_spec(name)
                )
            );
            assert!(params.is_empty());
        }
        for name in ["Video", "WebView", "Canvas"] {
            assert!(matches!(specs[name], CapabilitySpec::View { .. }));
        }
        let CapabilitySpec::View { props, .. } = &specs["Canvas"] else {
            panic!("Canvas must be a view");
        };
        assert_eq!(props[0].default, Some(ExprKind::Bool(false)));
    }

    fn attach(source: &str) -> ItemFn {
        syn::parse_str(source).expect("attach function")
    }

    #[test]
    fn a_user_attach_replaces_a_builtin_policy() {
        let mut specs = builtins();
        let function = attach(
            "#[brul::attach(raw_events(Key))]\n\
             pub fn keyboard(ctx: &CapabilityContext) -> Result<Editor, ViewError> { Ok(Editor) }",
        );
        collect_attach_into(
            &mut specs,
            &function,
            "crate::__BRUL_ATTACH_KEYBOARD".to_owned(),
        )
        .expect("override");
        let CapabilitySpec::Hooks { descriptor, .. } = &specs["keyboard"] else {
            panic!("user attachment must be a hook");
        };
        assert_eq!(descriptor, "crate::__BRUL_ATTACH_KEYBOARD");
    }

    #[test]
    fn a_user_attach_cannot_replace_a_view_or_another_user_spec() {
        let mut specs = builtins();
        let view = attach(
            "#[brul::attach()]\n\
             pub fn Video(ctx: &CapabilityContext) -> Result<Custom, ViewError> { Ok(Custom) }",
        );
        let error = collect_attach_into(&mut specs, &view, "crate::__BRUL_ATTACH_VIDEO".to_owned())
            .expect_err("view collision");
        assert!(error.to_string().contains("registered twice"));

        let first = attach(
            "#[brul::attach()]\n\
             pub fn custom(ctx: &CapabilityContext) -> Result<Custom, ViewError> { Ok(Custom) }",
        );
        collect_attach_into(&mut specs, &first, "crate::__BRUL_ATTACH_CUSTOM".to_owned())
            .expect("first attachment");
        let second = attach(
            "#[brul::attach()]\n\
             pub fn custom(ctx: &CapabilityContext) -> Result<Custom, ViewError> { Ok(Custom) }",
        );
        assert!(
            collect_attach_into(
                &mut specs,
                &second,
                "other::__BRUL_ATTACH_CUSTOM".to_owned()
            )
            .is_err()
        );
    }
}
