use super::frame::{build_snapshot, snapshot_node};
use super::render::{Pass, apply_scroll, measure_text};
use super::style::Transition;
use super::*;
use crate::Rect;
use crate::layout::{AnchorAlign, AnchorSide, LayoutBox, Size};
use crate::text::TextEngine;
use std::collections::HashSet;
use std::time::Duration;

impl WidgetTree {
    pub fn layout(
        &mut self,
        engine: &mut TextEngine,
        viewport: Size,
        scale: f32,
    ) -> Result<(), WidgetError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(WidgetError::InvalidScale);
        }

        let frame_changed = !self
            .geometry
            .as_ref()
            .is_some_and(|geometry| geometry.viewport == viewport && geometry.scale == scale);
        self.layout_pass(engine, viewport, scale, frame_changed)
    }

    fn layout_pass(
        &mut self,
        engine: &mut TextEngine,
        viewport: Size,
        scale: f32,
        frame_changed: bool,
    ) -> Result<(), WidgetError> {
        let previous = self.geometry.take();
        let mut boxes = previous.map(|geometry| geometry.boxes).unwrap_or_default();
        boxes.resize(self.nodes.len(), LayoutBox::default());

        self.layouter.begin();
        let key = {
            let mut pass = Pass {
                tree: &self.nodes,
                layouter: &mut self.layouter,
                stale: &self.stale,
                viewport,
            };
            pass.build(self.root)?
        };
        self.texts.retain(|id, _| self.index.contains_key(id));

        let mut failed = None;
        self.layouter.finish();
        self.layouter.compute(key, viewport, |content, width| {
            let size = measure_text(
                &self.nodes[content.index()],
                engine,
                &mut self.texts,
                width,
                scale,
            );
            match size {
                Ok(size) => size,
                Err(error) => {
                    failed = Some(error);
                    Size::default()
                }
            }
        });
        if let Some(error) = failed {
            return Err(error);
        }
        self.layouter.collect_into(key, &mut boxes);
        apply_scroll(&self.nodes, self.root, &mut boxes);
        resolve_anchors(&self.nodes, self.root, &mut boxes, viewport);

        self.geometry = Some(Geometry {
            viewport,
            scale,
            boxes,
        });
        self.stale.clear();
        self.snapshot = None;
        self.full_dirty = true;
        self.layout_dirty = false;
        self.dirty.clear();
        self.transform_dirty.clear();
        if frame_changed {
            self.clear_interaction();
        }
        Ok(())
    }

    pub fn relayout(&mut self, engine: &mut TextEngine) -> Result<(), WidgetError> {
        let Some((viewport, scale)) = self
            .geometry
            .as_ref()
            .map(|geometry| (geometry.viewport, geometry.scale))
        else {
            return Ok(());
        };
        self.layout(engine, viewport, scale)
    }

    pub fn layout_dirty(&self) -> bool {
        self.layout_dirty
    }

    pub fn has_layout(&self) -> bool {
        self.geometry.is_some()
    }

    pub fn rect(&self, id: WidgetId) -> Option<Rect> {
        let geometry = self.geometry.as_ref()?;
        let slot = self.index.get(&id)?;
        let bounds = geometry.boxes.get(slot.index())?;
        Some(Rect::new(bounds.x, bounds.y, bounds.width, bounds.height))
    }

    pub fn scale(&self) -> f32 {
        self.geometry
            .as_ref()
            .map_or(1.0, |geometry| geometry.scale)
    }

    pub fn content_origin(&self, id: WidgetId) -> Option<(i32, i32)> {
        let geometry = self.geometry.as_ref()?;
        let slot = self.index.get(&id)?;
        let bounds = geometry.boxes.get(slot.index())?;
        let style = self.nodes[slot.index()].layout_style();
        Some((
            bounds
                .x
                .saturating_add((style.border_width.left + style.padding.left) as i32),
            bounds
                .y
                .saturating_add((style.border_width.top + style.padding.top) as i32),
        ))
    }

    pub fn local_point(&self, id: WidgetId, x: i32, y: i32) -> Option<(i32, i32)> {
        let (origin_x, origin_y) = self.content_origin(id)?;
        Some((x - origin_x, y - origin_y))
    }

    pub fn snapshot(&mut self) -> Result<&WidgetSnapshot, WidgetError> {
        if self.snapshot.is_none() || (self.snapshot_stale && !self.patch_snapshot()) {
            let geometry = self.geometry.as_ref().ok_or(WidgetError::NoLayout)?;
            let snapshot = build_snapshot(
                &self.nodes,
                self.root,
                &self.index,
                geometry,
                &self.texts,
                &self.painters,
            );
            self.snapshot = Some(snapshot);
        }
        self.snapshot_stale = false;
        self.pending.clear();
        Ok(self.snapshot.as_ref().expect("snapshot built"))
    }

    fn patch_snapshot(&mut self) -> bool {
        let Some(geometry) = self.geometry.take() else {
            return false;
        };
        let Some(mut snapshot) = self.snapshot.take() else {
            self.geometry = Some(geometry);
            return false;
        };
        let transformed = std::mem::take(&mut self.transform_dirty);
        let result = self.patch_snapshot_into(&mut snapshot, &geometry, &transformed);
        self.geometry = Some(geometry);
        self.snapshot = Some(snapshot);
        self.transform_dirty = transformed;
        if result {
            self.refresh_collapsed_borders();
        }
        result
    }

    fn patch_snapshot_into(
        &mut self,
        snapshot: &mut WidgetSnapshot,
        geometry: &Geometry,
        transformed: &HashSet<WidgetId>,
    ) -> bool {
        let ids: HashSet<WidgetId> = std::mem::take(&mut self.pending).into_iter().collect();
        let pending = self.dirty_subtree(ids);
        for id in pending {
            if transformed.contains(&id) {
                continue;
            }
            let Some(&slot) = self.index.get(&id) else {
                return false;
            };
            let Some(&at) = snapshot.index.get(&id) else {
                return false;
            };
            let node = &self.nodes[slot.index()];
            if !node.state.visible {
                return false;
            }
            let clips = std::mem::take(&mut snapshot.nodes[at].clips);
            let fresh = snapshot_node(
                node,
                &geometry.boxes[slot.index()],
                &self.texts,
                &self.painters,
                &clips,
                frame::ancestor_collapsed(&self.nodes, slot),
            );
            let old = &snapshot.nodes[at];
            if !old.same_child_clip(&fresh) {
                return false;
            }
            snapshot.nodes[at] = fresh;
        }
        let boxes = &geometry.boxes;
        let nodes = &self.nodes;
        let index = &self.index;
        for id in transformed {
            let Some(&slot) = index.get(id) else {
                return false;
            };
            let mut parent = nodes[slot.index()].parent;
            let mut covered = false;
            while let Some(current) = parent {
                if transformed.contains(&nodes[current.index()].id) {
                    covered = true;
                    break;
                }
                parent = nodes[current.index()].parent;
            }
            if covered {
                continue;
            }
            let (clips, collapsed) = {
                let order = &snapshot.nodes;
                frame::inherited_clips(nodes, boxes, order, slot)
            };
            frame::patch_snapshot_subtree(
                &mut frame::PatchContext {
                    tree: nodes,
                    boxes,
                    texts: &self.texts,
                    painters: &self.painters,
                    snapshot,
                },
                slot,
                collapsed,
                &clips,
            );
        }
        true
    }

    pub fn snapshot_dirty(&self) -> bool {
        self.snapshot.is_none() || self.snapshot_stale
    }

    pub fn snapshot_rebuild(&self) -> bool {
        self.snapshot.is_none() || self.full_dirty
    }

    pub fn take_dirty(&mut self) -> Dirty {
        if std::mem::take(&mut self.full_dirty) {
            self.dirty.clear();
            self.transform_dirty.clear();
            return Dirty::Rebuild;
        }
        let ids = std::mem::take(&mut self.dirty);
        let paint = self.dirty_subtree(ids);
        let transform: Vec<WidgetId> = self.transform_dirty.iter().copied().collect();
        if !paint.is_empty() {
            let mut ids = paint;
            ids.extend(transform);
            Dirty::Paint(ids)
        } else if !transform.is_empty() {
            Dirty::Transform(transform)
        } else {
            Dirty::Empty
        }
    }

    fn dirty_subtree(&self, ids: HashSet<WidgetId>) -> Vec<WidgetId> {
        let mut expanded = HashSet::with_capacity(ids.len());
        let mut stack: Vec<WidgetId> = ids.into_iter().collect();
        while let Some(id) = stack.pop() {
            if !expanded.insert(id) {
                continue;
            }
            let Some(&slot) = self.index.get(&id) else {
                continue;
            };
            self.collapsed_ancestors(slot, &mut stack);
            for child in &self.nodes[slot.index()].children {
                stack.push(self.nodes[child.index()].id);
            }
        }
        expanded.into_iter().collect()
    }

    pub fn animating(&self) -> bool {
        self.active_transitions > 0 || self.external_animating || self.animated_effects()
    }

    fn animated_effects(&self) -> bool {
        self.nodes.iter().any(|node| {
            node.effect.as_ref().is_some_and(|effect| effect.animated)
                || matches!(&node.data, Content::Canvas(spec) if spec.animated)
        })
    }

    pub fn advance(&mut self, delta: Duration) -> bool {
        if delta.is_zero() {
            return self.animating();
        }
        let animated: Vec<_> = self
            .nodes
            .iter()
            .filter(|node| {
                matches!(&node.data, Content::Image(image) if image.is_external())
                    || matches!(&node.data, Content::Canvas(spec) if spec.animated)
            })
            .map(|node| node.id)
            .collect();
        let mut seen = HashSet::new();
        let mut changed = Vec::new();
        let mut external_animating = false;
        for &id in &animated {
            let Some(&slot) = self.index.get(&id) else {
                continue;
            };
            match &self.nodes[slot.index()].data {
                Content::Image(image) => {
                    let result = image.advance(delta, &mut seen);
                    external_animating |= result.animating;
                    if result.changed {
                        changed.push(id);
                    }
                }
                Content::Canvas(spec) if spec.animated => changed.push(id),
                _ => {}
            }
        }
        self.external_animating = external_animating;
        for id in changed.iter().copied() {
            self.mark_dirty(id);
        }
        let mut running = false;
        for index in 0..self.nodes.len() {
            let (id, active) = {
                let node = &mut self.nodes[index];
                let Some(transition) = node.transition.as_mut() else {
                    continue;
                };
                let active = transition.advance(delta);
                if !active {
                    node.transition = None;
                }
                (node.id, active)
            };
            if !active {
                self.active_transitions -= 1;
            }
            running |= active;
            self.mark_dirty(id);
        }
        running || !changed.is_empty() || self.external_animating
    }

    pub(super) fn retarget(&mut self, slot: Slot) {
        let styles = self.nodes[slot.index()].styles();
        let state = self.nodes[slot.index()].state;
        let durations = styles.transitions();
        let target = styles.resolve(state);
        let from = match self.nodes[slot.index()].transition.take() {
            Some(transition) if transition.to != target => {
                self.active_transitions -= 1;
                transition.style()
            }
            Some(transition) => {
                self.set_transition(slot, Some(transition));
                return;
            }
            None => self.nodes[slot.index()].shown,
        };
        self.nodes[slot.index()].shown = target;
        if durations.is_empty() {
            return;
        }
        let transition = (from != target).then(|| Transition::new(from, target, durations));
        self.set_transition(slot, transition);
    }
}

