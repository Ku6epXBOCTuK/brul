use super::*;

impl Ui {
    pub(super) fn prune_components(&mut self) {
        let mut live: HashSet<*const RefCell<crate::Component>> = HashSet::new();
        live.insert(Rc::as_ptr(&self.component));
        for owner in self.owners.entries() {
            live.extend(owner.components().iter().map(Rc::as_ptr));
            if let ElementOwner::Structure(owner) = owner {
                live.insert(Rc::as_ptr(&owner.structure.component));
            }
        }
        for handler in &self.window_handlers {
            live.insert(Rc::as_ptr(&handler.component));
        }
        self.components
            .retain(|owned| live.contains(&Rc::as_ptr(&owned.component)));
    }

    #[cfg(test)]
    pub(crate) fn theme(&self) -> ThemeIndex {
        self.tree.borrow().theme()
    }

    pub(crate) fn set_theme(&mut self, theme: ThemeIndex) {
        if self.tree.borrow().theme() == theme {
            return;
        }
        self.tree.borrow_mut().set_theme(theme);
        let parents = self
            .owners
            .entries()
            .filter_map(|owner| match owner {
                ElementOwner::Structure(owner) => Some(owner.structure.parent),
                _ => None,
            })
            .collect::<Vec<_>>();
        let mut requests = self.requests.borrow_mut();
        for parent in parents {
            if !requests.contains(&parent) {
                requests.push(parent);
            }
        }
    }

    pub fn dispatch(&mut self, events: &[DispatchEvent]) -> Result<Vec<WindowCommand>, RunError> {
        let mut window_raw_done = false;
        for event in events {
            match event {
                DispatchEvent::Raw(raw) => {
                    if !window_raw_done {
                        self.dispatch_window_raw(raw)?;
                        window_raw_done = true;
                    }
                    self.dispatch_widget_raw(raw)?;
                }
                DispatchEvent::Semantic(semantic) => match &semantic.event {
                    Event::Timer { owner, function } => {
                        let component = self
                            .components
                            .iter()
                            .find(|owned| owned.owner == *owner)
                            .map(|owned| Rc::clone(&owned.component));
                        if let Some(component) = component {
                            let handler_call = component.borrow().event_call(function);
                            if let Some(handler_call) = handler_call {
                                call(&component, handler_call.as_ref(), Vec::new())?;
                            }
                        }
                    }
                    Event::Close { .. } => self.close()?,
                    _ => self.dispatch_event(semantic)?,
                },
            }
            self.pump_events()?;
        }
        Ok(self.take_commands())
    }

    pub fn dispatch_raw(&mut self, events: &[RawUiEvent]) -> Result<Vec<WindowCommand>, RunError> {
        let mut window_raw_done = false;
        for event in events {
            if !window_raw_done {
                self.dispatch_window_raw(event)?;
                window_raw_done = true;
            }
            self.dispatch_widget_raw(event)?;
            self.pump_events()?;
        }
        Ok(self.take_commands())
    }

    fn dispatch_window_raw(&self, event: &RawUiEvent) -> Result<(), RunError> {
        let kind = event.event.kind().dispatch_kind();
        self.dispatch_capabilities(
            &[EventTarget::Window],
            event,
            |hooks| hooks.raw_events.contains(kind),
            |hooks, context, event| (hooks.raw_event)(context, event),
        )?;
        Ok(())
    }

    fn dispatch_widget_raw(&self, event: &RawUiEvent) -> Result<(), RunError> {
        let EventTarget::Widget(id) = event.target else {
            return Ok(());
        };
        let path = DispatchPath::widget_capabilities(&self.tree.borrow(), id);
        let kind = event.event.kind().dispatch_kind();
        self.dispatch_capabilities(
            &path,
            event,
            |hooks| hooks.raw_events.contains(kind),
            |hooks, context, event| (hooks.raw_event)(context, event),
        )?;
        Ok(())
    }

    fn pump_events(&mut self) -> Result<(), RunError> {
        for _ in 0..EVENT_DEPTH {
            let Some(pending) = self.queue.take() else {
                return Ok(());
            };
            match pending {
                runtime::Pending::Component(event) => {
                    call(&event.component, event.call.as_ref(), event.arguments)?;
                }
                runtime::Pending::Ui(event) => self.dispatch_event(&event)?,
                runtime::Pending::Raw(event) => {
                    if event.target == EventTarget::Window {
                        self.dispatch_window_raw(&event)?;
                    }
                    self.dispatch_widget_raw(&event)?;
                }
            }
        }
        Err(RunError::EventDepth)
    }

