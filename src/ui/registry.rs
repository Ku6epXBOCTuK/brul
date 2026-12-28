use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use brul_frame::GpuContext;
use brul_gui::{EventTarget, WidgetId, WidgetTree};
use brul_reactive::{EffectScope, ReactiveHandle};
use brul_runtime as runtime;
use brul_runtime::{CapabilityContext, Clipboard, EventQueue, Services, apply_capability};

#[cfg(test)]
use brul_reactive::Reactive;

use super::apply_prop;
use crate::{
    Binding, ComponentHandle, EventSink, Handler, Hooks, PropBinding, RowInfo, StateId, Structure,
};

pub(super) struct Context<A = ()> {
    pub(super) queue: EventQueue,
    pub(super) tree: Rc<RefCell<WidgetTree>>,
    pub(super) app: Rc<A>,
    pub(super) sink: Option<Arc<dyn EventSink>>,
    pub(super) clipboard: Option<Rc<dyn Clipboard>>,
    pub(super) gpu: Option<GpuContext>,
    pub(super) requests: Rc<RefCell<Vec<WidgetId>>>,
    pub(super) graph: ReactiveHandle,
}

pub(super) struct PropOwner {
    pub(super) binding: PropBinding,
    pub(super) components: Vec<ComponentHandle>,
}

pub(super) struct StructureOwner<A = ()> {
    pub(super) structure: Structure<A>,
    pub(super) components: Vec<ComponentHandle>,
    pub(super) rows: Vec<RowInfo>,
}

pub(super) struct CapabilityOwner<A = ()> {
    pub(super) hooks: Hooks<A>,
    pub(super) state: StateId,
}

pub(super) enum ElementOwner<A = ()> {
    Binding(Binding),
    Prop(PropOwner),
    Structure(StructureOwner<A>),
    Capability(CapabilityOwner<A>),
    Handler(Handler),
}

pub(super) trait Owner<A>: Sized {
    fn widget(&self) -> Option<WidgetId>;
    fn components(&self) -> &[ComponentHandle];
    fn replaced(&self, staged: &[Self]) -> bool {
        let widget = self.widget();
        staged.iter().any(|owner| owner.widget() == widget)
    }
    fn attach(&self, scope: &EffectScope, ctx: &Context<A>);
}

impl<A: 'static> Owner<A> for ElementOwner<A> {
    fn widget(&self) -> Option<WidgetId> {
        match self {
            Self::Binding(binding) => Some(binding.widget),
            Self::Prop(owner) => Some(owner.binding.widget),
            Self::Structure(owner) => Some(owner.structure.parent),
            Self::Capability(owner) => owner.hooks.target.widget(),
            Self::Handler(handler) => handler.widget,
        }
    }

    fn components(&self) -> &[ComponentHandle] {
        match self {
            Self::Binding(binding) => std::slice::from_ref(&binding.component),
            Self::Prop(owner) => &owner.components,
            Self::Structure(owner) => &owner.components,
            Self::Capability(owner) => std::slice::from_ref(&owner.hooks.component),
            Self::Handler(handler) => std::slice::from_ref(&handler.component),
        }
    }

    fn replaced(&self, staged: &[Self]) -> bool {
        if matches!(self, Self::Handler(_)) {
            return false;
        }
        let kind = std::mem::discriminant(self);
        let widget = self.widget();
        staged
            .iter()
            .any(|owner| std::mem::discriminant(owner) == kind && owner.widget() == widget)
    }

    fn attach(&self, scope: &EffectScope, ctx: &Context<A>) {
        match self {
            Self::Binding(binding) => attach_binding(binding, scope, ctx),
            Self::Prop(owner) => attach_prop(owner, scope, ctx),
            Self::Structure(owner) => attach_structure(owner, scope, ctx),
            Self::Capability(owner) => attach_capability(owner, scope, ctx),
            Self::Handler(_) => {}
        }
    }
}

struct Entry<O> {
    owner: O,
    _scope: EffectScope,
}

pub(super) struct Registry<O, A = ()> {
    entries: Vec<Entry<O>>,
    by_widget: HashMap<Option<WidgetId>, Vec<usize>>,
    _app: std::marker::PhantomData<A>,
}

impl<O, A> Default for Registry<O, A> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            by_widget: HashMap::new(),
            _app: std::marker::PhantomData,
        }
    }
}

