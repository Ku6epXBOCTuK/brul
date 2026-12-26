use super::arena::ScrollState;
use super::*;

#[derive(Clone, Copy)]
pub(super) enum StateChange {
    Animated,
    Immediate,
}

impl WidgetTree {
    pub(super) fn set_state(
        &mut self,
        id: WidgetId,
        change: StateChange,
        update: impl FnOnce(&mut WidgetState),
    ) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        let mut changed = false;
        let mut hit_changed = false;
        self.update_visual(slot, change, |hot, _| {
            let before = hot.state;
            update(&mut hot.state);
            changed = hot.state != before;
            hit_changed =
                hot.state.disabled != before.disabled || hot.state.visible != before.visible;
        });
        if !changed {
            return false;
        }
        if hit_changed {
            self.hover_dirty = true;
        }
        self.mark_dirty(id);
        true
    }

    pub fn focused_id(&self) -> Option<WidgetId> {
        self.focused()
    }

    pub fn focusables(&self) -> Vec<WidgetId> {
        self.focusable_slots()
            .into_iter()
            .map(|slot| self.arena.hot(slot).id)
            .collect()
    }

    pub fn set_focused(&mut self, id: Option<WidgetId>) -> bool {
        let slot = match id {
            Some(id) => {
                let Some(slot) = self.arena.slot(id) else {
                    return false;
                };
                let hot = self.arena.hot(slot);
                if !hot.focusable || !hot.state.visible || hot.state.disabled {
                    return false;
                }
                Some(slot)
            }
            None => None,
        };
        if self.focused_slot() == slot {
            return false;
        }
        self.set_focused_slot(slot);
        true
    }

    pub fn modal_scope(&self) -> Option<WidgetId> {
        self.modal_scope_slot().map(|slot| self.arena.hot(slot).id)
    }

    pub fn within_scope(&self, scope: WidgetId, id: WidgetId) -> bool {
        let Some(scope) = self.arena.slot(scope) else {
            return false;
        };
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        self.within_scope_slot(scope, slot)
    }

    pub fn hovered(&self, id: WidgetId) -> bool {
        self.node(id).is_some_and(|node| node.state.hovered)
    }

    pub fn pressed(&self, id: WidgetId) -> bool {
        self.node(id).is_some_and(|node| node.state.pressed)
    }

    pub fn set_hovered(&mut self, id: WidgetId, hovered: bool) -> bool {
        self.set_state(id, StateChange::Animated, |state| state.hovered = hovered)
    }

    pub fn set_pressed(&mut self, id: WidgetId, pressed: bool) -> bool {
        self.set_state(id, StateChange::Animated, |state| state.pressed = pressed)
    }

    pub(super) fn sync_scroll(&mut self, slot: Slot) {
        let scrollable = matches!(self.arena.cold(slot).data, Content::View)
            && (self.arena.style(slot).scroll || (self.root_scroll && slot == self.root));
        if scrollable && self.arena.cold(slot).scroll.is_none() {
            self.arena.update(slot, |_, cold| {
                cold.scroll = Some(ScrollState {
                    offset: 0,
                    extent: None,
                });
            });
        } else if !scrollable {
            self.arena.update(slot, |_, cold| cold.scroll = None);
        }
    }

    pub fn scrollable(&self, id: WidgetId) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        matches!(self.arena.cold(slot).data, Content::View)
            && self.arena.cold(slot).scroll.is_some()
    }

    pub fn scroll_offset(&self, id: WidgetId) -> i32 {
        self.cold_node(id)
            .and_then(|cold| cold.scroll.as_ref())
            .map_or(0, |state| state.offset)
    }

    fn shift_scroll(&mut self, slot: Slot, previous: i32) {
        let now = self
            .arena
            .cold(slot)
            .scroll
            .as_ref()
            .map_or(0, |state| state.offset);
        if now != previous {
            if let Some(geometry) = self.geometry.as_mut() {
                let delta = render::scroll_shift(&self.arena, slot, previous, now);
                render::shift_scroll_subtree(
                    &self.arena,
                    slot,
                    &mut geometry.boxes,
                    delta,
                    &mut self.scratch.shifted,
                );
                self.mark_geometry();
            } else {
                self.invalidate_snapshot();
            }
        }
    }

    pub fn set_scroll_extent(&mut self, id: WidgetId, extent: Option<u32>) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        if self
            .arena
            .cold(slot)
            .scroll
            .as_ref()
            .is_none_or(|state| state.extent == extent)
        {
            return false;
        }
        self.arena.update(slot, |_, cold| {
            if let Some(state) = cold.scroll.as_mut() {
                state.extent = extent;
            }
        });
        let max = self
            .geometry
            .as_ref()
            .and_then(|geometry| render::max_scroll_offset(&self.arena, slot, &geometry.boxes));
        let previous = self
            .arena
            .cold(slot)
            .scroll
            .as_ref()
            .expect("scroll state")
            .offset;
        if let Some(max) = max {
            self.arena.update(slot, |_, cold| {
                if let Some(state) = cold.scroll.as_mut() {
                    state.offset = state.offset.clamp(0, max);
                }
            });
        }
        self.shift_scroll(slot, previous);
        true
    }

    pub fn scroll_by(&mut self, id: WidgetId, dy: i32) -> bool {
        if dy == 0 {
            return false;
        }
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        let Some(max) = self
            .geometry
            .as_ref()
            .and_then(|geometry| render::max_scroll_offset(&self.arena, slot, &geometry.boxes))
        else {
            return false;
        };
        let Some(previous) = self
            .arena
            .cold(slot)
            .scroll
            .as_ref()
            .map(|state| state.offset)
        else {
            return false;
        };
        let next = previous.saturating_add(dy).clamp(0, max);
        if next == previous {
            return false;
        }
        self.arena.update(slot, |_, cold| {
            if let Some(state) = cold.scroll.as_mut() {
                state.offset = next;
            }
        });
        self.shift_scroll(slot, previous);
        true
    }

    pub fn text_layout(&self, id: WidgetId) -> Option<std::rc::Rc<crate::text::TextLayout>> {
        Some(self.texts.get(&id)?.base.clone())
    }

    pub fn line_start(&self, id: WidgetId, byte: usize) -> Option<usize> {
        Some(self.texts.get(&id)?.base.line_start(byte))
    }

    pub fn line_end(&self, id: WidgetId, byte: usize) -> Option<usize> {
        Some(self.texts.get(&id)?.base.line_end(byte))
    }

    pub fn caret_above(&self, id: WidgetId, byte: usize) -> Option<usize> {
        self.texts.get(&id)?.base.caret_above(byte)
    }

    pub fn caret_below(&self, id: WidgetId, byte: usize) -> Option<usize> {
        self.texts.get(&id)?.base.caret_below(byte)
    }

    pub fn selection_rects(
        &self,
        id: WidgetId,
        anchor: usize,
        caret: usize,
    ) -> Vec<crate::text::SelectionRect> {
        self.texts
            .get(&id)
            .map_or_else(Vec::new, |cached| cached.base.selection(anchor, caret))
    }
}
