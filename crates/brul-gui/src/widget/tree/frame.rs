use super::borders::{self, BorderEdge};
use super::*;
use crate::canvas::CanvasPainter;
use crate::layout::{self, LayoutBox, Size};
use crate::rect::ClipRect;
use crate::{Border, ResolvedBorders};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct HitScratch {
    pub clips: Vec<ClipRect>,
    pub path: Vec<Slot>,
    pub active: Vec<Slot>,
}

impl HitScratch {
    pub fn clear(&mut self) {
        self.clips.clear();
        self.path.clear();
    }
}

struct SnapshotCtx<'a> {
    texts: &'a HashMap<WidgetId, ShapedText>,
    painters: &'a HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    clips: Vec<ClipRect>,
    nodes: &'a mut Vec<WidgetSnapshotNode>,
    slots: &'a mut Vec<Slot>,
}

fn ordered_children<'a>(tree: &'a [Node], children: &'a [Slot]) -> impl Iterator<Item = Slot> + 'a {
    [ZOrder::Backdrop, ZOrder::Flow, ZOrder::Overlay]
        .into_iter()
        .flat_map(move |z_order| {
            children
                .iter()
                .copied()
                .filter(move |&child| tree[child.index()].z_order == z_order)
        })
}

pub(super) fn build_snapshot(
    tree: &[Node],
    root: Slot,
    index: &HashMap<WidgetId, Slot>,
    geometry: &Geometry,
    texts: &HashMap<WidgetId, ShapedText>,
    painters: &HashMap<WidgetId, Rc<dyn CanvasPainter>>,
) -> WidgetSnapshot {
    let mut nodes = Vec::new();
    let mut slots = Vec::new();
    let mut ctx = SnapshotCtx {
        texts,
        painters,
        clips: Vec::new(),
        nodes: &mut nodes,
        slots: &mut slots,
    };
    snapshot_widget(tree, root, &geometry.boxes, false, &mut ctx);
    let snapshot_index = nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (node.id, at))
        .collect();
    let borders = resolved_borders(tree, &slots, index, &geometry.boxes);
    let root_box = &geometry.boxes[root.index()];
    WidgetSnapshot {
        size: Size {
            width: root_box.width,
            height: root_box.height,
        },
        nodes,
        index: snapshot_index,
        borders,
    }
}

fn snapshot_widget(
    tree: &[Node],
    slot: Slot,
    boxes: &[LayoutBox],
    collapsed: bool,
    ctx: &mut SnapshotCtx<'_>,
) {
    let node = &tree[slot.index()];
    if !node.state.visible {
        return;
    }
    if matches!(node.data, Content::Structure) {
        for child in ordered_children(tree, &node.children) {
            snapshot_widget(tree, child, boxes, collapsed, ctx);
        }
        return;
    }

    let layout_box = &boxes[slot.index()];
    let style = node.style();
    ctx.slots.push(slot);
    ctx.nodes.push(snapshot_node(
        node,
        layout_box,
        ctx.texts,
        ctx.painters,
        &ctx.clips,
        collapsed,
    ));

    let mut child_clips = ctx.clips.clone();
    if style.clip {
        child_clips.push(ClipRect::new(
            layout_box.x,
            layout_box.y,
            layout_box.width,
            layout_box.height,
            style.border_radius,
        ));
    }
    let clips = std::mem::replace(&mut ctx.clips, child_clips);
    let child_collapsed = collapsed || node.border_mode == BorderMode::Collapsed;
    for child in ordered_children(tree, &node.children) {
        snapshot_widget(tree, child, boxes, child_collapsed, ctx);
    }
    ctx.clips = clips;
}

pub(super) fn snapshot_node(
    node: &Node,
    layout_box: &LayoutBox,
    texts: &HashMap<WidgetId, ShapedText>,
    painters: &HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    clips: &[ClipRect],
    collapsed: bool,
) -> WidgetSnapshotNode {
    let layout_style = node.layout_style();
    let style = node.style();
    let content_x = layout_box.x.saturating_add(
        layout_style
            .border_width
            .left
            .saturating_add(layout_style.padding.left) as i32,
    );
    let content_y = layout_box.y.saturating_add(
        layout_style
            .border_width
            .top
            .saturating_add(layout_style.padding.top) as i32,
    );
    let content_width = layout_box
        .width
        .saturating_sub(layout::inset_x(&layout_style));
    let content_height = layout_box
        .height
        .saturating_sub(layout::inset_y(&layout_style));
    let mut node_clips = clips.to_vec();
    if matches!(node.data, Content::Canvas(_)) && content_width > 0 && content_height > 0 {
        node_clips.push(ClipRect::new(
            content_x,
            content_y,
            content_width,
            content_height,
            0,
        ));
    }
    let content = match &node.data {
        Content::View | Content::Structure => SnapshotContent::View,
        Content::Text { .. } => SnapshotContent::Text {
            layout: texts
                .get(&node.id)
                .map(|cached| cached.variants.resolve(node.state)),
        },
        Content::Image(image) => SnapshotContent::Image {
            image: image.clone(),
        },
        Content::Canvas(_) => SnapshotContent::Canvas {
            painter: painters.get(&node.id).cloned(),
        },
        Content::PlatformView(spec) => SnapshotContent::PlatformView { spec: spec.clone() },
    };

    WidgetSnapshotNode {
        id: node.id,
        x: layout_box.x,
        y: layout_box.y,
        width: layout_box.width,
        height: layout_box.height,
        border: if collapsed {
            Border::empty()
        } else {
            Border::new(layout_style.border_width, style.border)
        },
        content_x,
        content_y,
        content_width,
        content_height,
        state: node.state,
        style,
        content,
        effect: node.effect.clone(),
        clips: node_clips,
    }
}

