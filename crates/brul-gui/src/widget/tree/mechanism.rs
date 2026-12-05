use super::*;

impl WidgetTree {
    pub fn focused_id(&self) -> Option<WidgetId> {
        self.focused()
    }

    pub fn focusables(&self) -> Vec<WidgetId> {
        self.focusable_slots()
            .into_iter()
            .map(|slot| self.nodes[slot.index()].id)
            .collect()
    }

    pub fn set_focused(&mut self, id: Option<WidgetId>) -> bool {
        let slot = match id {
            Some(id) => {
                let Some(slot) = self.index.get(&id).copied() else {
                    return false;
                };
                let node = &self.nodes[slot.index()];
                if !node.focusable || !node.state.visible || node.state.disabled {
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
        self.modal_scope_slot()
            .map(|slot| self.nodes[slot.index()].id)
    }

    pub fn within_scope(&self, scope: WidgetId, id: WidgetId) -> bool {
        let Some(scope) = self.index.get(&scope).copied() else {
            return false;
        };
        let Some(slot) = self.index.get(&id).copied() else {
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
        self.update_state(id, |state| state.hovered = hovered)
    }

    pub fn set_pressed(&mut self, id: WidgetId, pressed: bool) -> bool {
        self.update_state(id, |state| state.pressed = pressed)
    }

    pub fn scrollable(&self, id: WidgetId) -> bool {
        let Some(slot) = self.index.get(&id).copied() else {
            return false;
        };
        let node = &self.nodes[slot.index()];
        matches!(node.data, Content::View)
            && (node.style().scroll || (self.root_scroll && slot == self.root))
    }

    pub fn scroll_by(&mut self, id: WidgetId, dy: i32) -> bool {
        if dy == 0 {
            return false;
        }
        let Some(slot) = self.index.get(&id).copied() else {
            return false;
        };
        if !matches!(self.nodes[slot.index()].data, Content::View) {
            return false;
        }
        let Some(geometry) = self.geometry.as_ref() else {
            return false;
        };
        let Some(max) = render::max_scroll_offset(&self.nodes, slot, &geometry.boxes) else {
            return false;
        };
        let node = &mut self.nodes[slot.index()];
        let next = node.scroll_offset.saturating_add(dy).clamp(0, max);
        if next == node.scroll_offset {
            return false;
        }
        node.scroll_offset = next;
        self.stale.insert(slot);
        self.invalidate_layout();
        true
    }

    pub fn text_layout(&self, id: WidgetId) -> Option<std::rc::Rc<crate::text::TextLayout>> {
        Some(self.texts.get(&id)?.variants.base.clone())
    }

    pub fn line_start(&self, id: WidgetId, byte: usize) -> Option<usize> {
        Some(self.texts.get(&id)?.variants.base.line_start(byte))
    }

    pub fn line_end(&self, id: WidgetId, byte: usize) -> Option<usize> {
        Some(self.texts.get(&id)?.variants.base.line_end(byte))
    }

    pub fn caret_above(&self, id: WidgetId, byte: usize) -> Option<usize> {
        self.texts.get(&id)?.variants.base.caret_above(byte)
    }

    pub fn caret_below(&self, id: WidgetId, byte: usize) -> Option<usize> {
        self.texts.get(&id)?.variants.base.caret_below(byte)
    }

    pub fn selection_rects(
        &self,
        id: WidgetId,
        anchor: usize,
        caret: usize,
    ) -> Vec<crate::text::SelectionRect> {
        self.texts.get(&id).map_or_else(Vec::new, |cached| {
            cached.variants.base.selection(anchor, caret)
        })
    }
}
