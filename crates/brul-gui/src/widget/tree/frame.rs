use super::borders::{self, BorderEdge};
use super::*;
use crate::canvas::CanvasPainter;
use crate::layout::{self, LayoutBox, Size};
use crate::rect::ClipRect;
use crate::widget::snapshot::ClipNode;
use crate::{Border, BorderSegment, ClipRange, Scene, SceneItem};
use std::collections::{HashMap, HashSet};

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

struct BuildCtx<'a> {
    tree: &'a [Node],
    boxes: &'a [LayoutBox],
    texts: &'a HashMap<WidgetId, ShapedText>,
    painters: &'a HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    scene: &'a mut Scene,
    slots: Vec<Slot>,
    child_clips: Vec<ClipRange>,
    regular: usize,
}

pub(super) fn build_scene(
    tree: &[Node],
    root: Slot,
    geometry: &Geometry,
    texts: &HashMap<WidgetId, ShapedText>,
    painters: &HashMap<WidgetId, Rc<dyn CanvasPainter>>,
) -> Scene {
    let root_box = &geometry.boxes[root.index()];
    let mut scene = Scene {
        size: Size {
            width: root_box.width,
            height: root_box.height,
        },
        items: Vec::new(),
        index: HashMap::new(),
        clips: Vec::new(),
        clip_nodes: Vec::new(),
        clip_node_index: HashMap::new(),
        segments: HashMap::new(),
    };
    let mut ctx = BuildCtx {
        tree,
        boxes: &geometry.boxes,
        texts,
        painters,
        scene: &mut scene,
        slots: Vec::new(),
        child_clips: Vec::new(),
        regular: 0,
    };
    build_widget(&mut ctx, root, ClipRange::default(), None, false);
    let regular = ctx.regular;
    let slices = resolved_borders(&ctx);
    assemble_segments(&mut ctx, regular, slices);
    scene
}

fn push_clip_node(
    ctx: &mut BuildCtx<'_>,
    id: WidgetId,
    parent: Option<usize>,
    rect: ClipRect,
    leaf: bool,
) -> ClipRange {
    let at = ctx.scene.clip_nodes.len();
    let parent_range = parent
        .map(|index| ctx.scene.clip_nodes[index].range)
        .unwrap_or(ClipRange {
            offset: 0,
            count: 0,
        });
    let offset = ctx.scene.clips.len() as u32;
    for at in parent_range.offset..parent_range.offset + parent_range.count {
        let inherited = ctx.scene.clips[at as usize];
        ctx.scene.clips.push(inherited);
    }
    ctx.scene.clips.push(rect);
    let range = ClipRange {
        offset,
        count: parent_range.count + 1,
    };
    ctx.scene.clip_nodes.push(ClipNode {
        parent,
        rect,
        range,
    });
    ctx.scene.clip_node_index.insert((id, leaf), at);
    range
}

fn build_widget(
    ctx: &mut BuildCtx<'_>,
    slot: Slot,
    clip: ClipRange,
    parent_clip: Option<usize>,
    collapsed: bool,
) {
    let node = &ctx.tree[slot.index()];
    if !node.state.visible {
        return;
    }
    if matches!(node.data, Content::Structure) {
        for child in ordered_children(ctx.tree, &node.children) {
            build_widget(ctx, child, clip, parent_clip, collapsed);
        }
        return;
    }

    let layout_box = &ctx.boxes[slot.index()];
    let style = node.style();
    let child_collapsed = collapsed || node.border_mode == BorderMode::Collapsed;
    let canvas = canvas_clip(node, layout_box)
        .map(|rect| push_clip_node(ctx, node.id, parent_clip, rect, true));
    let at = ctx.scene.items.len();
    ctx.scene.index.insert(node.id, at);
    ctx.scene.items.push(scene_item(
        node,
        layout_box,
        ctx.texts,
        ctx.painters,
        (clip, canvas),
        child_collapsed,
        None,
    ));
    let (child_clip, child_parent) = if style.clip {
        let rect = ClipRect::new(
            layout_box.x,
            layout_box.y,
            layout_box.width,
            layout_box.height,
            style.border_radius,
        );
        let range = push_clip_node(ctx, node.id, parent_clip, rect, false);
        (range, Some(ctx.scene.clip_nodes.len() - 1))
    } else {
        (clip, parent_clip)
    };
    ctx.slots.push(slot);
    ctx.child_clips.push(child_clip);
    ctx.regular += 1;
    for child in ordered_children(ctx.tree, &node.children) {
        build_widget(ctx, child, child_clip, child_parent, child_collapsed);
    }
}

