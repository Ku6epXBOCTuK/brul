use super::ComponentHandle;
use super::StateId;
use super::component::Instance;
use super::hooks::Hooks;

pub enum Capability<'a, A = ()> {
    View {
        state: StateId,
        parent: ComponentHandle,
        instance: Instance<'a, A>,
    },
    Hooks(Hooks<A>),
}

impl<'a, A> Capability<'a, A> {
    pub fn view(state: StateId, parent: ComponentHandle, instance: Instance<'a, A>) -> Self {
        Self::View {
            state,
            parent,
            instance,
        }
    }

    pub fn hooks(hooks: Hooks<A>) -> Self {
        Self::Hooks(hooks)
    }
}
