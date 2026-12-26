use super::mechanism::StateChange;
use super::*;

impl WidgetTree {
    pub(super) fn path_to(&self, target: Slot) -> Vec<Slot> {
        let mut path = Vec::new();
        self.collect_path(self.root, target, &mut path);
        path
    }

    pub fn path_to_id(&self, id: WidgetId) -> Vec<WidgetId> {
        let Some(slot) = self.arena.slot(id) else {
            return Vec::new();
        };
        self.path_to(slot)
            .into_iter()
            .map(|slot| self.arena.hot(slot).id)
            .collect()
    }

    fn collect_path(&self, slot: Slot, target: Slot, path: &mut Vec<Slot>) -> bool {
        path.push(slot);
        if slot == target {
            return true;
        }
        for &child in self.arena.layout_children(slot) {
            if self.collect_path(child, target, path) {
                return true;
            }
        }
        path.pop();
        false
    }

    pub(super) fn focusable_slots(&self) -> Vec<Slot> {
        let mut slots: Vec<Slot> = self
            .arena
            .live_slots()
            .filter(|&slot| {
                let hot = self.arena.hot(slot);
                hot.focusable && hot.state.visible && !hot.state.disabled
            })
            .collect();
        if let Some(scope) = self.modal_scope_slot() {
            slots.retain(|slot| self.within_scope_slot(scope, *slot));
        }
        slots.sort_by_key(|slot| slot.index());
        slots
    }

    pub(super) fn modal_scope_slot(&self) -> Option<Slot> {
        self.topmost_modal(self.root)
    }

    pub(super) fn sync_modal_focus(&mut self) {
        let Some(scope) = self.modal_scope_slot() else {
            let Some(previous) = self.modal_focus.take() else {
                return;
            };
            let Some(slot) = self.arena.slot(previous) else {
                return;
            };
            let hot = self.arena.hot(slot);
            let restore = hot.focusable && hot.state.visible && !hot.state.disabled;
            let target = restore.then_some(slot);
            self.set_focused_slot(target);
            return;
        };
        if self
            .focused_slot()
            .is_some_and(|focused| self.within_scope_slot(scope, focused))
        {
            return;
        }
        if self.modal_focus.is_none() {
            self.modal_focus = self.focused;
        }
        let target = self.scope_focusable(scope).first().copied();
        self.set_focused_slot(target);
    }

    pub fn enter_modal_scope(&mut self) {
        let Some(scope) = self.modal_scope_slot() else {
            return;
        };
        let outside = !self
            .focused_slot()
            .is_some_and(|focused| self.within_scope_slot(scope, focused));
        if outside && self.modal_focus.is_none() {
            self.modal_focus = self.focused;
        }
    }

    fn topmost_modal(&self, slot: Slot) -> Option<Slot> {
        let hot = self.arena.hot(slot);
        if hot.z_order == ZOrder::Backdrop || !hot.state.visible {
            return None;
        }
        let mut found = None;
        for child in self.arena.scene_children(slot) {
            found = self.topmost_modal(child).or(found);
        }
        if found.is_none() && hot.z_order == ZOrder::Overlay && self.arena.cold(slot).modal {
            Some(slot)
        } else {
            found
        }
    }

    pub(super) fn within_scope_slot(&self, scope: Slot, slot: Slot) -> bool {
        if scope == slot {
            return true;
        }
        self.arena
            .layout_children(scope)
            .iter()
            .any(|&child| self.within_scope_slot(child, slot))
    }

    fn scope_focusable(&self, scope: Slot) -> Vec<Slot> {
        let mut slots = Vec::new();
        self.collect_focusable(scope, &mut slots);
        slots
    }

    fn collect_focusable(&self, slot: Slot, slots: &mut Vec<Slot>) {
        let hot = self.arena.hot(slot);
        if !hot.state.visible {
            return;
        }
        if hot.focusable && !hot.state.disabled {
            slots.push(slot);
        }
        for &child in self.arena.layout_children(slot) {
            self.collect_focusable(child, slots);
        }
    }

    pub(super) fn set_focused_slot(&mut self, slot: Option<Slot>) {
        if self.focused_slot() == slot {
            return;
        }
        if let Some(previous) = self.focused_slot() {
            let id = self.arena.hot(previous).id;
            self.set_state(id, StateChange::Animated, |state| state.focused = false);
        }
        if let Some(next) = slot {
            let id = self.arena.hot(next).id;
            self.set_state(id, StateChange::Animated, |state| state.focused = true);
        }
        self.focused = slot.map(|slot| self.arena.hot(slot).id);
    }
}
