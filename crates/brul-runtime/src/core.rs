use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Display;
use std::rc::Rc;
use std::str::FromStr;

pub use brul_ident::{FunctionName, TimerId, TimerKind, TimerOwner};
use brul_reactive::{ReactiveHandle, Signal};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CoreError {
    #[error("unknown state '{0}'")]
    UnknownState(String),
    #[error("state '{name}' is already declared")]
    Redeclared { name: &'static str },
    #[error("state '{name}' is {expected}, not {found}")]
    StateType {
        name: &'static str,
        expected: &'static str,
        found: &'static str,
    },
    #[error("invalid value '{value}' for state '{name}': expected {expected}")]
    InvalidValue {
        name: String,
        value: String,
        expected: &'static str,
    },
    #[error("unknown command '{0}'")]
    UnknownCommand(String),
    #[error("unknown window '{0}'")]
    UnknownWindow(String),
    #[error("unsupported operation: {0}")]
    Unsupported(&'static str),
}

pub struct TimerRequest {
    pub id: TimerId,
    pub interval_ms: f64,
    pub kind: TimerKind,
    pub function: FunctionName,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Root,
    Each,
}

impl Scope {
    pub fn root() -> Self {
        Self::Root
    }

    pub fn each<T>(_: T) -> Self {
        Self::Each
    }
}

pub trait SlotKind: Clone + Display + FromStr + PartialEq + 'static {
    const TYPE: &'static str;
    fn table(component: &mut Component) -> &mut HashMap<&'static str, Signal<Self>>;
}

macro_rules! slot_kind {
    ($ty:ty, $name:literal, $field:ident) => {
        impl SlotKind for $ty {
            const TYPE: &'static str = $name;
            fn table(component: &mut Component) -> &mut HashMap<&'static str, Signal<Self>> {
                &mut component.$field
            }
        }
    };
}

slot_kind!(bool, "Bool", bool_slots);
slot_kind!(f64, "f64", number_slots);
slot_kind!(String, "String", text_slots);
slot_kind!(u32, "u32", u32_slots);
slot_kind!(i32, "i32", i32_slots);
slot_kind!(usize, "usize", usize_slots);

pub struct Slot<T> {
    signal: Signal<T>,
}

impl<T: SlotKind> Slot<T> {
    pub fn get(&self) -> T {
        self.signal.get()
    }

    pub fn set(&self, value: T) {
        self.signal.set(value);
    }

    pub fn update(&self, f: impl FnOnce(&mut T)) {
        self.signal.update(f);
    }
}

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        Self {
            signal: self.signal.clone(),
        }
    }
}

pub type ComponentHandle = Rc<RefCell<Component>>;

#[derive(Clone, Debug, PartialEq)]
pub enum FrameworkCommand {
    SetAlwaysOnTop(bool),
    OpenWindow(String),
    Exit,
    CloseWindow,
    DragWindow,
    ShowWindow,
    HideWindow,
    FocusWindow,
    App(&'static str),
}

pub type CommandSink = Rc<dyn Fn(FrameworkCommand) -> Result<(), CoreError>>;

pub struct Component {
    graph: ReactiveHandle,
    external: Signal<u64>,
    scope: Scope,
    state_names: Vec<(&'static str, &'static str)>,
    bool_slots: HashMap<&'static str, Signal<bool>>,
    number_slots: HashMap<&'static str, Signal<f64>>,
    text_slots: HashMap<&'static str, Signal<String>>,
    u32_slots: HashMap<&'static str, Signal<u32>>,
    i32_slots: HashMap<&'static str, Signal<i32>>,
    usize_slots: HashMap<&'static str, Signal<usize>>,
    event_calls: HashMap<FunctionName, Rc<dyn EventCall>>,
    command_sink: Option<CommandSink>,
    next_timer: u64,
    pending_timers: Vec<TimerRequest>,
    pending_cancels: Vec<TimerId>,
}

impl Component {
    pub fn new(graph: ReactiveHandle) -> Self {
        let external = graph.signal(0);
        Self {
            graph,
            external,
            scope: Scope::root(),
            state_names: Vec::new(),
            bool_slots: HashMap::new(),
            number_slots: HashMap::new(),
            text_slots: HashMap::new(),
            u32_slots: HashMap::new(),
            i32_slots: HashMap::new(),
            usize_slots: HashMap::new(),
            event_calls: HashMap::new(),
            command_sink: None,
            next_timer: 0,
            pending_timers: Vec::new(),
            pending_cancels: Vec::new(),
        }
    }