#[derive(Clone, Copy)]
struct Placement {
    side: AnchorSide,
    gap: i32,
    align: AnchorAlign,
    flip: bool,
}

fn resolve_anchors(nodes: &[Node], root: Slot, boxes: &mut [LayoutBox], viewport: Size) {
    let mut parents = HashMap::with_capacity(nodes.len());
    for (parent, node) in nodes.iter().enumerate() {
        for &child in &node.children {
            parents.insert(child, Slot(parent as u32));
        }
    }
    let anchors: Vec<(Slot, Anchor)> = nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| node.anchor.map(|anchor| (Slot(index as u32), anchor)))
        .collect();
    for (slot, anchor) in anchors {
        let Some(target) = find_target(nodes, root, slot, anchor.target, &parents) else {
            continue;
        };
        let layout = nodes[slot.index()].layout_style();
        let placement = Placement {
            side: layout.anchor_side,
            gap: layout.anchor_gap,
            align: layout.anchor_align,
            flip: layout.anchor_flip,
        };
        let target_box = boxes[target.index()].clone();
        let own_box = boxes[slot.index()].clone();
        let (x, y) = anchor_position(placement, &target_box, &own_box, viewport);
        shift_layout(slot, boxes, x - own_box.x, y - own_box.y, nodes);
    }
}

