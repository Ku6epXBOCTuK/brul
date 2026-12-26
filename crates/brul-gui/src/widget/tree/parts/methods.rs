use super::mechanism::StateChange;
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
            arena: Arena::new(),
            scratch: Scratch::default(),
            root: Slot::new(0),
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
        let Some(slot) = self.arena.slot(id) else {
            return format!("Widget({})", id.get());
        };
        let path = self.path_to(slot);
        let source = self.arena.cold(slot).source.unwrap_or("unknown.brul");
        let segments = path
            .iter()
            .enumerate()
            .map(|(index, &current)| {
                let cold = self.arena.cold(current);
                let name = cold.name.unwrap_or_else(|| match cold.data.kind() {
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
                    self.arena
                        .layout_children(path[index - 1])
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
        let start = self.scratch.insert_keys.len();
        for child in children {
            let slot = self.insert_with_source(child, source, None);
            self.scratch.insert_keys.push(slot);
        }
        let class = static_class(self.theme, class_table, class_theme_count, &class_indices);
        let hot = HotNode {
            id,
            parent,
            children: ChildRange::empty(),
            z_order,
            state,
            focusable,
        };
        let resolved_layout = Arena::resolve_layout(&layout, class.as_ref());
        let cold = ColdNode {
            data,
            layout,
            resolved_layout,
            styles,
            class_table,
            class_theme_count,
            class_indices,
            class_name: None,
            class_resolver: None,
            class,
            offset,
            anchor,
            drag_region,
            modal,
            effect,
            #[cfg(debug_assertions)]
            name,
            #[cfg(debug_assertions)]
            source,
            scroll: None,
            border_mode,
        };
        let slots = &self.scratch.insert_keys[start..];
        let slot = self.arena.insert(hot, cold, slots, parent);
        self.scratch.insert_keys.truncate(start);
        self.sync_scroll(slot);
        self.stale.insert(slot);
        slot
    }

    fn remove(&mut self, slot: Slot) {
        self.scratch.remove_stack.clear();
        self.scratch.remove_stack.push(slot);
        while let Some(current) = self.scratch.remove_stack.pop() {
            let id = self.arena.hot(current).id;
            self.ime_caret_areas.remove(&id);
            if self.focused == Some(id) {
                self.focused = None;
            }
            if self.modal_focus == Some(id) {
                self.modal_focus = None;
            }
            self.arena
                .detach_children_extend(current, &mut self.scratch.remove_stack);
            self.arena.release(current);
        }
    }

    pub(super) fn focused_slot(&self) -> Option<Slot> {
        self.focused.and_then(|id| self.arena.slot(id))
    }

    pub fn platform_view(&self, id: WidgetId) -> Option<PlatformViewId> {
        match &self.cold_node(id)?.data {
            Content::PlatformView(spec) => Some(spec.id),
            _ => None,
        }
    }

    pub fn focused_platform_view(&self) -> Option<PlatformViewId> {
        let slot = self.focused_slot()?;
        match &self.arena.cold(slot).data {
            Content::PlatformView(spec) => Some(spec.id),
            _ => None,
        }
    }

    pub(super) fn node(&self, id: WidgetId) -> Option<&HotNode> {
        self.arena.slot(id).map(|slot| self.arena.hot(slot))
    }

    pub(super) fn cold_node(&self, id: WidgetId) -> Option<&ColdNode> {
        self.arena.slot(id).map(|slot| self.arena.cold(slot))
    }

    pub fn set_root_scroll(&mut self, scroll: bool) {
        self.root_scroll = scroll;
        self.sync_scroll(self.root);
    }

    pub fn replace_root(&mut self, root: Widget) {
        self.arena.clear();
        self.painters.clear();
        self.ime_caret_areas.clear();
        self.stale.clear();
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
        let Some(slot) = self.arena.slot(parent) else {
            return false;
        };
        if !matches!(
            self.arena.cold(slot).data,
            Content::View | Content::Structure
        ) {
            return false;
        }
        let current = self.arena.layout_children(slot);
        if start > current.len() || count > current.len() - start {
            return false;
        }
        let mut desired = Vec::with_capacity(current.len() - count + children.len());
        for &child in &current[..start] {
            desired.push(ChildSpec::Keep(self.arena.hot(child).id));
        }
        desired.extend(
            children
                .into_iter()
                .map(|child| ChildSpec::New(Box::new(child))),
        );
        for &child in &current[start + count..] {
            desired.push(ChildSpec::Keep(self.arena.hot(child).id));
        }
        self.set_children_by_id(parent, desired)
    }

    pub fn replace_all_children(&mut self, parent: WidgetId, children: Vec<Widget>) -> bool {
        self.set_children_by_id(
            parent,
            children
                .into_iter()
                .map(|child| ChildSpec::New(Box::new(child)))
                .collect(),
        )
    }

    pub fn set_children_by_id(&mut self, parent: WidgetId, desired: Vec<ChildSpec>) -> bool {
        self.scratch.by_id.clear();
        self.scratch.reconcile_slots.clear();
        self.scratch.reconcile_next.clear();
        self.scratch.reconcile_paint.clear();
        let Some(slot) = self.arena.slot(parent) else {
            return false;
        };
        self.reconcile_children(slot, desired)
    }

    fn reconcile_children(&mut self, slot: Slot, desired: Vec<ChildSpec>) -> bool {
        if !matches!(
            self.arena.cold(slot).data,
            Content::View | Content::Structure
        ) {
            return false;
        }
        let old_start = self.scratch.reconcile_slots.len();
        self.scratch
            .reconcile_slots
            .extend_from_slice(self.arena.layout_children(slot));
        for &child in &self.scratch.reconcile_slots[old_start..] {
            self.scratch.by_id.insert(self.arena.hot(child).id, child);
        }
        if desired
            .iter()
            .any(|spec| matches!(spec, ChildSpec::Keep(id) if !self.scratch.by_id.contains_key(id)))
        {
            return false;
        }
        let mut layout = self.scratch.reconcile_slots[old_start..].len() != desired.len();
        if !layout {
            layout = self.scratch.reconcile_slots[old_start..]
                .iter()
                .zip(&desired)
                .any(|(&child, spec)| {
                    let id = match spec {
                        ChildSpec::Keep(id) => *id,
                        ChildSpec::New(widget) => widget.id(),
                    };
                    self.arena.hot(child).id != id
                });
        }
        let next_start = self.scratch.reconcile_next.len();
        for spec in desired {
            match spec {
                ChildSpec::Keep(id) => {
                    let child = self.scratch.by_id.remove(&id).expect("checked above");
                    self.scratch.reconcile_next.push(child);
                }
                ChildSpec::New(widget) => {
                    let widget = *widget;
                    let id = widget.id();
                    if let Some(existing) = self.scratch.by_id.remove(&id) {
                        layout |= self.reconcile_node(existing, widget);
                        self.scratch.reconcile_next.push(existing);
                    } else {
                        let child = self.insert_with_source(widget, None, Some(slot));
                        self.scratch.reconcile_next.push(child);
                        layout = true;
                    }
                }
            }
        }
        layout |= self.collect_unused(old_start, self.scratch.reconcile_slots.len());
        let next = &self.scratch.reconcile_next[next_start..];
        self.arena.set_children(slot, next);
        self.scratch.reconcile_next.truncate(next_start);
        self.scratch.reconcile_slots.truncate(old_start);
        if layout {
            self.invalidate_layout();
        } else {
            for at in 0..self.scratch.reconcile_paint.len() {
                let id = self.scratch.reconcile_paint[at];
                self.mark_dirty(id);
            }
        }
        true
    }

    fn reconcile_node(&mut self, slot: Slot, widget: Widget) -> bool {
        let Widget {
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
            id: _,
        } = widget;
        let cold = self.arena.cold(slot);
        let mut layout_changed = cold.layout != layout
            || cold.border_mode != border_mode
            || cold.offset != offset
            || cold.anchor != anchor
            || self.arena.hot(slot).focusable != focusable
            || cold.modal != modal;
        let class = static_class(self.theme, class_table, class_theme_count, &class_indices);
        let data_changed = !cold.data.same(&data);
        let shaped_changed = data_changed
            || cold.styles != styles
            || !same_class_table(cold.class_table, class_table)
            || cold.class_theme_count != class_theme_count
            || cold.class_indices != class_indices
            || cold.class != class;
        let changed = shaped_changed
            || self.arena.hot(slot).state != state
            || cold.drag_region != drag_region
            || self.arena.hot(slot).z_order != z_order
            || cold.effect != effect;
        if matches!(data, Content::Text { .. }) && shaped_changed {
            layout_changed = true;
        }
        if changed {
            self.scratch.reconcile_paint.push(self.arena.hot(slot).id);
        }
        self.update_visual(slot, StateChange::Animated, |hot, cold| {
            hot.state = state;
            hot.z_order = z_order;
            hot.focusable = focusable;
            cold.data = data;
            cold.layout = layout;
            cold.border_mode = border_mode;
            cold.styles = styles;
            cold.class_table = class_table;
            cold.class_theme_count = class_theme_count;
            cold.class_indices = class_indices;
            cold.class = class;
            cold.resolved_layout = Arena::resolve_layout(&cold.layout, cold.class.as_ref());
            cold.offset = offset;
            cold.anchor = anchor;
            cold.drag_region = drag_region;
            cold.modal = modal;
            cold.effect = effect;
            #[cfg(debug_assertions)]
            {
                cold.name = name;
                cold.source = source;
            }
        });
        if changed {
            self.sync_scroll(slot);
        }
        let children_start = self.scratch.reconcile_slots.len();
        self.scratch
            .reconcile_slots
            .extend_from_slice(self.arena.layout_children(slot));
        for &child in &self.scratch.reconcile_slots[children_start..] {
            self.scratch.by_id.insert(self.arena.hot(child).id, child);
        }
        layout_changed |= self.scratch.reconcile_slots[children_start..].len() != children.len();
        if !layout_changed {
            layout_changed = self.scratch.reconcile_slots[children_start..]
                .iter()
                .zip(&children)
                .any(|(&child, expected)| self.arena.hot(child).id != expected.id());
        }
        let next_start = self.scratch.reconcile_next.len();
        for child in children {
            let child_id = child.id();
            if let Some(existing) = self.scratch.by_id.remove(&child_id) {
                layout_changed |= self.reconcile_node(existing, child);
                self.scratch.reconcile_next.push(existing);
            } else {
                let inserted = self.insert_with_source(child, None, Some(slot));
                self.scratch.reconcile_next.push(inserted);
                layout_changed = true;
            }
        }
        layout_changed |= self.collect_unused(children_start, self.scratch.reconcile_slots.len());
        let next = &self.scratch.reconcile_next[next_start..];
        self.arena.set_children(slot, next);
        self.scratch.reconcile_next.truncate(next_start);
        self.scratch.reconcile_slots.truncate(children_start);
        layout_changed
    }

    pub fn contains(&self, id: WidgetId) -> bool {
        self.arena.contains(id)
    }

    pub fn set_painter(&mut self, id: WidgetId, painter: Rc<dyn CanvasPainter>) -> u64 {
        if !self.arena.contains(id) {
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

    fn collect_unused(&mut self, start: usize, end: usize) -> bool {
        self.scratch.reconcile_removed.clear();
        for at in start..end {
            let child = self.scratch.reconcile_slots[at];
            let id = self.arena.hot(child).id;
            if self.scratch.by_id.remove(&id).is_some() {
                self.scratch.reconcile_removed.push(child);
            }
        }
        let removed = !self.scratch.reconcile_removed.is_empty();
        for at in 0..self.scratch.reconcile_removed.len() {
            let child = self.scratch.reconcile_removed[at];
            self.remove(child);
        }
        removed
    }

    fn invalidate(&mut self) {
        self.scene = None;
        self.geometry_dirty.clear();
        self.visual_dirty.clear();
        self.rebuild = true;
        self.layout_dirty = true;
    }
}