    pub fn handle(&self) -> ReactiveHandle {
        self.graph.clone()
    }

    pub fn signal<T: 'static>(&self, value: T) -> Signal<T> {
        self.graph.signal(value)
    }

    pub fn slot<T: SlotKind>(
        &mut self,
        name: &'static str,
        initial: T,
    ) -> Result<Slot<T>, CoreError> {
        if let Some(signal) = T::table(self).get(name) {
            return Ok(Slot {
                signal: signal.clone(),
            });
        }
        if let Some((_, found)) = self
            .state_names
            .iter()
            .find(|(existing, _)| *existing == name)
        {
            return Err(CoreError::StateType {
                name,
                expected: T::TYPE,
                found,
            });
        }
        let signal = self.graph.signal(initial);
        T::table(self).insert(name, signal.clone());
        self.state_names.push((name, T::TYPE));
        Ok(Slot { signal })
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.state_names.iter().map(|(name, _)| *name).collect()
    }

    pub fn state_type(&self, name: &str) -> Option<&'static str> {
        self.state_names
            .iter()
            .find(|(existing, _)| *existing == name)
            .map(|(_, ty)| *ty)
    }

    pub fn state_text(&self, name: &str) -> Result<String, CoreError> {
        let ty = self
            .state_type(name)
            .ok_or_else(|| CoreError::UnknownState(name.to_owned()))?;
        if ty == <bool as SlotKind>::TYPE {
            Ok(self.bool_slots[name].get().to_string())
        } else if ty == <f64 as SlotKind>::TYPE {
            Ok(self.number_slots[name].get().to_string())
        } else if ty == <String as SlotKind>::TYPE {
            Ok(self.text_slots[name].get())
        } else if ty == <u32 as SlotKind>::TYPE {
            Ok(self.u32_slots[name].get().to_string())
        } else if ty == <i32 as SlotKind>::TYPE {
            Ok(self.i32_slots[name].get().to_string())
        } else {
            Ok(self.usize_slots[name].get().to_string())
        }
    }

    pub fn set_state_text(&mut self, name: &str, text: &str) -> Result<(), CoreError> {
        let ty = self
            .state_type(name)
            .ok_or_else(|| CoreError::UnknownState(name.to_owned()))?;
        let invalid = |expected| CoreError::InvalidValue {
            name: name.to_owned(),
            value: text.to_owned(),
            expected,
        };
        if ty == <bool as SlotKind>::TYPE {
            let value = text.parse::<bool>().map_err(|_| invalid(ty))?;
            self.bool_slots[name].set(value);
        } else if ty == <f64 as SlotKind>::TYPE {
            let value = text.parse::<f64>().map_err(|_| invalid(ty))?;
            self.number_slots[name].set(value);
        } else if ty == <String as SlotKind>::TYPE {
            self.text_slots[name].set(text.to_owned());
        } else if ty == <u32 as SlotKind>::TYPE {
            let value = text.parse::<u32>().map_err(|_| invalid(ty))?;
            self.u32_slots[name].set(value);
        } else if ty == <i32 as SlotKind>::TYPE {
            let value = text.parse::<i32>().map_err(|_| invalid(ty))?;
            self.i32_slots[name].set(value);
        } else {
            let value = text.parse::<usize>().map_err(|_| invalid(ty))?;
            self.usize_slots[name].set(value);
        }
        Ok(())
    }

    pub fn touch(&self) {
        self.external.update(|count| *count += 1);
    }

    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = scope;
    }

    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    pub fn set_command_sink(&mut self, sink: CommandSink) {
        self.command_sink = Some(sink);
    }

    pub fn call(&mut self, command: FrameworkCommand) -> Result<(), CoreError> {
        match &self.command_sink {
            Some(sink) => sink(command),
            None => Err(CoreError::Unsupported("command sink")),
        }
    }

    pub fn register_event_call(
        &mut self,
        name: impl Into<FunctionName>,
        call: impl EventCall + 'static,
    ) {
        self.event_calls.insert(name.into(), Rc::new(call));
    }

    pub fn event_call(&self, name: &FunctionName) -> Option<Rc<dyn EventCall>> {
        self.event_calls.get(name).map(Rc::clone)
    }

    fn allocate_timer(&mut self) -> TimerId {
        let id = TimerId::new(self.next_timer);
        self.next_timer += 1;
        id
    }

    pub fn every(
        &mut self,
        interval_ms: f64,
        function: impl Into<FunctionName>,
    ) -> Result<TimerId, CoreError> {
        let id = self.allocate_timer();
        self.pending_timers.push(TimerRequest {
            id,
            interval_ms,
            kind: TimerKind::Every,
            function: function.into(),
        });
        Ok(id)
    }

    pub fn after(
        &mut self,
        interval_ms: f64,
        function: impl Into<FunctionName>,
    ) -> Result<TimerId, CoreError> {
        let id = self.allocate_timer();
        self.pending_timers.push(TimerRequest {
            id,
            interval_ms,
            kind: TimerKind::Once,
            function: function.into(),
        });
        Ok(id)
    }

    pub fn cancel(&mut self, id: TimerId) -> Result<(), CoreError> {
        self.pending_cancels.push(id);
        Ok(())
    }

    pub fn take_timers(&mut self) -> Vec<TimerRequest> {
        std::mem::take(&mut self.pending_timers)
    }

    pub fn take_cancels(&mut self) -> Vec<TimerId> {
        std::mem::take(&mut self.pending_cancels)
    }
}

