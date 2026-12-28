use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use brul_frame::GpuContext;

use super::ComponentHandle;
use super::event::EventQueue;
use super::hooks::Hooks;
use super::slot::Slots;
use super::state::{AttachState, StateId};
use super::structure::Structure;
use super::{Built, Capability, Clipboard, EventSink, ViewError};

#[derive(Clone)]
pub struct Services<A = ()> {
    pub app: Rc<A>,
    pub event_sink: Option<Arc<dyn EventSink>>,
    pub clipboard: Option<Rc<dyn Clipboard>>,
    pub gpu: Option<GpuContext>,
}

impl Default for Services<()> {
    fn default() -> Self {
        Self {
            app: Rc::new(()),
            event_sink: None,
            clipboard: None,
            gpu: None,
        }
    }
}

pub struct BuildParts<A = ()> {
    pub queue: EventQueue,
    pub structures: Vec<Structure<A>>,
    pub components: Vec<ComponentHandle>,
    pub capabilities: Vec<Hooks<A>>,
}

pub struct Build<A = ()> {
    slots: Option<Rc<Slots<A>>>,
    queue: EventQueue,
    app: Rc<A>,
    event_sink: Option<Arc<dyn EventSink>>,
    gpu: Option<GpuContext>,
    structures: Vec<Structure<A>>,
    components: Vec<ComponentHandle>,
    capabilities: Vec<Hooks<A>>,
    state: Option<StateId>,
}

impl<A> Build<A> {
    pub fn new(services: Services<A>) -> Self {
        Self::with_slots(None, services)
    }

    pub fn with_queue(services: Services<A>, queue: EventQueue) -> Self {
        Self::with_slots_and_queue(None, services, queue)
    }

    pub fn with_slots(slots: Option<Rc<Slots<A>>>, services: Services<A>) -> Self {
        Self::with_slots_and_queue(slots, services, EventQueue::default())
    }

    pub fn with_slots_and_queue(
        slots: Option<Rc<Slots<A>>>,
        services: Services<A>,
        queue: EventQueue,
    ) -> Self {
        let Services {
            app,
            event_sink,
            clipboard: _,
            gpu,
        } = services;
        Self {
            slots,
            queue,
            app,
            event_sink,
            gpu,
            structures: Vec::new(),
            components: Vec::new(),
            capabilities: Vec::new(),
            state: None,
        }
    }

    pub fn app(&self) -> &A {
        &self.app
    }

    pub fn event_sink(&self) -> Option<Arc<dyn EventSink>> {
        self.event_sink.clone()
    }

    pub fn gpu(&self) -> Option<GpuContext> {
        self.gpu.clone()
    }

    pub fn state_id(&self) -> StateId {
        self.state.expect("view capability state")
    }

    pub fn capability(
        &mut self,
        capability: Capability<'_, A>,
    ) -> Result<Option<Built>, ViewError> {
        match capability {
            Capability::View {
                state,
                parent,
                instance,
            } => {
                let previous = self.state.replace(state);
                let built = super::component::instance(self, &parent, instance);
                self.state = previous;
                built.map(Some)
            }
            Capability::Hooks(hooks) => {
                self.capabilities.push(hooks);
                Ok(None)
            }
        }
    }

    pub fn attach_cell<T: 'static>(&self) -> &RefCell<Option<T>>
    where
        A: AttachState<T>,
    {
        self.app.attach_cell()
    }

    pub fn slots(&self) -> Option<Rc<Slots<A>>> {
        self.slots.clone()
    }

    pub(crate) fn replace_slots(&mut self, slots: Option<Rc<Slots<A>>>) -> Option<Rc<Slots<A>>> {
        std::mem::replace(&mut self.slots, slots)
    }

    pub fn register(&mut self, structure: Structure<A>) {
        self.structures.push(structure);
    }

    pub fn register_component(&mut self, component: ComponentHandle) {
        self.components.push(component);
    }

    pub fn last_component(&self) -> Option<&ComponentHandle> {
        self.components.last()
    }

    pub fn finish(self) -> BuildParts<A> {
        BuildParts {
            queue: self.queue,
            structures: self.structures,
            components: self.components,
            capabilities: self.capabilities,
        }
    }
}