fn resolved_borders(
    tree: &[Node],
    slots: &[Slot],
    slot_index: &HashMap<WidgetId, Slot>,
    boxes: &[LayoutBox],
) -> Vec<ResolvedBorders> {
    let order: Vec<WidgetId> = slots.iter().map(|&slot| tree[slot.index()].id).collect();
    slots
        .iter()
        .filter(|&&slot| tree[slot.index()].border_mode == BorderMode::Collapsed)
        .filter_map(|&slot| resolve_collapsed_borders(tree, slot, slot_index, &order, boxes))
        .collect()
}

pub(super) fn resolve_collapsed_borders(
    tree: &[Node],
    slot: Slot,
    slot_index: &HashMap<WidgetId, Slot>,
    order: &[WidgetId],
    boxes: &[LayoutBox],
) -> Option<ResolvedBorders> {
    let mut edges = Vec::new();
    collect_edges(tree, slot, slot, boxes, &mut edges);
    let segments = borders::resolve(&edges);
    if segments.is_empty() {
        return None;
    }
    let mut ancestor = Some(slot);
    let owner_node = loop {
        let current = ancestor?;
        if let Some(at) = order.iter().position(|&id| id == tree[current.index()].id) {
            break at;
        }
        ancestor = tree[current.index()].parent;
    };
    let after = order
        .iter()
        .enumerate()
        .skip(owner_node + 1)
        .filter(|&(_, &id)| {
            slot_index.get(&id).is_some_and(|&candidate| {
                tree[candidate.index()].z_order == ZOrder::Flow
                    && is_descendant(tree, slot, candidate)
            })
        })
        .map(|(at, _)| at)
        .max()
        .unwrap_or(owner_node);
    Some(ResolvedBorders {
        owner: tree[slot.index()].id,
        node: owner_node,
        after: after.max(owner_node),
        segments,
    })
}

pub(super) fn inherited_clips(
    tree: &[Node],
    boxes: &[LayoutBox],
    snapshot: &[WidgetSnapshotNode],
    slot: Slot,
) -> (Vec<ClipRect>, bool) {
    let mut ancestor = tree[slot.index()].parent;
    let mut collapsed = false;
    while let Some(current) = ancestor {
        let node = &tree[current.index()];
        if let Some(at) = snapshot.iter().position(|entry| entry.id == node.id) {
            let style = node.style();
            let mut clips = snapshot[at].clips.clone();
            if style.clip {
                let box_ = &boxes[current.index()];
                clips.push(ClipRect::new(
                    box_.x,
                    box_.y,
                    box_.width,
                    box_.height,
                    style.border_radius,
                ));
            }
            return (clips, collapsed);
        }
        collapsed = collapsed || node.border_mode == BorderMode::Collapsed;
        ancestor = node.parent;
    }
    (Vec::new(), collapsed)
}

pub(super) fn ancestor_collapsed(tree: &[Node], slot: Slot) -> bool {
    let mut ancestor = tree[slot.index()].parent;
    let mut collapsed = false;
    while let Some(current) = ancestor {
        let node = &tree[current.index()];
        collapsed = collapsed || node.border_mode == BorderMode::Collapsed;
        ancestor = node.parent;
    }
    collapsed
}

pub(super) struct PatchContext<'a> {
    pub tree: &'a [Node],
    pub boxes: &'a [LayoutBox],
    pub texts: &'a HashMap<WidgetId, ShapedText>,
    pub painters: &'a HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    pub snapshot: &'a mut WidgetSnapshot,
}

pub(super) fn patch_snapshot_subtree(
    ctx: &mut PatchContext<'_>,
    slot: Slot,
    collapsed: bool,
    clips: &[ClipRect],
) {
    let node = &ctx.tree[slot.index()];
    if !node.state.visible {
        return;
    }
    if matches!(node.data, Content::Structure) {
        for child in ordered_children(ctx.tree, &node.children) {
            patch_snapshot_subtree(ctx, child, collapsed, clips);
        }
        return;
    }
    let Some(&at) = ctx.snapshot.index.get(&node.id) else {
        return;
    };
    let layout_box = &ctx.boxes[slot.index()];
    let style = node.style();
    ctx.snapshot.nodes[at] =
        snapshot_node(node, layout_box, ctx.texts, ctx.painters, clips, collapsed);
    let mut child_clips = clips.to_vec();
    if style.clip {
        child_clips.push(ClipRect::new(
            layout_box.x,
            layout_box.y,
            layout_box.width,
            layout_box.height,
            style.border_radius,
        ));
    }
    let child_collapsed = collapsed || node.border_mode == BorderMode::Collapsed;
    for child in ordered_children(ctx.tree, &node.children) {
        patch_snapshot_subtree(ctx, child, child_collapsed, &child_clips);
    }
}