fn canvas_clip(node: &Node, layout_box: &LayoutBox) -> Option<ClipRect> {
    let layout_style = node.layout_style();
    let x = layout_box.x.saturating_add(
        layout_style
            .border_width
            .left
            .saturating_add(layout_style.padding.left) as i32,
    );
    let y = layout_box.y.saturating_add(
        layout_style
            .border_width
            .top
            .saturating_add(layout_style.padding.top) as i32,
    );
    let width = layout_box
        .width
        .saturating_sub(layout::inset_x(&layout_style));
    let height = layout_box
        .height
        .saturating_sub(layout::inset_y(&layout_style));
    (matches!(node.data, Content::Canvas(_)) && width > 0 && height > 0)
        .then(|| ClipRect::new(x, y, width, height, 0))
}

fn scene_item(
    node: &Node,
    layout_box: &LayoutBox,
    texts: &HashMap<WidgetId, ShapedText>,
    painters: &HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    clips: (ClipRange, Option<ClipRange>),
    collapsed: bool,
    segment: Option<BorderSegment>,
) -> SceneItem {
    let (clip, canvas_clip) = clips;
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
    let bounds = segment.map_or(
        (
            layout_box.x,
            layout_box.y,
            layout_box.width,
            layout_box.height,
        ),
        |segment| {
            (
                segment.rect.x,
                segment.rect.y,
                segment.rect.width,
                segment.rect.height,
            )
        },
    );
    SceneItem {
        id: node.id,
        owner: node.id,
        x: bounds.0,
        y: bounds.1,
        width: bounds.2,
        height: bounds.3,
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
        clip,
        canvas_clip,
        segment,
    }
}

struct BorderSlice {
    after: usize,
    node: usize,
    owner: WidgetId,
    clip: ClipRange,
    segments: Vec<BorderSegment>,
}

fn resolved_borders(ctx: &BuildCtx<'_>) -> Vec<BorderSlice> {
    let tree = ctx.tree;
    let order: Vec<WidgetId> = ctx
        .slots
        .iter()
        .map(|&slot| tree[slot.index()].id)
        .collect();
    ctx.slots
        .iter()
        .enumerate()
        .filter(|&(_, &slot)| tree[slot.index()].border_mode == BorderMode::Collapsed)
        .filter_map(|(node, &slot)| {
            let mut edges = Vec::new();
            collect_edges(tree, slot, slot, ctx.boxes, &mut edges);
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
                    let Some(&at) = ctx.scene.index.get(&id) else {
                        return false;
                    };
                    let candidate = ctx.slots[at];
                    tree[candidate.index()].z_order == ZOrder::Flow
                        && is_descendant(tree, slot, candidate)
                })
                .map(|(at, _)| at)
                .max()
                .unwrap_or(owner_node);
            Some(BorderSlice {
                after: after.max(owner_node),
                node,
                owner: order[owner_node],
                clip: ctx.child_clips[node],
                segments,
            })
        })
        .collect()
}

