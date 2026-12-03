use super::frame::reveal_carets;
use super::*;

use crate::layout;

impl WidgetTree {
    fn text_origin(&self, slot: Slot, text_height: u32) -> Option<(i32, i32, i32)> {
        let geometry = self.geometry.as_ref()?;
        let node = &self.nodes[slot.index()];
        let placed = geometry.boxes.get(slot.index())?;
        let style = node.layout_style();
        let content_height = placed.height.saturating_sub(layout::inset_y(&style));
        let content_x = placed
            .x
            .saturating_add(style.border_width.left.saturating_add(style.padding.left) as i32);
        let content_y = placed
            .y
            .saturating_add(style.border_width.top.saturating_add(style.padding.top) as i32);
        let offset = node
            .styles
            .resolve(node.state)
            .vertical_align
            .offset(content_height, text_height) as i32;
        Some((content_x, content_y, offset))
    }

    pub(super) fn reveal_caret(&mut self) {
        let Some(geometry) = self.geometry.as_ref() else {
            return;
        };
        reveal_carets(&mut self.nodes, &self.texts, &geometry.boxes);
    }

    pub fn caret_area(&self) -> Option<CaretArea> {
        let slot = self.focused_input()?;
        let node = &self.nodes[slot.index()];
        let Content::Input { edit, .. } = &node.data else {
            return None;
        };
        self.caret_area_at(node.id, edit.caret())
    }

    pub fn caret_area_at(&self, id: WidgetId, byte: usize) -> Option<CaretArea> {
        let slot = self.index.get(&id).copied()?;
        let cached = self.texts.get(&id)?;
        let (content_x, content_y, offset) =
            self.text_origin(slot, cached.variants.base.size.height)?;
        let mut position = cached.variants.base.caret(byte);
        if let Some(preedit) = &cached.preedit {
            position.x = position.x.saturating_add(preedit.size.width as i32);
        }
        let scroll = match &self.nodes[slot.index()].data {
            Content::Input { edit, .. } => edit.scroll(),
            _ => 0,
        };
        let x = content_x.saturating_add(position.x);
        let y = content_y
            .saturating_add(position.y)
            .saturating_add(offset)
            .saturating_sub(scroll);
        Some(CaretArea {
            x,
            y,
            width: 1,
            height: position.height.max(1) as u32,
        })
    }

    pub fn caret_at_pixel(&self, id: WidgetId, x: i32, y: i32) -> Option<usize> {
        let slot = self.index.get(&id).copied()?;
        let cached = self.texts.get(&id)?;
        let (content_x, content_y, offset) =
            self.text_origin(slot, cached.variants.base.size.height)?;
        let scroll = match &self.nodes[slot.index()].data {
            Content::Input { edit, .. } => edit.scroll(),
            _ => 0,
        };
        let local_x = x.saturating_sub(content_x);
        let local_y = y
            .saturating_sub(content_y)
            .saturating_add(scroll)
            .saturating_sub(offset);
        Some(cached.variants.base.caret_at(local_x, local_y))
    }
}
