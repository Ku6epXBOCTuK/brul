use super::grid_lines;
use super::*;
use crate::canvas::CanvasPainter;
use crate::layout::{self, LayoutBox, Size};
use crate::rect::ClipRect;
use crate::widget::snapshot::{ClipNode, LineSliceMeta};
use crate::{Border, BorderSegment, ClipRange, Scene, SceneItem};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct HitScratch {
    pub clips: Vec<ClipRect>,
    pub path: Vec<Slot>,
    pub active: Vec<WidgetId>,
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
    texts: &'a HashMap<WidgetId, TextVariants>,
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
    texts: &HashMap<WidgetId, TextVariants>,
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
        line_slices: HashMap::new(),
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
    assemble_lines(&mut ctx, root, regular);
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
    hide_border: bool,
) {
    let node = &ctx.tree[slot.index()];
    if !node.state.visible {
        return;
    }
    if matches!(node.data, Content::Structure) {
        for child in ordered_children(ctx.tree, &node.children) {
            build_widget(ctx, child, clip, parent_clip, hide_border);
        }
        return;
    }

    let layout_box = &ctx.boxes[slot.index()];
    let style = node.style();
    let child_hide_border = hide_border || node.border_mode == BorderMode::GridLines;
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
        hide_border,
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
        build_widget(ctx, child, child_clip, child_parent, child_hide_border);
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
    texts: &HashMap<WidgetId, TextVariants>,
    painters: &HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    clips: (ClipRange, Option<ClipRange>),
    hide_border: bool,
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
                .map(|variants| variants.resolve(node.state)),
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
        border: if hide_border {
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

fn line_slices(ctx: &BuildCtx<'_>, root: Slot) -> HashMap<WidgetId, LineSliceMeta> {
    let tree = ctx.tree;
    let regular = ctx.regular;
    let position: HashMap<WidgetId, usize> = ctx
        .slots
        .iter()
        .enumerate()
        .map(|(at, &slot)| (tree[slot.index()].id, at))
        .collect();
    let mut slices = HashMap::new();
    'roots: for slot in grid_line_roots(tree, root) {
        let mut ancestor = Some(slot);
        let owner_node = loop {
            let Some(current) = ancestor else {
                continue 'roots;
            };
            if let Some(&at) = position.get(&tree[current.index()].id) {
                break at;
            }
            ancestor = tree[current.index()].parent;
        };
        let after = ctx
            .slots
            .iter()
            .enumerate()
            .skip(owner_node + 1)
            .filter(|&(_, &candidate)| {
                tree[candidate.index()].z_order == ZOrder::Flow
                    && is_descendant(tree, slot, candidate)
            })
            .map(|(at, _)| at)
            .max()
            .unwrap_or(owner_node);
        slices.insert(
            tree[slot.index()].id,
            LineSliceMeta {
                after: after.max(owner_node).min(regular),
                clip: ctx.child_clips[owner_node],
            },
        );
    }
    slices
}

fn segment_item(segment: BorderSegment, owner: WidgetId, slice: LineSliceMeta) -> SceneItem {
    SceneItem {
        id: owner,
        owner,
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
        style: WidgetStyle::default(),
        content: SnapshotContent::View,
        effect: None,
        clip: slice.clip,
        canvas_clip: None,
        segment: Some(segment),
    }
}

fn rebuild_items(scene: &mut Scene, mut buckets: Vec<Vec<SceneItem>>) {
    let regular: Vec<SceneItem> = scene
        .items
        .iter()
        .filter(|item| item.segment.is_none())
        .cloned()
        .collect();
    let mut items = Vec::with_capacity(regular.len() + buckets.iter().map(Vec::len).sum::<usize>());
    let mut index = HashMap::with_capacity(regular.len());
    for (at, item) in regular.into_iter().enumerate() {
        index.insert(item.id, items.len());
        items.push(item);
        items.append(&mut buckets[at]);
    }
    if let Some(tail) = buckets.last_mut() {
        items.append(tail);
    }
    scene.items = items;
    scene.index = index;
}

fn assemble_lines(ctx: &mut BuildCtx<'_>, root: Slot, regular: usize) {
    let slices = line_slices(ctx, root);
    let scene = &mut ctx.scene;
    scene.line_slices = slices.clone();
    let mut buckets: Vec<Vec<SceneItem>> = vec![Vec::new(); regular + 1];
    for (segment, owner) in resolved_segments(ctx.tree, ctx.boxes) {
        if let Some(&slice) = slices.get(&owner) {
            buckets[slice.after.min(regular)].push(segment_item(segment, owner, slice));
        }
    }
    rebuild_items(scene, buckets);
}

pub(super) fn patch_geometry(
    scene: &mut Scene,
    tree: &[Node],
    slot_index: &HashMap<WidgetId, Slot>,
    boxes: &[LayoutBox],
    texts: &HashMap<WidgetId, TextVariants>,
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
    refresh_lines(scene, tree, boxes);
    true
}

fn patch_geometry_subtree(
    scene: &mut Scene,
    tree: &[Node],
    boxes: &[LayoutBox],
    texts: &HashMap<WidgetId, TextVariants>,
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
        let hide_border = ancestor_grid_lines(tree, slot);
        let clips = (scene.items[at].clip, scene.items[at].canvas_clip);
        scene.items[at] = scene_item(
            node,
            &boxes[slot.index()],
            texts,
            painters,
            clips,
            hide_border,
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
    texts: &HashMap<WidgetId, TextVariants>,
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
            ancestor_grid_lines(tree, slot),
            None,
        );
    }
    refresh_lines(scene, tree, boxes);
    true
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

fn refresh_lines(scene: &mut Scene, tree: &[Node], boxes: &[LayoutBox]) {
    if scene.line_slices.is_empty() {
        return;
    }
    let slices = scene.line_slices.clone();
    let regular = scene
        .items
        .iter()
        .filter(|item| item.segment.is_none())
        .count();
    let mut buckets: Vec<Vec<SceneItem>> = vec![Vec::new(); regular + 1];
    for (segment, owner) in resolved_segments(tree, boxes) {
        if let Some(&slice) = slices.get(&owner) {
            buckets[slice.after.min(regular)].push(segment_item(segment, owner, slice));
        }
    }
    rebuild_items(scene, buckets);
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

fn root_slot(tree: &[Node]) -> Slot {
    Slot(
        tree.iter()
            .position(|node| node.parent.is_none())
            .unwrap_or(0) as u32,
    )
}

fn grid_line_roots(tree: &[Node], root: Slot) -> Vec<Slot> {
    fn walk(tree: &[Node], slot: Slot, out: &mut Vec<Slot>) {
        let node = &tree[slot.index()];
        if !node.state.visible {
            return;
        }
        if node.border_mode == BorderMode::GridLines {
            out.push(slot);
        }
        for &child in &node.children {
            walk(tree, child, out);
        }
    }
    let mut roots = Vec::new();
    walk(tree, root, &mut roots);
    roots
}

fn resolved_segments(tree: &[Node], boxes: &[LayoutBox]) -> Vec<(BorderSegment, WidgetId)> {
    let mut segments = Vec::new();
    for slot in grid_line_roots(tree, root_slot(tree)) {
        let node = &tree[slot.index()];
        let style = node.style();
        let layout_style = node.layout_style();
        let color = grid_lines::effective_color(style.grid_line_color, style.opacity);
        if layout_style.grid_line_width == 0 || color.a == 0 {
            continue;
        }
        let cells: Vec<&LayoutBox> = ordered_children(tree, &node.children)
            .filter(|&child| tree[child.index()].state.visible)
            .map(|child| &boxes[child.index()])
            .collect();
        for segment in grid_lines::resolve(
            &boxes[slot.index()],
            &layout_style,
            &cells,
            layout_style.grid_line_width,
            color,
        ) {
            segments.push((segment, node.id));
        }
    }
    segments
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

pub(super) fn common_prefix(left: &[WidgetId], right: &[WidgetId]) -> usize {
    left.iter()
        .zip(right)
        .take_while(|(left, right)| left == right)
        .count()
}

pub(super) fn ancestor_grid_lines(tree: &[Node], slot: Slot) -> bool {
    let mut ancestor = tree[slot.index()].parent;
    let mut grid_lines = false;
    while let Some(current) = ancestor {
        let node = &tree[current.index()];
        grid_lines = grid_lines || node.border_mode == BorderMode::GridLines;
        ancestor = node.parent;
    }
    grid_lines
}