fn find_target(
    nodes: &[Node],
    root: Slot,
    slot: Slot,
    target: WidgetId,
    parents: &HashMap<Slot, Slot>,
) -> Option<Slot> {
    let mut ancestor = parents.get(&slot).copied();
    while let Some(current) = ancestor {
        if let Some(found) = find_in_subtree(nodes, current, slot, target) {
            return Some(found);
        }
        if current == root {
            break;
        }
        ancestor = parents.get(&current).copied();
    }
    None
}

fn find_in_subtree(nodes: &[Node], slot: Slot, skip: Slot, target: WidgetId) -> Option<Slot> {
    if slot != skip && nodes[slot.index()].id == target {
        return Some(slot);
    }
    nodes[slot.index()]
        .children
        .iter()
        .copied()
        .find_map(|child| find_in_subtree(nodes, child, skip, target))
}

fn shift_layout(slot: Slot, boxes: &mut [LayoutBox], dx: i32, dy: i32, nodes: &[Node]) {
    let own = &mut boxes[slot.index()];
    own.x += dx;
    own.y += dy;
    for &child in &nodes[slot.index()].children {
        if nodes[child.index()].z_order != ZOrder::Flow {
            continue;
        }
        shift_layout(child, boxes, dx, dy, nodes);
    }
}

