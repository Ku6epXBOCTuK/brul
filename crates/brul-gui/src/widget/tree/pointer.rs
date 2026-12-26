use super::frame::{HitScratch, collect_hit, common_prefix};
use super::mechanism::StateChange;
use super::*;
use crate::Cursor;

impl WidgetTree {
    pub fn raw_wheel(&mut self, x: i32, y: i32, dy: i32) -> Vec<DispatchEvent> {
        if dy == 0 {
            return Vec::new();
        }
        let target = self
            .hit(x, y)
            .ok()
            .flatten()
            .map_or(EventTarget::Window, EventTarget::Widget);
        vec![DispatchEvent::Raw(RawUiEvent::at(
            target,
            RawEvent::wheel(dy),
        ))]
    }

    pub fn hit_active(&self, x: i32, y: i32) -> Result<Option<WidgetId>, WidgetError> {
        let geometry = self.geometry.as_ref().ok_or(WidgetError::NoLayout)?;
        let mut scratch = HitScratch::default();
        collect_hit(&self.nodes, self.root, &geometry.boxes, &mut scratch, x, y);
        let mut active = None;
        for &slot in &scratch.path {
            let node = &self.nodes[slot.index()];
            if node.state.disabled || !node.state.visible {
                break;
            }
            active = Some(node.id);
        }
        Ok(active)
    }

    pub fn cursor(&self) -> Cursor {
        self.hovered
            .iter()
            .rev()
            .find_map(|id| {
                let slot = self.index.get(id)?;
                let cursor = self.nodes[slot.index()].style().cursor;
                (cursor != Cursor::Default).then_some(cursor)
            })
            .unwrap_or_default()
    }

    pub fn pointer_raw_moved(&mut self, x: i32, y: i32) -> Result<Vec<DispatchEvent>, WidgetError> {
        self.hit_path(x, y)?;
        self.pointer = Some((x, y));
        self.hover_dirty = false;
        self.collect_active_path();
        let modifiers = self.modifiers;
        let mut events = vec![DispatchEvent::Raw(RawUiEvent::window(
            RawEvent::pointer_move(x, y, modifiers),
        ))];
        events.extend(self.hover_diff());

        if !self.pressed.is_empty() {
            for &id in self.pressed.iter().rev() {
                events.push(DispatchEvent::raw(
                    id,
                    RawEvent::pointer_move(x, y, modifiers),
                ));
            }
        }
        Ok(events)
    }

    pub fn refresh_hover(&mut self) -> Vec<DispatchEvent> {
        if !self.hover_dirty {
            return Vec::new();
        }
        self.hover_dirty = false;
        let Some((x, y)) = self.pointer else {
            return Vec::new();
        };
        if self.hit_path(x, y).is_err() {
            return Vec::new();
        }
        self.collect_active_path();
        let mut events = vec![DispatchEvent::Raw(RawUiEvent::window(
            RawEvent::pointer_move(x, y, self.modifiers),
        ))];
        events.extend(self.hover_diff());
        events
    }

    fn hover_diff(&mut self) -> Vec<DispatchEvent> {
        let old = std::mem::take(&mut self.hovered);
        let new = std::mem::take(&mut self.hit_scratch.active);
        let common = common_prefix(&old, &new);

        let mut events = Vec::new();
        if common != old.len() || common != new.len() {
            for &id in old[common..].iter().rev() {
                events.push(DispatchEvent::raw(id, RawEvent::pointer_leave()));
            }
            for &id in &new[common..] {
                events.push(DispatchEvent::raw(id, RawEvent::pointer_enter()));
            }
        }
        self.hovered = new;
        self.hit_scratch.active = old;
        events
    }

