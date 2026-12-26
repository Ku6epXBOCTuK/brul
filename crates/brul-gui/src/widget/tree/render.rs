use super::*;
use crate::layout::{self, Layouter, NodeShape};
use crate::text::TextEngine;
use std::collections::{HashMap, HashSet};

pub(super) struct Pass<'a> {
    pub(super) arena: &'a Arena,
    pub(super) layouter: &'a mut Layouter<Slot>,
    pub(super) keys: &'a mut Vec<u32>,
    pub(super) stale: &'a HashSet<Slot>,
    pub(super) viewport: Size,
}

impl Pass<'_> {
    pub(super) fn build(&mut self, slot: Slot) -> Result<u32, WidgetError> {
        let cold = self.arena.cold(slot);
        let mut layout_style = self.arena.layout_style(slot).clone();
        if self.arena.hot(slot).z_order != ZOrder::Flow {
            layout_style.width = Dimension::Px(self.viewport.width);
            layout_style.height = Dimension::Px(self.viewport.height);
        }
        layout::validate(&layout_style)?;
        if cold.border_mode == BorderMode::GridLines {
            let dense = layout_style.display == layout::Display::Grid
                && layout_style.gap == 0
                && layout_style.row_gap == 0
                && layout_style.column_gap == 0
                && layout_style.grid_template_areas.rows.is_empty()
                && self.arena.layout_children(slot).iter().all(|&child| {
                    let child_style = self.arena.layout_style(child);
                    child_style.grid_column == layout::GridLine::default()
                        && child_style.grid_row == layout::GridLine::default()
                        && child_style.grid_area.is_empty()
                });
            if !dense {
                return Err(WidgetError::InvalidGridLines);
            }
        }
        let key = slot.index() as u32;

        let start = self.keys.len();
        let (direction, transparent) = match &cold.data {
            Content::View => {
                for &child in self.arena.layout_children(slot) {
                    let child_key = self.build(child)?;
                    self.keys.push(child_key);
                }
                (layout_style.flex_direction, false)
            }
            Content::Structure => {
                for &child in self.arena.layout_children(slot) {
                    let child_key = self.build(child)?;
                    self.keys.push(child_key);
                }
                (Direction::Row, true)
            }
            Content::Text { .. }
            | Content::Image(_)
            | Content::Canvas(_)
            | Content::PlatformView(_) => (Direction::Row, false),
        };

        self.layouter.node(
            key,
            NodeShape {
                style: &layout_style,
                direction,
                offset: if self.arena.hot(slot).z_order != ZOrder::Flow {
                    Some(Offset { x: 0, y: 0 })
                } else {
                    cold.offset
                },
                content: slot,
                children: &self.keys[start..],
                transparent,
                out_of_flow: self.arena.hot(slot).z_order != ZOrder::Flow,
                constrained: self.arena.style(slot).clip || self.arena.style(slot).scroll,
            },
        );
        self.keys.truncate(start);
        if self.stale.contains(&slot) {
            self.layouter.touch(key);
        }
        Ok(key)
    }
}

pub(super) fn measure_text(
    arena: &Arena,
    slot: Slot,
    engine: &mut TextEngine,
    texts: &mut HashMap<WidgetId, TextVariants>,
    width: Option<u32>,
    scale: f32,
) -> Result<Size, WidgetError> {
    let cold = arena.cold(slot);
    let (content, styles, width) = match &cold.data {
        Content::Text { content, styles } => (content.as_str(), styles, width),
        Content::Image(image) => {
            return Ok(Size {
                width: image.width(),
                height: image.height(),
            });
        }
        _ => return Ok(Size::default()),
    };

    let mut styles = styles.clone();
    if let Some(class) = &cold.class {
        styles.apply_layers(&class.text);
    }
    let max_width = width.map(|width| width as f32 / scale);
    let mut variants =
        TextVariants::new(engine.layout(content, styles.base(), max_width, scale)?);
    for &state in StyleState::ALL {
        let style = styles.resolve(state.flags());
        if style == *styles.base() {
            continue;
        }
        variants = variants.with(state, engine.layout(content, &style, max_width, scale)?);
    }
    let size = variants.base.size;
    texts.insert(arena.hot(slot).id, variants);
    Ok(Size {
        width: size.width,
        height: size.height,
    })
}

