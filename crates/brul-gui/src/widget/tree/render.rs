use super::*;
use crate::layout::{self, Layouter, NodeShape};
use crate::text::TextEngine;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub(super) struct Pass<'a> {
    pub(super) tree: &'a [Node],
    pub(super) layouter: &'a mut Layouter<Slot>,
    pub(super) stale: &'a HashSet<Slot>,
    pub(super) viewport: Size,
}

impl Pass<'_> {
    pub(super) fn build(&mut self, slot: Slot) -> Result<u32, WidgetError> {
        let node = &self.tree[slot.index()];
        let mut layout_style = node.layout_style();
        if node.z_order != ZOrder::Flow {
            layout_style.width = Dimension::Px(self.viewport.width);
            layout_style.height = Dimension::Px(self.viewport.height);
        }
        layout::validate(&layout_style)?;
        if node.border_mode == BorderMode::GridLines {
            let dense = layout_style.display == layout::Display::Grid
                && layout_style.gap == 0
                && layout_style.row_gap == 0
                && layout_style.column_gap == 0
                && layout_style.grid_template_areas.rows.is_empty()
                && node.children.iter().all(|&child| {
                    let child_style = self.tree[child.index()].layout_style();
                    child_style.grid_column == layout::GridLine::default()
                        && child_style.grid_row == layout::GridLine::default()
                        && child_style.grid_area.is_empty()
                });
            if !dense {
                return Err(WidgetError::InvalidGridLines);
            }
        }
        let key = slot.index() as u32;

        let mut keys = Vec::new();
        let (direction, transparent) = match &node.data {
            Content::View => {
                keys.reserve(node.children.len());
                for &child in &node.children {
                    keys.push(self.build(child)?);
                }
                (layout_style.flex_direction, false)
            }
            Content::Structure => {
                keys.reserve(node.children.len());
                for &child in &node.children {
                    keys.push(self.build(child)?);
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
                offset: if node.z_order != ZOrder::Flow {
                    Some(Offset { x: 0, y: 0 })
                } else {
                    node.offset
                },
                content: slot,
                children: &keys,
                transparent,
                out_of_flow: node.z_order != ZOrder::Flow,
                constrained: node.style().clip || node.style().scroll,
            },
        );
        if self.stale.contains(&slot) {
            self.layouter.touch(key);
        }
        Ok(key)
    }
}

pub(super) fn measure_text(
    node: &Node,
    engine: &mut TextEngine,
    texts: &mut HashMap<WidgetId, ShapedText>,
    width: Option<u32>,
    scale: f32,
) -> Result<Size, WidgetError> {
    let (content, styles, width) = match &node.data {
        Content::Text { content, styles } => (content.as_str(), styles, width),
        Content::Image(image) => {
            return Ok(Size {
                width: image.width(),
                height: image.height(),
            });
        }
        _ => return Ok(Size::default()),
    };

    let max_width = width.map(|width| width as f32 / scale);
    let cached = texts.get(&node.id).filter(|cached| {
        cached.width == width && cached.scale == scale && cached.content == content
    });
    if cached.is_none() {
        let mut styles = styles.clone();
        if let Some(class) = &node.class {
            styles.apply_layers(&class.text);
        }
        let mut variants = TextVariants::new(Rc::new(engine.layout(
            content,
            styles.base(),
            max_width,
            scale,
        )?));
        for &state in StyleState::ALL {
            let style = styles.resolve(state.flags());
            if style == *styles.base() {
                continue;
            }
            variants = variants.with(
                state,
                Rc::new(engine.layout(content, &style, max_width, scale)?),
            );
        }
        texts.insert(
            node.id,
            ShapedText {
                content: content.to_owned(),
                width,
                scale,
                variants,
            },
        );
    }
    let size = texts
        .get(&node.id)
        .expect("shaped text cached")
        .variants
        .base
        .size;
    Ok(Size {
        width: size.width,
        height: size.height,
    })
}