pub trait EventCall {
    fn call(&self, component: &mut Component) -> Result<(), CoreError>;
}

impl<F> EventCall for F
where
    F: Fn(&mut Component) -> Result<(), CoreError>,
{
    fn call(&self, component: &mut Component) -> Result<(), CoreError> {
        self(component)
    }
}

pub fn noop_event(_component: &mut Component) -> Result<(), CoreError> {
    Ok(())
}

pub trait HostCommand {
    type Arguments;
    const NAME: &'static str;
}

pub trait Host {
    fn call(&mut self, name: &'static str) -> Result<(), CoreError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use brul_reactive::Reactive;

    #[test]
    fn a_typed_slot_roundtrips_through_text_only_at_the_input_edge() {
        let reactive = Reactive::new();
        let mut component = Component::new(reactive.handle());
        let count = component.slot("count", 1_u32).expect("declared");
        assert_eq!(component.names(), vec!["count"]);
        assert_eq!(component.state_text("count").unwrap(), "1");
        component.set_state_text("count", "7").expect("parsed");
        assert_eq!(count.get(), 7);
        assert_eq!(
            component.set_state_text("count", "abc"),
            Err(CoreError::InvalidValue {
                name: "count".to_owned(),
                value: "abc".to_owned(),
                expected: "u32",
            })
        );
    }

    #[test]
    fn a_slot_cannot_be_redeclared_with_another_type() {
        let reactive = Reactive::new();
        let mut component = Component::new(reactive.handle());
        component.slot("shown", true).expect("declared");
        assert!(matches!(
            component.slot("shown", 1.0_f64),
            Err(CoreError::StateType {
                name: "shown",
                expected: "f64",
                found: "Bool",
            })
        ));
    }
}