fn assemble_segments(ctx: &mut BuildCtx<'_>, regular: usize, mut slices: Vec<BorderSlice>) {
    slices.sort_by_key(|slice| (slice.after, slice.node));
    let scene = &mut ctx.scene;
    let mut built = Vec::with_capacity(regular);
    built.append(&mut scene.items);
    let mut buckets: Vec<Vec<SceneItem>> = vec![Vec::new(); regular + 1];
    for slice in &slices {
        let at = slice.after.min(regular);
        let owner_at = scene
            .index
            .get(&slice.owner)
            .copied()
            .unwrap_or(at.saturating_sub(1).min(regular - 1));
        let style = built[owner_at].style;
        let clip = slice.clip;
        let id = built[at.min(regular - 1)].id;
        for segment in &slice.segments {
            buckets[at].push(SceneItem {
                id,
                owner: slice.owner,
                x: segment.rect.x,
                y: segment.rect.y,
                width: segment.rect.width,
                height: segment.rect.height,
                border: Border::empty(),
                content_x: 0,
                content_y: 0,
                content_width: 0,
                content_height: 0,
                state: WidgetState::default(),
                style,
                content: SnapshotContent::View,
                effect: None,
                clip,
                canvas_clip: None,
                segment: Some(*segment),
            });
        }
    }

    let mut items = Vec::with_capacity(regular + buckets.iter().map(Vec::len).sum::<usize>());
    let mut index = HashMap::new();
    let mut segments: HashMap<WidgetId, Vec<usize>> = HashMap::new();
    for at in 0..regular {
        let item = built[at].clone();
        index.insert(item.id, items.len());
        items.push(item);
        for segment in buckets[at].drain(..) {
            let slot = items.len();
            segments.entry(segment.owner).or_default().push(slot);
            items.push(segment);
        }
    }
    for segment in buckets[regular].drain(..) {
        let slot = items.len();
        segments.entry(segment.owner).or_default().push(slot);
        items.push(segment);
    }
    scene.items = items;
    scene.index = index;
    scene.segments = segments;
}

pub(super) fn patch_geometry(
    scene: &mut Scene,
    tree: &[Node],
    slot_index: &HashMap<WidgetId, Slot>,
    boxes: &[LayoutBox],
    texts: &HashMap<WidgetId, ShapedText>,
    painters: &HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    changed: &HashSet<WidgetId>,
) -> bool {
    let slots = topmost_slots(tree, slot_index, changed);
    for &slot in &slots {
        if !patch_geometry_subtree(scene, tree, boxes, texts, painters, slot) {
            return false;
        }
    }
    compile_clips(scene);
    let owners = collapsed_owners(tree, &slots);
    refresh_segments(scene, tree, slot_index, boxes, &owners)
}

fn patch_geometry_subtree(
    scene: &mut Scene,
    tree: &[Node],
    boxes: &[LayoutBox],
    texts: &HashMap<WidgetId, ShapedText>,
    painters: &HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    slot: Slot,
) -> bool {
    let node = &tree[slot.index()];
    if !node.state.visible {
        return true;
    }
    let style = node.style();
    if !matches!(node.data, Content::Structure) {
        let Some(&at) = scene.index.get(&node.id) else {
            return false;
        };
        let collapsed = ancestor_collapsed(tree, slot);
        let clips = (scene.items[at].clip, scene.items[at].canvas_clip);
        scene.items[at] = scene_item(
            node,
            &boxes[slot.index()],
            texts,
            painters,
            clips,
            collapsed,
            None,
        );
        if let Some(rect) = canvas_clip(node, &boxes[slot.index()]) {
            let Some(&index) = scene.clip_node_index.get(&(node.id, true)) else {
                return false;
            };
            scene.clip_nodes[index].rect = rect;
        }
        if style.clip
            && let Some(&index) = scene.clip_node_index.get(&(node.id, false))
        {
            let box_ = &boxes[slot.index()];
            scene.clip_nodes[index].rect =
                ClipRect::new(box_.x, box_.y, box_.width, box_.height, style.border_radius);
        }
    }
    for &child in &node.children {
        if !patch_geometry_subtree(scene, tree, boxes, texts, painters, child) {
            return false;
        }
    }
    true
}