impl<O: Owner<A>, A: 'static> Registry<O, A> {
    pub(super) fn bind(
        &mut self,
        parent: &EffectScope,
        ctx: &Context<A>,
        owners: impl IntoIterator<Item = O>,
    ) {
        for owner in owners {
            let scope = parent.child();
            owner.attach(&scope, ctx);
            self.by_widget
                .entry(owner.widget())
                .or_default()
                .push(self.entries.len());
            self.entries.push(Entry {
                owner,
                _scope: scope,
            });
        }
    }

    pub(super) fn retain_live(&mut self, tree: &WidgetTree, staged: &[O]) {
        self.entries.retain(|entry| {
            entry
                .owner
                .widget()
                .is_none_or(|id| tree.contains(id) && !entry.owner.replaced(staged))
        });
        self.reindex();
    }

    #[cfg(test)]
    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.by_widget.clear();
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = &O> {
        self.entries.iter().map(|entry| &entry.owner)
    }

    fn reindex(&mut self) {
        self.by_widget.clear();
        for (at, entry) in self.entries.iter().enumerate() {
            self.by_widget
                .entry(entry.owner.widget())
                .or_default()
                .push(at);
        }
    }
}

impl<A> Registry<ElementOwner<A>, A> {
    pub(super) fn capabilities(
        &self,
        target: &EventTarget,
    ) -> impl Iterator<Item = &CapabilityOwner<A>> {
        self.by_widget
            .get(&target.widget())
            .into_iter()
            .flatten()
            .filter_map(|at| match &self.entries[*at].owner {
                ElementOwner::Capability(owner) => Some(owner),
                _ => None,
            })
    }

    pub(super) fn handlers(&self) -> impl Iterator<Item = &Handler> {
        self.entries.iter().filter_map(|entry| match &entry.owner {
            ElementOwner::Handler(handler) => Some(handler),
            _ => None,
        })
    }

    pub(super) fn structures(&self) -> impl Iterator<Item = &StructureOwner<A>> {
        self.entries.iter().filter_map(|entry| match &entry.owner {
            ElementOwner::Structure(owner) => Some(owner),
            _ => None,
        })
    }

    pub(super) fn structure_mut(&mut self, parent: WidgetId) -> Option<&mut StructureOwner<A>> {
        self.entries
            .iter_mut()
            .find_map(|entry| match &mut entry.owner {
                ElementOwner::Structure(owner) if owner.structure.parent == parent => Some(owner),
                _ => None,
            })
    }
}

pub(super) fn owners<A>(
    bindings: Vec<Binding>,
    props: Vec<PropBinding>,
    structures: Vec<Structure<A>>,
    capabilities: Vec<Hooks<A>>,
    handlers: Vec<Handler>,
) -> Vec<ElementOwner<A>> {
    let mut owners = Vec::with_capacity(
        bindings.len() + props.len() + structures.len() + capabilities.len() + handlers.len(),
    );
    owners.extend(bindings.into_iter().map(ElementOwner::Binding));
    owners.extend(props.into_iter().map(|binding| {
        ElementOwner::Prop(PropOwner {
            components: vec![Rc::clone(&binding.component), Rc::clone(&binding.target)],
            binding,
        })
    }));
    owners.extend(structures.into_iter().map(|structure| {
        ElementOwner::Structure(StructureOwner {
            structure,
            components: Vec::new(),
            rows: Vec::new(),
        })
    }));
    owners.extend(capabilities.into_iter().map(|hooks| {
        ElementOwner::Capability(CapabilityOwner {
            state: hooks.state.for_target(&hooks.target),
            hooks,
        })
    }));
    owners.extend(handlers.into_iter().map(ElementOwner::Handler));
    owners
}

pub(super) fn capability_context<A>(
    ctx: &Context<A>,
    target: EventTarget,
    state: StateId,
    component: ComponentHandle,
    handled: Option<Rc<Cell<bool>>>,
) -> CapabilityContext<A> {
    CapabilityContext::new(
        Services {
            app: Rc::clone(&ctx.app),
            event_sink: ctx.sink.clone(),
            clipboard: ctx.clipboard.clone(),
            gpu: ctx.gpu.clone(),
        },
        Rc::clone(&ctx.tree),
        target,
        state,
        component,
        handled,
        ctx.queue.clone(),
    )
}

fn attach_binding<A>(binding: &Binding, scope: &EffectScope, ctx: &Context<A>) {
    let binding = binding.clone();
    let tree = Rc::clone(&ctx.tree);
    let graph = ctx.graph.clone();
    scope.run(|| {
        graph.effect(move || {
            let pending = runtime::evaluate(&binding);
            runtime::write(pending, binding.widget, &mut tree.borrow_mut());
        });
    });
}

fn attach_prop<A>(owner: &PropOwner, scope: &EffectScope, ctx: &Context<A>) {
    let prop = owner.binding.clone();
    let graph = ctx.graph.clone();
    scope.run(|| graph.effect(move || apply_prop(&prop)));
}

