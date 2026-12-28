use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use brul_frame::GpuContext;
use brul_gui::{ThemeIndex, WidgetId, WidgetTree};

use super::registry::owners;
use super::{ElementOwner, Registry};
use crate::each::apply_each;
use crate::{
    Build, BuildParts, Built, Clipboard, ComponentHandle, EventQueue, EventSink, Hooks, RowInfo,
    RunError, Services, Structure, ViewError,
};

pub(super) struct Staged<A = ()> {
    pub(super) owners: Vec<ElementOwner<A>>,
    pub(super) components: Vec<(WidgetId, ComponentHandle)>,
    pub(super) rebuilt: Vec<WidgetId>,
}

impl<A> Default for Staged<A> {
    fn default() -> Self {
        Self {
            owners: Vec::new(),
            components: Vec::new(),
            rebuilt: Vec::new(),
        }
    }
}

struct Rebuilt<A> {
    built: Built,
    rows: Vec<RowInfo>,
    structures: Vec<Structure<A>>,
    capabilities: Vec<Hooks<A>>,
    components: Vec<ComponentHandle>,
}

pub(super) struct Pending<A = ()> {
    pub(super) owners: Registry<ElementOwner<A>, A>,
    by_parent: HashMap<WidgetId, Structure<A>>,
    app: Rc<A>,
    event_sink: Option<Arc<dyn EventSink>>,
    clipboard: Option<Rc<dyn Clipboard>>,
    gpu: Option<GpuContext>,
    queue: EventQueue,
    pub(super) staged: Staged<A>,
}

impl<A> Pending<A> {
    pub(super) fn new(
        owners: Registry<ElementOwner<A>, A>,
        app: Rc<A>,
        event_sink: Option<Arc<dyn EventSink>>,
        clipboard: Option<Rc<dyn Clipboard>>,
        gpu: Option<GpuContext>,
        queue: EventQueue,
    ) -> Self {
        let by_parent = owners
            .structures()
            .map(|owner| (owner.structure.parent, owner.structure.clone()))
            .collect();
        Self {
            owners,
            by_parent,
            app,
            event_sink,
            clipboard,
            gpu,
            queue,
            staged: Staged::default(),
        }
    }

    pub(super) fn rebuild(
        &mut self,
        parent: WidgetId,
        tree: &Rc<RefCell<WidgetTree>>,
        theme: ThemeIndex,
    ) -> Result<bool, RunError> {
        let Some(structure) = self.by_parent.get(&parent).cloned() else {
            return Ok(false);
        };
        if !tree.borrow().contains(parent) {
            return Ok(false);
        }
        let old_rows = self
            .owners
            .structure_mut(parent)
            .map(|owner| std::mem::take(&mut owner.rows))
            .unwrap_or_default();
        let rebuild_struct = rebuild_structure(
            &structure,
            theme,
            &old_rows,
            Services {
                app: Rc::clone(&self.app),
                event_sink: self.event_sink.clone(),
                clipboard: self.clipboard.clone(),
                gpu: self.gpu.clone(),
            },
            self.queue.clone(),
        );

        let rebuilt = match rebuild_struct {
            Ok(rebuilt) => rebuilt,
            Err(error) => {
                if structure.each
                    && let Some(owner) = self.owners.structure_mut(parent)
                {
                    owner.rows = old_rows;
                }
                return Err(error.into());
            }
        };
        let Rebuilt {
            built,
            rows,
            structures,
            capabilities,
            components,
        } = rebuilt;
        let Built {
            widget,
            bindings,
            handlers,
            props,
        } = built;
        let mut tree = tree.borrow_mut();
        if structure.each {
            apply_each(&mut tree, parent, widget, &rows);
        } else {
            tree.replace_all_children(parent, widget.into_children());
        }
        if structure.each
            && let Some(owner) = self.owners.structure_mut(parent)
        {
            owner.rows = rows;
        }
        self.staged
            .owners
            .extend(owners(bindings, props, structures, capabilities, handlers));
        self.staged
            .components
            .extend(components.into_iter().map(|component| (parent, component)));
        self.staged.rebuilt.push(parent);
        Ok(true)
    }
}

fn rebuild_structure<A>(
    structure: &Structure<A>,
    theme: ThemeIndex,
    old_rows: &[RowInfo],
    services: Services<A>,
    queue: EventQueue,
) -> Result<Rebuilt<A>, ViewError> {
    let component = Rc::clone(&structure.component);
    let previous = *component.borrow().scope();
    component.borrow_mut().set_scope(structure.scope);
    let mut build = Build::with_slots_and_queue(structure.slots.clone(), services, queue);
    let rebuilt = (structure.rebuild)(theme, &mut build, &component, old_rows);
    let BuildParts {
        queue: _,
        structures,
        components,
        capabilities,
    } = build.finish();
    component.borrow_mut().set_scope(previous);
    let (built, rows) = rebuilt?;
    Ok(Rebuilt {
        built,
        rows,
        structures,
        capabilities,
        components,
    })
}