    fn dispatch_capabilities<E>(
        &self,
        targets: &[EventTarget],
        event: &E,
        accepts: impl Fn(&Hooks) -> bool,
        invoke: impl Fn(&Hooks, &CapabilityContext, &E) -> HookResult,
    ) -> HookResult {
        let handled = Rc::new(Cell::new(false));
        let mut result = Dispatch::CONTINUE;
        'targets: for target in targets {
            for owner in self.owners.capabilities(target) {
                if !accepts(&owner.hooks) {
                    continue;
                }
                let context = capability_context(
                    &self.context(),
                    *target,
                    owner.state,
                    Rc::clone(&owner.hooks.component),
                    Some(Rc::clone(&handled)),
                );
                let dispatch = invoke(&owner.hooks, &context, event)?;
                self.drain_hover();
                if dispatch.is_handled() {
                    handled.set(true);
                }
                result = result | dispatch;
                if dispatch.stops_capabilities() {
                    break 'targets;
                }
            }
        }
        Ok(result)
    }

    fn drain_hover(&self) {
        for event in self.tree.borrow_mut().refresh_hover() {
            match event {
                DispatchEvent::Raw(raw) => self.queue.push(raw),
                DispatchEvent::Semantic(semantic) => self.queue.push(semantic),
            }
        }
    }

    fn dispatch_event(&self, event: &UiEvent) -> Result<(), RunError> {
        let path = DispatchPath::new(&self.tree.borrow(), event.target);
        let kind = event.event.kind().dispatch_kind();
        let dispatch = self.dispatch_capabilities(
            &path.capabilities,
            event,
            |hooks| hooks.events.contains(kind),
            |hooks, context, event| (hooks.event)(context, event),
        )?;
        if dispatch.stops_scripts() {
            return Ok(());
        }
        for target in &path.handlers {
            if let Some(handler) = self.handler_index.get(&(*target, kind)) {
                call(&handler.component, handler.call.as_ref(), arguments(event))?;
            }
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), RunError> {
        match self
            .handler_index
            .get(&(EventTarget::Window, EventKind::Close))
        {
            Some(handler) => call(&handler.component, handler.call.as_ref(), Vec::new())?,
            None => self.commands.borrow_mut().push(WindowCommand::Close),
        }
        Ok(())
    }

    pub(crate) fn widget_component(&self, state: StateId) -> Option<ComponentHandle> {
        self.states.borrow().owner(state)
    }

    pub(crate) fn call_widget_event(
        &self,
        state: StateId,
        event: &str,
        arguments: Vec<Value>,
    ) -> Result<bool, RunError> {
        let Some(component) = self.widget_component(state) else {
            return Ok(false);
        };
        let Some(function) = component.borrow().event_call(&FunctionName::from(event)) else {
            return Ok(false);
        };
        let arguments = arguments.into_iter().map(Dyn::from).collect();
        call(&component, function.as_ref(), arguments)?;
        Ok(true)
    }

    fn take_commands(&mut self) -> Vec<WindowCommand> {
        schedule_timers(&self.components, &self.active, &self.commands);
        let mut commands = std::mem::take(&mut *self.commands.borrow_mut());
        commands.extend(std::mem::take(&mut *self.lifecycle.borrow_mut()));
        commands
    }

    pub fn settle(&mut self) -> Result<(), RunError> {
        self.pump_events()?;
        self.drain_hover();
        self.pump_events()?;
        let requests = std::mem::take(&mut *self.requests.borrow_mut());
        if requests.is_empty() {
            return Ok(());
        }
        let mut pending = Pending::new(
            std::mem::take(&mut self.owners),
            Rc::clone(&self.states),
            self.event_sink.clone(),
            self.clipboard.clone(),
            self.queue.clone(),
        );
        let mut changed = false;
        let theme = self.tree.borrow().theme();
        for parent in requests {
            changed |= pending.rebuild(parent, &self.tree, theme)?;
        }
        let Pending { owners, staged, .. } = pending;
        self.owners = owners;
        if changed {
            self.rebind(staged);
        }
        self.drain_hover();
        self.pump_events()?;
        Ok(())
    }
}

pub(crate) fn apply_prop(prop: &PropBinding) {
    let previous = prop.component.borrow().scope().clone();
    prop.component.borrow_mut().set_scope(prop.scope.clone());
    let value = match prop.expression.evaluate(&mut prop.component.borrow_mut()) {
        Ok(value) => Some(value),
        Err(error) => {
            log::error!("binding expression failed: {error}");
            None
        }
    };
    let id = prop.target.borrow().id(prop.name);
    if let Some(value) = value
        && accepts_prop(&value, &prop.ty)
        && let Some(id) = id
        && let Err(error) = prop.target.borrow_mut().assign_property(id, value)
    {
        log::error!("property assignment failed: {error}");
    }
    prop.component.borrow_mut().set_scope(previous);
}
