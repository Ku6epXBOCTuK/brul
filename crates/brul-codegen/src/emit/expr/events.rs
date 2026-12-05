use brul_event::EventKind;
use brul_syntax::ast::{ExprKind, Position};
use brul_syntax::error::Error;
use brul_syntax::markup::{Arg, Element, PropType};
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
    let mut seen: Vec<&str> = Vec::new();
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
        let Some(definition) = spec.events().iter().find(|item| item.name == *event) else {
            if event == "close" {
                return Err(error_at(
                    element.position,
                    "close events are only supported on the window",
                ));
            }
            if CatalogEvent::from_name(event).is_none()
                && !matches!(spec, CapabilitySpec::View { .. })
            {
                return Err(error_at(
                    element.position,
                    format!("event '{event}' is not supported yet"),
                ));
            }
            return Err(error_at(
                element.position,
                format!("widget '{}' has no event '{event}'", spec.name()),
            ));
        };
        if seen.contains(&event.as_str()) {
            return Err(error_at(
                element.position,
                format!("event '{event}' is handled twice"),
            ));
        }
        seen.push(event);
        if event == "drag" {
            if handler != "dragWindow" {
                return Err(error_at(
                    element.position,
                    "drag handler must be dragWindow",
                ));
            }
            drag = true;
            continue;
        }
        let params = definition.params.clone();
        define(handler, program, &params, element.position)?;
        let kind = if primitive {
            CatalogEvent::from_name(event).and_then(BuiltinEvent::kind)
        } else {
            None
        };
        let Some(kind) = kind else {
            component_handlers.push(ComponentHandlerSpec {
                name: event.clone(),
                function: handler.clone(),
                params,
            });
            continue;
        };
        if kind.dispatch_kind() != kind {
            return Err(error_at(
                element.position,
                format!("event '{event}' is not supported yet"),
            ));
        }
        if kind == EventKind::Close {
            return Err(error_at(
                element.position,
                "close events are only supported on the window",
            ));
        }
        if handlers.iter().any(|item| item.event == kind) {
            return Err(error_at(
                element.position,
                format!("event '{event}' is handled twice"),
            ));
        }
        handlers.push(HandlerSpec {
            event: kind,
            function: handler.clone(),
        });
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
        let Ok(event) = item.event.parse::<EventKind>() else {
            return Err(error_at(
                item.position,
                format!("event '{}' is not supported yet", item.event),
            ));
        };
        if event.dispatch_kind() != event || !matches!(event, EventKind::Key | EventKind::Close) {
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
        define(&item.function, program, params(event), item.position)?;
        handlers.push(HandlerSpec {
            event,
            function: item.function.clone(),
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