pub(super) fn patch_visual(
    scene: &mut Scene,
    tree: &[Node],
    slot_index: &HashMap<WidgetId, Slot>,
    boxes: &[LayoutBox],
    texts: &HashMap<WidgetId, ShapedText>,
    painters: &HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    changed: &HashSet<WidgetId>,
) -> bool {
    for &id in changed {
        let Some(&slot) = slot_index.get(&id) else {
            return false;
        };
        let Some(&at) = scene.index.get(&id) else {
            continue;
        };
        let node = &tree[slot.index()];
        if !node.state.visible {
            return false;
        }
        let clips = (scene.items[at].clip, scene.items[at].canvas_clip);
        scene.items[at] = scene_item(
            node,
            &boxes[slot.index()],
            texts,
            painters,
            clips,
            ancestor_collapsed(tree, slot),
            None,
        );
    }
    let owners = collapsed_owners(tree, &topmost_slots(tree, slot_index, changed));
    refresh_segments(scene, tree, slot_index, boxes, &owners)
}

fn compile_clips(scene: &mut Scene) {
    let mut clips = Vec::with_capacity(scene.clips.len());
    for index in 0..scene.clip_nodes.len() {
        let parent = scene.clip_nodes[index]
            .parent
            .map(|parent| scene.clip_nodes[parent].range);
        let offset = clips.len() as u32;
        let count = if let Some(range) = parent {
            clips.extend_from_slice(
                &scene.clips[range.offset as usize..(range.offset + range.count) as usize],
            );
            range.count + 1
        } else {
            1
        };
        clips.push(scene.clip_nodes[index].rect);
        scene.clip_nodes[index].range = ClipRange { offset, count };
    }
    scene.clips = clips;
}

fn collapsed_owners(tree: &[Node], slots: &[Slot]) -> HashSet<WidgetId> {
    let mut owners = HashSet::new();
    for &slot in slots {
        let mut current = Some(slot);
        while let Some(at) = current {
            let node = &tree[at.index()];
            if node.border_mode == BorderMode::Collapsed {
                owners.insert(node.id);
            }
            current = node.parent;
        }
    }
    owners
}

fn refresh_segments(
    scene: &mut Scene,
    tree: &[Node],
    slot_index: &HashMap<WidgetId, Slot>,
    boxes: &[LayoutBox],
    owners: &HashSet<WidgetId>,
) -> bool {
    for &owner_id in owners {
        let Some(slots) = scene.segments.get(&owner_id).cloned() else {
            continue;
        };
        let Some(&owner_slot) = slot_index.get(&owner_id) else {
            return false;
        };
        let mut edges = Vec::new();
        collect_edges(tree, owner_slot, owner_slot, boxes, &mut edges);
        let segments = borders::resolve(&edges);
        if segments.len() != slots.len() {
            return false;
        }
        let style = scene
            .index
            .get(&owner_id)
            .and_then(|&at| scene.items.get(at))
            .map(|item| item.style);
        for (&at, segment) in slots.iter().zip(&segments) {
            let item = &mut scene.items[at];
            item.segment = Some(*segment);
            item.x = segment.rect.x;
            item.y = segment.rect.y;
            item.width = segment.rect.width;
            item.height = segment.rect.height;
            if let Some(style) = &style {
                item.style = *style;
            }
        }
    }
    true
}

pub(super) fn topmost_slots(
    tree: &[Node],
    slot_index: &HashMap<WidgetId, Slot>,
    ids: &HashSet<WidgetId>,
) -> Vec<Slot> {
    let slots: HashSet<Slot> = ids
        .iter()
        .filter_map(|id| slot_index.get(id).copied())
        .collect();
    slots
        .iter()
        .copied()
        .filter(|&slot| {
            let mut parent = tree[slot.index()].parent;
            while let Some(current) = parent {
                if slots.contains(&current) {
                    return false;
                }
                parent = tree[current.index()].parent;
            }
            true
        })
        .collect()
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
    let right = left + box_.width as i32 - widths.right as i32;
    let bottom = top + box_.height as i32 - widths.bottom as i32;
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