fn is_descendant(tree: &[Node], ancestor: Slot, mut slot: Slot) -> bool {
    while let Some(parent) = tree[slot.index()].parent {
        if parent == ancestor {
            return true;
        }
        slot = parent;
    }
    false
}

fn collect_edges(
    tree: &[Node],
    slot: Slot,
    origin: Slot,
    boxes: &[LayoutBox],
    out: &mut Vec<BorderEdge>,
) {
    let node = &tree[slot.index()];
    if !node.state.visible || (node.border_mode == BorderMode::Collapsed && slot != origin) {
        return;
    }
    if matches!(node.data, Content::Structure) {
        for &child in &node.children {
            collect_edges(tree, child, origin, boxes, out);
        }
        return;
    }
    if !matches!(node.data, Content::PlatformView(_)) && slot_has_own_border(tree, slot, boxes) {
        collect_edges_from_box(tree, slot, boxes, out);
    }
    for &child in &node.children {
        collect_edges(tree, child, origin, boxes, out);
    }
}

fn slot_has_own_border(tree: &[Node], slot: Slot, boxes: &[LayoutBox]) -> bool {
    let box_ = &boxes[slot.index()];
    box_.width > 0 && box_.height > 0 && node_border(tree, slot).visible()
}

fn node_border(tree: &[Node], slot: Slot) -> Border {
    let node = &tree[slot.index()];
    Border::new(node.layout_style().border_width, node.style().border)
}

fn collect_edges_from_box(
    tree: &[Node],
    slot: Slot,
    boxes: &[LayoutBox],
    out: &mut Vec<BorderEdge>,
) {
    let box_ = &boxes[slot.index()];
    let border = node_border(tree, slot);
    let widths = border.widths;
    let colors = border.colors;
    let left = box_.x;
    let top = box_.y;
    let right = left + box_.width as i32;
    let bottom = top + box_.height as i32;
    let sides = [
        (true, top, left, right, widths.top, colors.top),
        (true, bottom, left, right, widths.bottom, colors.bottom),
        (false, left, top, bottom, widths.left, colors.left),
        (false, right, top, bottom, widths.right, colors.right),
    ];
    for (horizontal, line, start, end, width, color) in sides {
        out.push(BorderEdge {
            horizontal,
            line,
            start,
            end,
            width,
            color,
        });
    }
}

pub(super) fn collect_hit(
    tree: &[Node],
    slot: Slot,
    boxes: &[LayoutBox],
    scratch: &mut HitScratch,
    x: i32,
    y: i32,
) -> bool {
    let node = &tree[slot.index()];
    let structure = matches!(node.data, Content::Structure);
    if node.z_order == ZOrder::Backdrop
        || !node.state.visible
        || matches!(node.data, Content::PlatformView(_))
        || (!structure && !contains(&boxes[slot.index()], x, y))
        || !scratch.clips.iter().all(|clip| clip.contains(x, y))
    {
        return false;
    }

    let style = node.style();
    let clip = style.clip.then(|| {
        let layout_box = &boxes[slot.index()];
        ClipRect::new(
            layout_box.x,
            layout_box.y,
            layout_box.width,
            layout_box.height,
            style.border_radius,
        )
    });
    if let Some(clip) = clip {
        scratch.clips.push(clip);
    }
    scratch.path.push(slot);

    let mut hit = false;
    for z_order in [ZOrder::Overlay, ZOrder::Flow] {
        for &child in node.children.iter().rev() {
            if tree[child.index()].z_order != z_order {
                continue;
            }
            if collect_hit(tree, child, boxes, scratch, x, y) {
                hit = true;
                break;
            }
        }
        if hit {
            break;
        }
    }

    if clip.is_some() {
        scratch.clips.pop();
    }
    if hit {
        return true;
    }
    if node.z_order != ZOrder::Flow || structure {
        scratch.path.pop();
        return false;
    }
    true
}

pub(super) fn contains(layout_box: &LayoutBox, x: i32, y: i32) -> bool {
    let right = i64::from(layout_box.x) + i64::from(layout_box.width);
    let bottom = i64::from(layout_box.y) + i64::from(layout_box.height);
    i64::from(x) >= i64::from(layout_box.x)
        && i64::from(y) >= i64::from(layout_box.y)
        && i64::from(x) < right
        && i64::from(y) < bottom
}

pub(super) fn common_prefix(left: &[Slot], right: &[Slot]) -> usize {
    left.iter()
        .zip(right)
        .take_while(|(left, right)| left == right)
        .count()
}
