use super::frame::{build_scene, patch_geometry, patch_visual};
use super::mechanism::StateChange;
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
        self.scene = None;
        self.rebuild = true;
        self.hover_dirty = true;
        self.layout_dirty = false;
        self.geometry_dirty.clear();
        self.visual_dirty.clear();
        self.reshape.clear();
        self.pending = Dirty::all();
        self.scene_stale = true;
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

    pub fn snapshot(&mut self) -> Result<&Scene, WidgetError> {
        let delta = self.drain_dirty();
        self.apply_snapshot(delta, true)
    }

    pub fn snapshot_with_dirty(&mut self, dirty: &Dirty) -> Result<&Scene, WidgetError> {
        let mut delta = self.drain_dirty();
        delta += dirty.clone();
        self.apply_snapshot(delta, false)
    }

    fn drain_dirty(&mut self) -> Dirty {
        let mut delta = std::mem::take(&mut self.pending);
        delta.geometry.extend(self.geometry_dirty.drain());
        delta.visual.extend(self.visual_dirty.drain());
        delta
    }

    fn apply_snapshot(&mut self, mut delta: Dirty, remember: bool) -> Result<&Scene, WidgetError> {
        let geometry = self.geometry.take().ok_or(WidgetError::NoLayout)?;
        delta.rebuild |= self.rebuild;
        let rebuild = self.scene.is_none() || delta.rebuild;
        if rebuild || !self.patch_scene(&delta, &geometry) {
            let scene = build_scene(
                &self.nodes,
                self.root,
                &geometry,
                &self.texts,
                &self.painters,
            );
            self.scene = Some(scene);
        }
        if remember && !delta.is_empty() {
            self.last_patch = Some(delta);
        }
        self.rebuild = false;
        self.geometry = Some(geometry);
        self.scene_stale = false;
        Ok(self.scene.as_ref().expect("scene built"))
    }

    fn patch_scene(&mut self, delta: &Dirty, geometry: &Geometry) -> bool {
        let Some(scene) = self.scene.as_mut() else {
            return false;
        };
        let geometry_ids: HashSet<WidgetId> = delta.geometry.iter().copied().collect();
        let visual_ids: HashSet<WidgetId> = delta.visual.iter().copied().collect();
        if !geometry_ids.is_empty()
            && !patch_geometry(
                scene,
                &self.nodes,
                &self.index,
                &geometry.boxes,
                &self.texts,
                &self.painters,
                &geometry_ids,
            )
        {
            return false;
        }
        if !visual_ids.is_empty()
            && !patch_visual(
                scene,
                &self.nodes,
                &self.index,
                &geometry.boxes,
                &self.texts,
                &self.painters,
                &visual_ids,
            )
        {
            return false;
        }
        true
    }

    pub fn snapshot_dirty(&self) -> bool {
        self.scene.is_none() || self.scene_stale
    }

    pub fn snapshot_rebuild(&self) -> bool {
        self.scene.is_none() || self.rebuild || self.pending.rebuild
    }

    pub fn take_dirty(&mut self) -> Dirty {
        if std::mem::take(&mut self.rebuild) {
            self.geometry_dirty.clear();
            self.visual_dirty.clear();
            self.pending = Dirty::default();
            self.last_patch = None;
            return Dirty::all();
        }
        let mut dirty = std::mem::take(&mut self.pending);
        dirty.geometry.extend(self.geometry_dirty.iter().copied());
        dirty.visual.extend(self.visual_dirty.iter().copied());
        if dirty.is_empty() {
            return self.last_patch.take().unwrap_or_default();
        }
        self.last_patch = None;
        dirty
    }

    pub(super) fn dirty_subtree(&self, ids: HashSet<WidgetId>) -> Vec<WidgetId> {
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
        !self.transitioning.is_empty() || self.external_animating || self.animated_effects()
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
                (node.id, transition.advance(delta))
            };
            if !active {
                self.set_transition(Slot(index as u32), None);
            }
            running |= active;
            self.mark_dirty(id);
        }
        running || !changed.is_empty() || self.external_animating
    }

    pub(super) fn set_transition(&mut self, slot: Slot, transition: Option<Transition>) {
        if transition.is_some() {
            self.transitioning.insert(slot);
        } else {
            self.transitioning.remove(&slot);
        }
        self.nodes[slot.index()].transition = transition;
    }

    pub(super) fn update_visual(
        &mut self,
        slot: Slot,
        change: StateChange,
        update: impl FnOnce(&mut Node),
    ) -> WidgetStyle {
        let previous = self.nodes[slot.index()].style();
        update(&mut self.nodes[slot.index()]);
        let styles = self.nodes[slot.index()].styles();
        let target = styles.resolve(self.nodes[slot.index()].state);
        let active = self.nodes[slot.index()].transition.as_ref();
        let from = match (change, active) {
            (StateChange::Animated, Some(active)) if active.to == target => return target,
            (StateChange::Animated, Some(active)) => active.style(),
            (StateChange::Animated, None) | (StateChange::Immediate, _) => previous,
        };
        let transition = match change {
            StateChange::Immediate => None,
            StateChange::Animated => {
                let durations = styles.transitions();
                (from != target && !durations.is_empty())
                    .then(|| Transition::new(from, target, durations))
            }
        };
        self.set_transition(slot, transition);
        target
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
