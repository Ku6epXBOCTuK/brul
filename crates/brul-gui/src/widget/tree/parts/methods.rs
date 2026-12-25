use super::*;
fn same_class_table(
    a: Option<fn() -> &'static [Class]>,
    b: Option<fn() -> &'static [Class]>,
) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => std::ptr::fn_addr_eq(a, b),
        _ => false,
    }
}

impl WidgetTree {
    pub fn new(root: Widget) -> Self {
        Self::with_theme(root, ThemeIndex::new(0))
    }

    pub fn with_theme(root: Widget, theme: ThemeIndex) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            index: HashMap::new(),
            free: Vec::new(),
            root: Slot(0),
            root_scroll: false,
            geometry: None,
            scene: None,
            scene_stale: false,
            pending: Dirty::all(),
            last_patch: None,
            texts: HashMap::new(),
            hovered: Vec::new(),
            pointer: None,
            hover_dirty: false,
            pressed: Vec::new(),
            hit_scratch: HitScratch::default(),
            focused: None,
            modal_focus: None,
            modifiers: KeyModifiers::default(),
            geometry_dirty: HashSet::new(),
            visual_dirty: HashSet::new(),
            reshape: HashSet::new(),
            painters: HashMap::new(),
            painter_tokens: HashMap::new(),
            next_painter_token: 1,
            ime_caret_areas: HashMap::new(),
            stale: HashSet::new(),
            rebuild: true,
            layout_dirty: true,
            active_transitions: 0,
            external_animating: false,
            layouter: Layouter::new(),
            theme,
            theme_check: None,
        };
        tree.root = tree.insert_with_source(root, None, None);
        tree
    }

    #[cfg(debug_assertions)]
    pub fn debug_path(&self, id: WidgetId) -> String {
        let Some(slot) = self.index.get(&id).copied() else {
            return format!("Widget({})", id.get());
        };
        let path = self.path_to(slot);
        let source = self.nodes[slot.index()].source.unwrap_or("unknown.brul");
        let segments = path
            .iter()
            .enumerate()
            .map(|(index, &current)| {
                let node = &self.nodes[current.index()];
                let name = node.name.unwrap_or_else(|| match node.data.kind() {
                    WidgetKind::View => "View",
                    WidgetKind::Structure => "Structure",
                    WidgetKind::Text => "Text",
                    WidgetKind::Image => "Image",
                    WidgetKind::Canvas => "Canvas",
                    WidgetKind::PlatformView => "PlatformView",
                });
                let ordinal = if index == 0 {
                    1
                } else {
                    self.nodes[path[index - 1].index()]
                        .children
                        .iter()
                        .position(|&child| child == current)
                        .map_or(1, |position| position + 1)
                };
                format!("{}:{}", name, debug_ordinal(ordinal))
            })
            .collect::<Vec<_>>()
            .join(" > ");
        format!("Widget({}) {source} > {segments}", id.get())
    }

    #[cfg(debug_assertions)]
    pub fn debug_target(&self, target: EventTarget) -> String {
        match target {
            EventTarget::Window => "Window".to_owned(),
            EventTarget::Widget(id) => self.debug_path(id),
        }
    }

    fn insert(&mut self, widget: Widget) -> Slot {
        self.insert_with_source(widget, None, None)
    }

    fn insert_with_source(
        &mut self,
        widget: Widget,
        inherited: Option<&'static str>,
        parent: Option<Slot>,
    ) -> Slot {
        let Widget {
            id,
            data,
            children,
            layout,
            border_mode,
            styles,
            class_table,
            class_theme_count,
            class_indices,
            state,
            offset,
            anchor,
            drag_region,
            focusable,
            z_order,
            modal,
            effect,
            #[cfg(debug_assertions)]
            name,
            #[cfg(debug_assertions)]
            source,
        } = widget;
        #[cfg(debug_assertions)]
        let source = source.or(inherited);
        #[cfg(not(debug_assertions))]
        let source = inherited;
        let mut slots = Vec::with_capacity(children.len());
        for child in children {
            slots.push(self.insert_with_source(child, source, None));
        }
        let (class, shown) = self.resolve_shown(
            &styles,
            state,
            class_table,
            class_theme_count,
            &class_indices,
        );
        let node = Node {
            id,
            data,
            layout,
            styles,
            class_table,
            class_theme_count,
            class_indices,
            class_name: None,
            class_resolver: None,
            class,
            state,
            offset,
            anchor,
            drag_region,
            focusable,
            z_order,
            modal,
            effect,
            #[cfg(debug_assertions)]
            name,
            #[cfg(debug_assertions)]
            source,
            scroll: None,
            parent,
            border_mode,
            children: slots,
            transition: None,
            shown,
        };
        let slot = match self.free.pop() {
            Some(slot) => {
                self.nodes[slot.index()] = node;
                slot
            }
            None => {
                self.nodes.push(node);
                Slot((self.nodes.len() - 1) as u32)
            }
        };
        let count = self.nodes[slot.index()].children.len();
        for index in 0..count {
            let child = self.nodes[slot.index()].children[index];
            self.nodes[child.index()].parent = Some(slot);
        }
        self.index.insert(id, slot);
        self.sync_scroll(slot);
        self.stale.insert(slot);
        slot
    }

    fn resolve_shown(
        &self,
        styles: &StyleSet,
        state: WidgetState,
        class_table: Option<fn() -> &'static [Class]>,
        class_theme_count: usize,
        class_indices: &[usize],
    ) -> (Option<Class>, WidgetStyle) {
        let class = static_class(self.theme, class_table, class_theme_count, class_indices);
        let mut applied = styles.clone();
        if let Some(class) = &class {
            applied.apply_layers(&class.style, class.transitions);
        }
        (class, applied.resolve(state))
    }

    fn extract(&mut self, slot: Slot) -> Widget {
        let children = std::mem::take(&mut self.nodes[slot.index()].children);
        let children = children
            .into_iter()
            .map(|child| self.extract(child))
            .collect();
        self.release_transition(slot);
        let node = &mut self.nodes[slot.index()];
        // NOTE: the slot is freed and refilled by insert, so the placeholder never reaches a snapshot
        let data = std::mem::replace(&mut node.data, Content::View);
        let widget = Widget {
            id: node.id,
            data,
            children,
            layout: node.layout.clone(),
            border_mode: node.border_mode,
            styles: node.styles.clone(),
            class_table: node.class_table,
            class_theme_count: node.class_theme_count,
            class_indices: node.class_indices.clone(),
            state: node.state,
            offset: node.offset,
            anchor: node.anchor,
            drag_region: node.drag_region,
            focusable: node.focusable,
            z_order: node.z_order,
            modal: node.modal,
            effect: node.effect.clone(),
            #[cfg(debug_assertions)]
            name: node.name,
            #[cfg(debug_assertions)]
            source: node.source,
        };
        self.index.remove(&widget.id);
        self.ime_caret_areas.remove(&widget.id);
        self.free.push(slot);
        widget
    }

    fn remove(&mut self, slot: Slot) {
        let id = self.nodes[slot.index()].id;
        self.ime_caret_areas.remove(&id);
        if self.focused == Some(id) {
            self.focused = None;
        }
        if self.modal_focus == Some(id) {
            self.modal_focus = None;
        }
        let children = std::mem::take(&mut self.nodes[slot.index()].children);
        for child in children {
            self.remove(child);
        }
        self.release_transition(slot);
        self.index.remove(&self.nodes[slot.index()].id);
        self.free.push(slot);
    }

    pub(super) fn focused_slot(&self) -> Option<Slot> {
        self.focused.and_then(|id| self.index.get(&id).copied())
    }

    pub fn platform_view(&self, id: WidgetId) -> Option<PlatformViewId> {
        match &self.node(id)?.data {
            Content::PlatformView(spec) => Some(spec.id),
            _ => None,
        }
    }

    pub fn focused_platform_view(&self) -> Option<PlatformViewId> {
        let slot = self.focused_slot()?;
        match &self.nodes[slot.index()].data {
            Content::PlatformView(spec) => Some(spec.id),
            _ => None,
        }
    }

    pub(super) fn node(&self, id: WidgetId) -> Option<&Node> {
        self.index.get(&id).map(|slot| &self.nodes[slot.index()])
    }

    pub(super) fn node_mut(&mut self, id: WidgetId) -> Option<&mut Node> {
        let slot = *self.index.get(&id)?;
        Some(&mut self.nodes[slot.index()])
    }

    pub(super) fn set_transition(&mut self, slot: Slot, transition: Option<Transition>) {
        let was_active = self.nodes[slot.index()].transition.is_some();
        let is_active = transition.is_some();
        match (was_active, is_active) {
            (false, true) => self.active_transitions += 1,
            (true, false) => self.active_transitions -= 1,
            _ => {}
        }
        self.nodes[slot.index()].transition = transition;
    }

    fn release_transition(&mut self, slot: Slot) {
        if self.nodes[slot.index()].transition.take().is_some() {
            self.active_transitions -= 1;
        }
    }

    pub fn set_root_scroll(&mut self, scroll: bool) {
        self.root_scroll = scroll;
        self.sync_scroll(self.root);
    }

    pub fn replace_root(&mut self, root: Widget) {
        self.nodes.clear();
        self.index.clear();
        self.painters.clear();
        self.ime_caret_areas.clear();
        self.free.clear();
        self.stale.clear();
        self.active_transitions = 0;
        self.geometry = None;
        self.clear_interaction();
        self.root = self.insert(root);
        self.invalidate();
    }

    pub fn replace_children(
        &mut self,
        parent: WidgetId,
        start: usize,
        count: usize,
        children: Vec<Widget>,
    ) -> bool {
        let Some(slot) = self.index.get(&parent).copied() else {
            return false;
        };
        if !self.nodes[slot.index()].data.is_group() {
            return false;
        }
        let current = self.nodes[slot.index()].children.len();
        if start > current || count > current - start {
            return false;
        }
        self.clear_interaction();
        let removed: Vec<Slot> = self.nodes[slot.index()]
            .children
            .splice(start..start + count, [])
            .collect();
        for child in removed {
            self.remove(child);
        }
        let mut inserted = Vec::with_capacity(children.len());
        for child in children {
            inserted.push(self.insert(child));
        }
        self.nodes[slot.index()]
            .children
            .splice(start..start, inserted);
        self.stale.insert(slot);
        self.invalidate();
        true
    }

    pub fn replace_all_children(&mut self, parent: WidgetId, children: Vec<Widget>) -> bool {
        let Some(slot) = self.index.get(&parent).copied() else {
            return false;
        };
        if !self.nodes[slot.index()].data.is_group() {
            return false;
        }
        let old = std::mem::take(&mut self.nodes[slot.index()].children);
        let order: Vec<WidgetId> = old
            .iter()
            .map(|&child| self.nodes[child.index()].id)
            .collect();
        let mut old_by_id: HashMap<WidgetId, Slot> = old
            .into_iter()
            .map(|child| (self.nodes[child.index()].id, child))
            .collect();
        let mut paint = Vec::new();
        let mut layout = order != children.iter().map(Widget::id).collect::<Vec<_>>();
        let mut next = Vec::with_capacity(children.len());
        for child in children {
            let id = child.id();
            if let Some(existing) = old_by_id.remove(&id) {
                layout |= self.reconcile_node(existing, child, &mut paint);
                next.push(existing);
            } else {
                next.push(self.insert_with_source(child, None, Some(slot)));
                layout = true;
            }
        }
        layout |= !old_by_id.is_empty();
        for (_, removed) in old_by_id {
            self.remove(removed);
        }
        for &child in &next {
            self.nodes[child.index()].parent = Some(slot);
        }
        self.nodes[slot.index()].children = next;
        if layout {
            self.clear_interaction();
            self.invalidate();
        } else {
            for id in paint {
                self.mark_dirty(id);
            }
        }
        true
    }

    fn reconcile_node(&mut self, slot: Slot, widget: Widget, paint: &mut Vec<WidgetId>) -> bool {
        let id = widget.id();
        let node = &self.nodes[slot.index()];
        let mut layout = node.layout != widget.layout
            || node.border_mode != widget.border_mode
            || node.offset != widget.offset
            || node.anchor != widget.anchor
            || node.focusable != widget.focusable
            || node.modal != widget.modal;
        let (class, shown) = self.resolve_shown(
            &widget.styles,
            widget.state,
            widget.class_table,
            widget.class_theme_count,
            &widget.class_indices,
        );
        let data_changed = !node.data.same(&widget.data);
        let shaped_changed = data_changed
            || node.styles != widget.styles
            || !same_class_table(node.class_table, widget.class_table)
            || node.class_theme_count != widget.class_theme_count
            || node.class_indices != widget.class_indices
            || node.class != class;
        let changed = shaped_changed
            || node.state != widget.state
            || node.drag_region != widget.drag_region
            || node.z_order != widget.z_order
            || node.effect != widget.effect;
        if matches!(widget.data, Content::Text { .. }) && shaped_changed {
            layout = true;
        }
        if changed {
            paint.push(id);
        }
        {
            let node = &mut self.nodes[slot.index()];
            node.data = widget.data;
            node.layout = widget.layout;
            node.border_mode = widget.border_mode;
            node.styles = widget.styles;
            node.class_table = widget.class_table;
            node.class_theme_count = widget.class_theme_count;
            node.class_indices = widget.class_indices;
            node.class = class;
            node.state = widget.state;
            node.offset = widget.offset;
            node.anchor = widget.anchor;
            node.drag_region = widget.drag_region;
            node.focusable = widget.focusable;
            node.z_order = widget.z_order;
            node.modal = widget.modal;
            node.effect = widget.effect;
            node.shown = shown;
            #[cfg(debug_assertions)]
            {
                node.name = widget.name;
                node.source = widget.source;
            }
        }
        if changed {
            self.sync_scroll(slot);
        }
        let old = std::mem::take(&mut self.nodes[slot.index()].children);
        let order: Vec<WidgetId> = old
            .iter()
            .map(|&child| self.nodes[child.index()].id)
            .collect();
        let mut old_by_id: HashMap<WidgetId, Slot> = old
            .into_iter()
            .map(|child| (self.nodes[child.index()].id, child))
            .collect();
        layout |= order != widget.children.iter().map(Widget::id).collect::<Vec<_>>();
        let mut next = Vec::with_capacity(widget.children.len());
        for child in widget.children {
            let child_id = child.id();
            if let Some(existing) = old_by_id.remove(&child_id) {
                layout |= self.reconcile_node(existing, child, paint);
                next.push(existing);
            } else {
                next.push(self.insert_with_source(child, None, Some(slot)));
                layout = true;
            }
        }
        layout |= !old_by_id.is_empty();
        for (_, removed) in old_by_id {
            self.remove(removed);
        }
        for &child in &next {
            self.nodes[child.index()].parent = Some(slot);
        }
        self.nodes[slot.index()].children = next;
        layout
    }

    pub fn take_children(&mut self, parent: WidgetId) -> Option<Vec<Widget>> {
        let slot = *self.index.get(&parent)?;
        if !self.nodes[slot.index()].data.is_group() {
            return None;
        }
        self.clear_interaction();
        let children = std::mem::take(&mut self.nodes[slot.index()].children);
        let children = children
            .into_iter()
            .map(|child| self.extract(child))
            .collect();
        self.stale.insert(slot);
        self.invalidate();
        Some(children)
    }

    pub fn contains(&self, id: WidgetId) -> bool {
        self.index.contains_key(&id)
    }

    pub fn set_painter(&mut self, id: WidgetId, painter: Rc<dyn CanvasPainter>) -> u64 {
        if !self.index.contains_key(&id) {
            return 0;
        }
        let token = self.next_painter_token;
        self.next_painter_token = self.next_painter_token.wrapping_add(1);
        self.painters.insert(id, painter);
        self.painter_tokens.insert(id, token);
        self.mark_dirty(id);
        token
    }

    pub fn remove_painter(&mut self, id: WidgetId) {
        self.painter_tokens.remove(&id);
        if self.painters.remove(&id).is_some() {
            self.mark_dirty(id);
        }
    }

    pub fn remove_painter_token(&mut self, id: WidgetId, token: u64) {
        if self.painter_tokens.get(&id) != Some(&token) {
            return;
        }
        self.remove_painter(id);
    }

    fn invalidate(&mut self) {
        self.scene = None;
        self.geometry_dirty.clear();
        self.visual_dirty.clear();
        self.rebuild = true;
        self.layout_dirty = true;
    }
}