fn anchor_position(
    placement: Placement,
    target: &LayoutBox,
    own: &LayoutBox,
    viewport: Size,
) -> (i32, i32) {
    let point = anchor_point(placement, target, own);
    if placement.flip && overflows(point, own, viewport) {
        let flipped = anchor_point(
            Placement {
                side: placement.side.opposite(),
                ..placement
            },
            target,
            own,
        );
        return clamp_point(flipped, own, viewport);
    }
    clamp_point(point, own, viewport)
}

fn anchor_point(placement: Placement, target: &LayoutBox, own: &LayoutBox) -> (i32, i32) {
    let x = i64::from(target.x);
    let y = i64::from(target.y);
    let width = i64::from(target.width);
    let height = i64::from(target.height);
    let own_width = i64::from(own.width);
    let own_height = i64::from(own.height);
    let gap = i64::from(placement.gap);
    let (x, y) = match placement.side {
        AnchorSide::Top => (
            aligned(x, width, own_width, placement.align),
            y - gap - own_height,
        ),
        AnchorSide::Bottom => (
            aligned(x, width, own_width, placement.align),
            y + height + gap,
        ),
        AnchorSide::Left => (
            x - gap - own_width,
            aligned(y, height, own_height, placement.align),
        ),
        AnchorSide::Right => (
            x + width + gap,
            aligned(y, height, own_height, placement.align),
        ),
    };
    (clamp_i32(x), clamp_i32(y))
}

fn aligned(origin: i64, length: i64, own: i64, align: AnchorAlign) -> i64 {
    match align {
        AnchorAlign::Start => origin,
        AnchorAlign::Center => origin + (length - own) / 2,
        AnchorAlign::End => origin + length - own,
    }
}

fn overflows(point: (i32, i32), own: &LayoutBox, viewport: Size) -> bool {
    point.0 < 0
        || point.1 < 0
        || i64::from(point.0) + i64::from(own.width) > i64::from(viewport.width)
        || i64::from(point.1) + i64::from(own.height) > i64::from(viewport.height)
}

fn clamp_point(point: (i32, i32), own: &LayoutBox, viewport: Size) -> (i32, i32) {
    let max_x = i64::from(viewport.width) - i64::from(own.width);
    let max_y = i64::from(viewport.height) - i64::from(own.height);
    (
        clamp_i32(i64::from(point.0).clamp(0, max_x.max(0))),
        clamp_i32(i64::from(point.1).clamp(0, max_y.max(0))),
    )
}

fn clamp_i32(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}
