use super::*;

use crate::layout;

impl WidgetTree {
    fn text_origin(&self, slot: Slot, text_height: u32) -> Option<(i32, i32, i32)> {
        let geometry = self.geometry.as_ref()?;
        let placed = geometry.boxes.get(slot.index())?;
        let style = self.arena.layout_style(slot);
        let content_height = placed.height.saturating_sub(layout::inset_y(&style));
        let content_x = placed
            .x
            .saturating_add(style.border_width.left.saturating_add(style.padding.left) as i32);
        let content_y = placed
            .y
            .saturating_add(style.border_width.top.saturating_add(style.padding.top) as i32);
        let offset = self
            .arena
            .styles(slot)
            .resolve(self.arena.hot(slot).state)
            .vertical_align
            .offset(content_height, text_height) as i32;
        Some((content_x, content_y, offset))
    }

    pub fn caret_area(&self) -> Option<CaretArea> {
        let id = self.focused_id()?;
        self.ime_caret_areas.get(&id).copied()
    }

    pub fn set_ime_caret_area(&mut self, id: WidgetId, area: Option<CaretArea>) -> bool {
        if !self.arena.contains(id) {
            return false;
        }
        match area {
            Some(area) => self.ime_caret_areas.insert(id, area) != Some(area),
            None => self.ime_caret_areas.remove(&id).is_some(),
        }
    }

    pub fn ime_caret_area(&self, id: WidgetId) -> Option<CaretArea> {
        self.ime_caret_areas.get(&id).copied()
    }

    pub fn caret_area_at(&self, id: WidgetId, byte: usize) -> Option<CaretArea> {
        let slot = self.arena.slot(id)?;
        let cached = self.texts.get(&id)?;
        let (content_x, content_y, offset) = self.text_origin(slot, cached.base.size.height)?;
        let position = cached.base.caret(byte);
        let x = content_x.saturating_add(position.x);
        let y = content_y.saturating_add(position.y).saturating_add(offset);
        Some(CaretArea {
            x,
            y,
            width: 1,
            height: position.height.max(1) as u32,
        })
    }

    pub fn caret_at_pixel(&self, id: WidgetId, x: i32, y: i32) -> Option<usize> {
        let slot = self.arena.slot(id)?;
        let cached = self.texts.get(&id)?;
        let (content_x, content_y, offset) = self.text_origin(slot, cached.base.size.height)?;
        let local_x = x.saturating_sub(content_x);
        let local_y = y.saturating_sub(content_y).saturating_sub(offset);
        Some(cached.base.caret_at(local_x, local_y))
    }
}