pub(super) fn max_scroll_offset(nodes: &[Node], slot: Slot, boxes: &[LayoutBox]) -> Option<i32> {
    let node = &nodes[slot.index()];
    let state = node.scroll.as_ref()?;
    let viewport = &boxes[slot.index()];
    let content_bottom = if let Some(extent) = state.extent {
        i64::from(viewport.y) + i64::from(extent)
    } else {
        node.children
            .iter()
            .filter(|&&child| nodes[child.index()].z_order == ZOrder::Flow)
            .map(|&child| {
                let placed = &boxes[child.index()];
                i64::from(placed.y) + i64::from(placed.height)
            })
            .max()?
            + i64::from(state.offset)
    };
    let overflow = content_bottom - i64::from(viewport.y) - i64::from(viewport.height);
    i32::try_from(overflow.max(0)).ok()
}

pub(super) fn scroll_shift(nodes: &[Node], slot: Slot, previous: i32, now: i32) -> (i32, i32) {
    let delta = now - previous;
    match nodes[slot.index()].layout_style().flex_direction {
        Direction::Column => (0, -delta),
        Direction::Row => (-delta, 0),
    }
}

pub(super) fn apply_scroll(nodes: &[Node], slot: Slot, boxes: &mut [LayoutBox]) {
    if let Some(state) = &nodes[slot.index()].scroll
        && state.offset != 0
    {
        let (dx, dy) = scroll_shift(nodes, slot, 0, state.offset);
        shift_flow_subtree(nodes, slot, boxes, dx, dy);
    }
    for &child in &nodes[slot.index()].children {
        apply_scroll(nodes, child, boxes);
    }
}

pub(super) fn shift_scroll_subtree(
    nodes: &[Node],
    slot: Slot,
    boxes: &mut [LayoutBox],
    delta: (i32, i32),
) -> Vec<Slot> {
    shift_flow_subtree(nodes, slot, boxes, delta.0, delta.1)
}

pub(super) fn set_offset_visual(
    nodes: &[Node],
    slot: Slot,
    offset: Offset,
    boxes: &mut [LayoutBox],
) -> Vec<Slot> {
    let Some(parent) = nodes[slot.index()].parent else {
        return Vec::new();
    };
    let style = nodes[parent.index()].layout_style();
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
    let target = (
        clamp_i32(i64::from(origin.0) + i64::from(offset.x)),
        clamp_i32(i64::from(origin.1) + i64::from(offset.y)),
    );
    let current = &boxes[slot.index()];
    let delta = (target.0 - current.x, target.1 - current.y);
    shift_subtree(nodes, slot, boxes, delta.0, delta.1)
}

fn clamp_i32(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn shift_subtree(
    nodes: &[Node],
    slot: Slot,
    boxes: &mut [LayoutBox],
    dx: i32,
    dy: i32,
) -> Vec<Slot> {
    let mut shifted = Vec::new();
    collect_shifted_subtree(nodes, slot, &mut shifted);
    for &at in &shifted {
        boxes[at.index()].x += dx;
        boxes[at.index()].y += dy;
    }
    shifted
}

fn collect_shifted_subtree(nodes: &[Node], slot: Slot, out: &mut Vec<Slot>) {
    out.push(slot);
    for &child in &nodes[slot.index()].children {
        collect_shifted_subtree(nodes, child, out);
    }
}

fn shift_flow_subtree(
    nodes: &[Node],
    slot: Slot,
    boxes: &mut [LayoutBox],
    dx: i32,
    dy: i32,
) -> Vec<Slot> {
    let mut shifted = Vec::new();
    collect_shifted_flow_subtree(nodes, slot, &mut shifted);
    for &at in &shifted {
        boxes[at.index()].x += dx;
        boxes[at.index()].y += dy;
    }
    shifted
}

fn collect_shifted_flow_subtree(nodes: &[Node], slot: Slot, out: &mut Vec<Slot>) {
    for &child in &nodes[slot.index()].children {
        if nodes[child.index()].z_order != ZOrder::Flow || nodes[child.index()].offset.is_some() {
            continue;
        }
        out.push(child);
        collect_shifted_flow_subtree(nodes, child, out);
    }
}
