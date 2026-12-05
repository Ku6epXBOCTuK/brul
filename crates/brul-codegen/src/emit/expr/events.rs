use brul_event::EventKind;
use brul_syntax::ast::{ExprKind, Position};
use brul_syntax::error::Error;
use brul_syntax::markup::{Arg, Element, EventName, HandlerName, PropType};
use brul_syntax::script::Program;
use brul_widget_schema::{Behavior, Event as CatalogEvent, Flag, Prop as CatalogProp};

use crate::capability::CapabilitySpec;
use crate::error_at;
use crate::schema::BuiltinEvent;
use crate::window::HandlerArg;

pub(crate) struct HandlerSpec {
    pub event: EventKind,
    pub function: String,
}

pub(super) struct ComponentHandlerSpec {
    pub name: String,
    pub function: String,
    pub params: Vec<PropType>,
}

pub(super) struct ElementEvents {
    pub drag: bool,
    pub flags: Vec<Flag>,
    pub handlers: Vec<HandlerSpec>,
    pub component_handlers: Vec<ComponentHandlerSpec>,
}

pub(super) fn element(
    spec: &CapabilitySpec,
    element: &Element,
    program: Option<&Program>,
) -> Result<ElementEvents, Error> {
    let primitive = matches!(spec, CapabilitySpec::Primitive { .. });
    let mut drag = false;
    let mut flags: Vec<Flag> = Vec::new();
    let mut handlers: Vec<HandlerSpec> = Vec::new();
    let mut component_handlers: Vec<ComponentHandlerSpec> = Vec::new();
    let mut seen: Vec<&EventName> = Vec::new();
    for arg in &element.args {
        if let Arg::Named { name, value } = arg
            && let Some(prop) = CatalogProp::from_name(name)
            && let Behavior::Flag(flag) = prop.behavior()
        {
            let ExprKind::Bool(enabled) = value.kind else {
                return Err(error_at(
                    value.position,
                    format!("parameter '{}' must be a boolean literal", prop.name()),
                ));
            };
            if enabled {
                if !flags.contains(&flag) {
                    flags.push(flag);
                }
            } else {
                flags.retain(|item| *item != flag);
            }
            continue;
        }
        let Arg::Handler { event, handler } = arg else {
            continue;
        };
        if seen.contains(&event) {
            return Err(error_at(
                element.position,
                format!("event '{event}' is handled twice"),
            ));
        }
        seen.push(event);
        match event {
            EventName::Close => {
                return Err(error_at(
                    element.position,
                    "close events are only supported on the window",
                ));
            }
            EventName::Builtin(CatalogEvent::Drag) => {
                let name = CatalogEvent::Drag.name();
                if !spec.events().iter().any(|item| item.name == name) {
                    return Err(error_at(
                        element.position,
                        format!("widget '{}' has no event '{name}'", spec.name()),
                    ));
                }
                if handler != &HandlerName::DragWindow {
                    return Err(error_at(
                        element.position,
                        "drag handler must be dragWindow",
                    ));
                }
                drag = true;
                continue;
            }
            EventName::Builtin(event) => {
                let Some(definition) = spec.events().iter().find(|item| item.name == event.name())
                else {
                    return Err(error_at(
                        element.position,
                        format!("widget '{}' has no event '{}'", spec.name(), event.name()),
                    ));
                };
                let params = definition.params.clone();
                define(handler.name(), program, &params, element.position)?;
                let kind = if primitive {
                    BuiltinEvent::kind(*event)
                } else {
                    None
                };
                let Some(kind) = kind else {
                    component_handlers.push(ComponentHandlerSpec {
                        name: event.name().to_owned(),
                        function: handler.name().to_owned(),
                        params,
                    });
                    continue;
                };
                if kind.dispatch_kind() != kind {
                    return Err(error_at(
                        element.position,
                        format!("event '{}' is not supported yet", event.name()),
                    ));
                }
                if handlers.iter().any(|item| item.event == kind) {
                    return Err(error_at(
                        element.position,
                        format!("event '{}' is handled twice", event.name()),
                    ));
                }
                handlers.push(HandlerSpec {
                    event: kind,
                    function: handler.name().to_owned(),
                });
            }
            EventName::Custom(name) => {
                if primitive {
                    return Err(error_at(
                        element.position,
                        format!("event '{name}' is not supported yet"),
                    ));
                }
                let Some(definition) = spec.events().iter().find(|item| item.name == *name) else {
                    return Err(error_at(
                        element.position,
                        format!("widget '{}' has no event '{name}'", spec.name()),
                    ));
                };
                let params = definition.params.clone();
                define(handler.name(), program, &params, element.position)?;
                component_handlers.push(ComponentHandlerSpec {
                    name: name.clone(),
                    function: handler.name().to_owned(),
                    params,
                });
            }
        }
    }
    Ok(ElementEvents {
        drag,
        flags,
        handlers,
        component_handlers,
    })
}

fn params(event: EventKind) -> &'static [PropType] {
    if event.arguments_count() == 0 {
        &[]
    } else {
        &[PropType::Object]
    }
}

pub(super) fn window(
    args: &[HandlerArg],
    program: Option<&Program>,
) -> Result<Vec<HandlerSpec>, Error> {
    let mut handlers: Vec<HandlerSpec> = Vec::new();
    for item in args {
        let event = match &item.event {
            EventName::Close => EventKind::Close,
            EventName::Builtin(CatalogEvent::Key) => EventKind::Key,
            other => {
                return Err(error_at(
                    item.position,
                    format!("window event '{other}' is not supported yet"),
                ));
            }
        };
        if event.dispatch_kind() != event {
            return Err(error_at(
                item.position,
                format!("window event '{}' is not supported yet", event.name()),
            ));
        }
        if handlers.iter().any(|other| other.event == event) {
            return Err(error_at(
                item.position,
                format!("event '{}' is handled twice", event.name()),
            ));
        }
        define(item.function.name(), program, params(event), item.position)?;
        handlers.push(HandlerSpec {
            event,
            function: item.function.name().to_owned(),
        });
    }
    Ok(handlers)
}

pub(super) fn define(
    name: &str,
    program: Option<&Program>,
    params: &[PropType],
    position: Position,
) -> Result<(), Error> {
    let function = program.and_then(|program| {
        program
            .functions
            .iter()
            .find(|function| function.name == name)
    });
    let Some(function) = function else {
        return Err(error_at(
            position,
            format!("function '{name}' is not defined"),
        ));
    };
    if function.params.len() != params.len() {
        return Err(error_at(
            position,
            format!(
                "function '{name}' expects {} arguments, got {}",
                params.len(),
                function.params.len()
            ),
        ));
    }
    for (parameter, expected) in function.params.iter().zip(params) {
        if &parameter.ty != expected {
            return Err(crate::arg_mismatch(position, expected, &parameter.ty));
        }
    }
    Ok(())
}
