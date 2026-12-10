//! `brul-script`: execution of script blocks - values and the component environment.

pub mod builtins;
pub mod component;
pub mod dynamic;
#[path = "internal/environment.rs"]
pub mod environment;
pub mod error;
pub mod eval;
pub mod host;
#[path = "internal/names.rs"]
pub mod names;
pub mod object;
#[path = "internal/scope.rs"]
pub mod scope;
pub mod value;

pub use brul_ident::{FunctionName, TimerId, TimerKind, TimerOwner};
pub use component::{Component, TimerRequest};
pub use dynamic::{Dyn, items};
pub use environment::Environment;
pub use error::Error;
pub use host::{Host, HostCommand};
pub use names::{Names, VariableId};
pub use object::{Object, ObjectBuilder};
pub use scope::Scope;
pub use value::{Fields, Value, command_argument};

pub use brul_syntax::TypeName;

pub type Items = Vec<Dyn>;

pub type ScriptInit = fn(&mut Component) -> Result<(), Error>;
pub type ScriptDispatch = fn(&mut Component, &str, Vec<Dyn>) -> Result<Dyn, Error>;
pub type ScriptCall = fn(&mut Component, &dyn std::any::Any) -> Result<Dyn, Error>;

pub trait EventCall {
    fn call(&self, component: &mut Component, arguments: &[Dyn]) -> Result<Dyn, Error>;
}

impl<F> EventCall for F
where
    F: Fn(&mut Component, &[Dyn]) -> Result<Dyn, Error>,
{
    fn call(&self, component: &mut Component, arguments: &[Dyn]) -> Result<Dyn, Error> {
        self(component, arguments)
    }
}

pub fn noop_event(_component: &mut Component, _arguments: &[Dyn]) -> Result<Dyn, Error> {
    Ok(Dyn::null())
}

#[derive(Clone, Copy)]
pub enum Script {
    Generated {
        init: ScriptInit,
        dispatch: ScriptDispatch,
    },
    Typed {
        init: ScriptInit,
        call: ScriptCall,
        dispatch: ScriptDispatch,
    },
}