fn attach_structure<A>(owner: &StructureOwner<A>, scope: &EffectScope, ctx: &Context<A>) {
    let structure = owner.structure.clone();
    let requests = Rc::clone(&ctx.requests);
    let initialized = Rc::new(Cell::new(false));
    let last: Rc<Cell<Option<u64>>> = Rc::new(Cell::new(None));
    let graph = ctx.graph.clone();
    scope.run(|| {
        graph.effect(move || {
            let previous = *structure.component.borrow().scope();
            structure.component.borrow_mut().set_scope(structure.scope);
            let evaluated = structure.value.call(&mut structure.component.borrow_mut());
            structure.component.borrow_mut().set_scope(previous);
            let value = match evaluated {
                Ok(value) => Some(value),
                Err(error) => {
                    log::error!("structure expression failed: {error}");
                    None
                }
            };
            if !initialized.replace(true) {
                last.set(value);
                return;
            }
            let changed = last.take().as_ref() != value.as_ref();
            last.set(value);
            if !changed {
                return;
            }
            let mut requests = requests.borrow_mut();
            if !requests.contains(&structure.parent) {
                requests.push(structure.parent);
            }
        });
    });
}

fn owned_context<A>(ctx: &Context<A>) -> Context<A> {
    Context {
        queue: ctx.queue.clone(),
        tree: Rc::clone(&ctx.tree),
        app: Rc::clone(&ctx.app),
        sink: ctx.sink.clone(),
        clipboard: ctx.clipboard.clone(),
        gpu: ctx.gpu.clone(),
        requests: Rc::clone(&ctx.requests),
        graph: ctx.graph.clone(),
    }
}

fn attach_capability<A: 'static>(
    owner: &CapabilityOwner<A>,
    scope: &EffectScope,
    ctx: &Context<A>,
) {
    let target = owner.hooks.target;
    let state = owner.state;
    let component = Rc::clone(&owner.hooks.component);
    let cleanup = owner.hooks.cleanup;
    let params = owner.hooks.params.clone();
    let apply = owner.hooks.apply;
    let cleanup_ctx = owned_context(ctx);
    let cleanup_component = Rc::clone(&component);
    scope.on_cleanup(move || {
        let context = capability_context(
            &cleanup_ctx,
            target,
            state,
            Rc::clone(&cleanup_component),
            None,
        );
        cleanup(&context);
    });

    let apply_ctx = owned_context(ctx);
    let apply_component = Rc::clone(&component);
    let graph = ctx.graph.clone();
    scope.run(|| {
        graph.effect(move || {
            let context =
                capability_context(&apply_ctx, target, state, Rc::clone(&apply_component), None);
            if let Err(message) = apply_capability(&context, &params, apply) {
                log::error!("capability failed: {message}");
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use brul_gui::Widget;

    struct Probe {
        widget: Option<WidgetId>,
        name: &'static str,
        log: Rc<RefCell<Vec<&'static str>>>,
    }

    impl Owner<()> for Probe {
        fn widget(&self) -> Option<WidgetId> {
            self.widget
        }

        fn components(&self) -> &[ComponentHandle] {
            &[]
        }

        fn attach(&self, scope: &EffectScope, _ctx: &Context) {
            let log = Rc::clone(&self.log);
            let name = self.name;
            scope.on_cleanup(move || log.borrow_mut().push(name));
        }
    }

    fn context(tree: &Rc<RefCell<WidgetTree>>) -> Context {
        let reactive = Reactive::new();
        let graph = reactive.handle();
        Context {
            queue: EventQueue::default(),
            tree: Rc::clone(tree),
            app: Rc::new(()),
            sink: None,
            clipboard: None,
            gpu: None,
            requests: Rc::new(RefCell::new(Vec::new())),
            graph,
        }
    }

    #[test]
    fn a_new_owner_type_uses_the_shared_lifecycle() {
        let root = Widget::view(brul_gui::Direction::Column, Vec::new());
        let live = root.id();
        let dead = Widget::text("").id();
        let tree = Rc::new(RefCell::new(WidgetTree::new(root)));
        let log = Rc::new(RefCell::new(Vec::new()));
        let parent = Reactive::new().handle().scope();
        let mut registry = Registry::<Probe>::default();
        registry.bind(
            &parent,
            &context(&tree),
            [
                Probe {
                    widget: Some(live),
                    name: "live",
                    log: Rc::clone(&log),
                },
                Probe {
                    widget: Some(dead),
                    name: "dead",
                    log: Rc::clone(&log),
                },
            ],
        );
        assert!(log.borrow().is_empty());

        registry.retain_live(&tree.borrow(), &[]);
        assert_eq!(*log.borrow(), ["dead"]);

        registry.clear();
        assert_eq!(*log.borrow(), ["dead", "live"]);
    }
}