pub(super) fn max_scroll_offset(arena: &Arena, slot: Slot, boxes: &[LayoutBox]) -> Option<i32> {
    let cold = arena.cold(slot);
    let state = cold.scroll.as_ref()?;
    let viewport = &boxes[slot.index()];
    let content_bottom = if let Some(extent) = state.extent {
        i64::from(viewport.y) + i64::from(extent)
    } else {
        arena
            .flow_children(slot)
            .map(|child| {
                let placed = &boxes[child.index()];
                i64::from(placed.y) + i64::from(placed.height)
            })
            .max()?
            + i64::from(state.offset)
    };
    let overflow = content_bottom - i64::from(viewport.y) - i64::from(viewport.height);
    i32::try_from(overflow.max(0)).ok()
}

pub(super) fn scroll_shift(arena: &Arena, slot: Slot, previous: i32, now: i32) -> (i32, i32) {
    let delta = now - previous;
    match arena.layout_style(slot).flex_direction {
        Direction::Column => (0, -delta),
        Direction::Row => (-delta, 0),
    }
}

pub(super) fn apply_scroll(
    arena: &Arena,
    slot: Slot,
    boxes: &mut [LayoutBox],
    shifted: &mut Vec<Slot>,
) {
    let state = arena.cold(slot).scroll.as_ref();
    if let Some(offset) = state
        .filter(|state| state.offset != 0)
        .map(|state| state.offset)
    {
        let (dx, dy) = scroll_shift(arena, slot, 0, offset);
        shift_flow_subtree(arena, slot, boxes, dx, dy, shifted);
    }
    for &child in arena.layout_children(slot) {
        apply_scroll(arena, child, boxes, shifted);
    }
}

pub(super) fn shift_scroll_subtree(
    arena: &Arena,
    slot: Slot,
    boxes: &mut [LayoutBox],
    delta: (i32, i32),
    out: &mut Vec<Slot>,
) {
    shift_flow_subtree(arena, slot, boxes, delta.0, delta.1, out);
}

pub(super) fn set_offset_visual(
    arena: &Arena,
    slot: Slot,
    offset: Offset,
    boxes: &mut [LayoutBox],
    out: &mut Vec<Slot>,
) {
    let Some(parent) = arena.parent(slot) else {
        out.clear();
        return;
    };
    let style = arena.layout_style(parent);
    let parent_box = &boxes[parent.index()];
    let origin = (
        clamp_i32(
            i64::from(parent_box.x)
                + i64::from(style.border_width.left)
                + i64::from(style.padding.left),
        ),
        clamp_i32(
            i64::from(parent_box.y)
                + i64::from(style.border_width.top)
                + i64::from(style.padding.top),
        ),
    );
    let mut shift = (0, 0);
    let mut ancestor = Some(parent);
    while let Some(current) = ancestor {
        if let Some(state) = arena.cold(current).scroll.as_ref() {
            let (dx, dy) = scroll_shift(arena, current, 0, state.offset);
            shift.0 += dx;
            shift.1 += dy;
        }
        ancestor = arena.parent(current);
    }
    let target = (
        clamp_i32(i64::from(origin.0) + i64::from(offset.x) + i64::from(shift.0)),
        clamp_i32(i64::from(origin.1) + i64::from(offset.y) + i64::from(shift.1)),
    );
    let current = &boxes[slot.index()];
    let delta = (target.0 - current.x, target.1 - current.y);
    shift_subtree(arena, slot, boxes, delta.0, delta.1, out);
}

fn clamp_i32(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn shift_subtree(
    arena: &Arena,
    slot: Slot,
    boxes: &mut [LayoutBox],
    dx: i32,
    dy: i32,
    out: &mut Vec<Slot>,
) {
    out.clear();
    collect_shifted_subtree(arena, slot, out);
    for &at in out.iter() {
        boxes[at.index()].x += dx;
        boxes[at.index()].y += dy;
    }
}

fn collect_shifted_subtree(arena: &Arena, slot: Slot, out: &mut Vec<Slot>) {
    out.push(slot);
    for &child in arena.layout_children(slot) {
        collect_shifted_subtree(arena, child, out);
    }
}

fn shift_flow_subtree(
    arena: &Arena,
    slot: Slot,
    boxes: &mut [LayoutBox],
    dx: i32,
    dy: i32,
    out: &mut Vec<Slot>,
) {
    out.clear();
    collect_shifted_flow_subtree(arena, slot, out);
    for &at in out.iter() {
        boxes[at.index()].x += dx;
        boxes[at.index()].y += dy;
    }
}

fn collect_shifted_flow_subtree(arena: &Arena, slot: Slot, out: &mut Vec<Slot>) {
    for child in arena.flow_children(slot) {
        out.push(child);
        collect_shifted_flow_subtree(arena, child, out);
    }
}