    pub fn pointer_raw_down(&mut self, x: i32, y: i32) -> Result<Vec<DispatchEvent>, WidgetError> {
        self.hit_path(x, y)?;
        self.collect_active_path();
        let path = std::mem::take(&mut self.hit_scratch.active);
        self.pressed.clear();
        let modifiers = self.modifiers;

        let mut events = vec![DispatchEvent::Raw(RawUiEvent::window(RawEvent::press(
            x, y, modifiers,
        )))];
        let mut dragging = false;
        let mut blocked = false;
        for &id in path.iter().rev() {
            let Some(&slot) = self.index.get(&id) else {
                continue;
            };
            let node = &self.nodes[slot.index()];
            let region = node.drag_region;
            events.push(DispatchEvent::raw(id, RawEvent::press(x, y, modifiers)));
            if dragging || blocked {
                continue;
            }
            match region {
                DragRegion::Drag => {
                    events.push(DispatchEvent::raw(id, RawEvent::drag(x, y)));
                    dragging = true;
                }
                DragRegion::NoDrag => blocked = true,
                DragRegion::Auto => {}
            }
        }
        self.pressed = path;
        Ok(events)
    }

    pub fn pointer_raw_up(&mut self, x: i32, y: i32) -> Result<Vec<DispatchEvent>, WidgetError> {
        self.hit_path(x, y)?;
        self.collect_active_path();
        let pressed = std::mem::take(&mut self.pressed);
        let path = std::mem::take(&mut self.hit_scratch.active);

        let modifiers = self.modifiers;
        let mut events = vec![DispatchEvent::Raw(RawUiEvent::window(RawEvent::release(
            x, y, modifiers,
        )))];
        events.reserve(pressed.len());
        for &id in pressed.iter().rev() {
            events.push(DispatchEvent::raw(id, RawEvent::release(x, y, modifiers)));
        }
        self.hit_scratch.active = path;
        Ok(events)
    }

    pub fn pointer_raw_leave(&mut self) -> Vec<DispatchEvent> {
        self.pointer = None;
        self.hover_dirty = false;
        let hovered = std::mem::take(&mut self.hovered);
        let pressed = std::mem::take(&mut self.pressed);
        let mut events = vec![DispatchEvent::Raw(RawUiEvent::window(
            RawEvent::pointer_leave(),
        ))];
        events.reserve(hovered.len() + pressed.len());

        for &id in hovered.iter().rev() {
            events.push(DispatchEvent::raw(id, RawEvent::pointer_leave()));
        }
        for &id in pressed.iter().rev() {
            events.push(DispatchEvent::raw(id, RawEvent::pointer_cancel()));
        }
        events
    }

    pub fn mark_dirty(&mut self, id: WidgetId) {
        self.mark_visual(id);
    }

    pub(super) fn clear_interaction(&mut self) {
        let hovered = std::mem::take(&mut self.hovered);
        let pressed = std::mem::take(&mut self.pressed);
        for id in hovered {
            self.set_state(id, StateChange::Immediate, |state| state.hovered = false);
        }
        for id in pressed {
            self.set_state(id, StateChange::Immediate, |state| state.pressed = false);
        }
    }

    fn collect_active_path(&mut self) {
        let HitScratch { path, active, .. } = &mut self.hit_scratch;
        active_path(&self.nodes, &self.index, path, active);
    }

    pub(super) fn hit_path(&mut self, x: i32, y: i32) -> Result<(), WidgetError> {
        self.hit_scratch.clear();
        let nodes = &self.nodes;
        let geometry = self.geometry.as_ref().ok_or(WidgetError::NoLayout)?;
        let scratch = &mut self.hit_scratch;
        let root = self.root;
        collect_hit(nodes, root, &geometry.boxes, scratch, x, y);
        Ok(())
    }
}

fn active_path(
    nodes: &[Node],
    index: &HashMap<WidgetId, Slot>,
    path: &[Slot],
    out: &mut Vec<WidgetId>,
) {
    out.clear();
    for &slot in path {
        let Some(node) = nodes.get(slot.index()) else {
            break;
        };
        if node.state.disabled || !node.state.visible {
            break;
        }
        if index.get(&node.id) != Some(&slot) {
            break;
        }
        out.push(node.id);
    }
}
