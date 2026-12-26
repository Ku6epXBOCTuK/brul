use super::arena::HitScratch;
use super::grid_lines;
use super::*;
use crate::canvas::CanvasPainter;
use crate::layout::{self, LayoutBox, Size};
use crate::rect::ClipRect;
use crate::widget::snapshot::{ClipNode, LineSliceMeta};
use crate::{Border, BorderSegment, ClipRange, Scene, SceneItem};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub(super) struct SceneSources<'a> {
    pub(super) texts: &'a HashMap<WidgetId, TextVariants>,
    pub(super) painters: &'a HashMap<WidgetId, Rc<dyn CanvasPainter>>,
}

pub(super) struct PatchScratch<'a> {
    pub(super) buckets: &'a mut Vec<Vec<SceneItem>>,
    pub(super) slots: &'a mut HashSet<Slot>,
    pub(super) topmost: &'a mut Vec<Slot>,
}

struct BuildCtx<'a> {
    arena: &'a Arena,
    boxes: &'a [LayoutBox],
    sources: SceneSources<'a>,
    scene: &'a mut Scene,
    slots: Vec<Slot>,
    child_clips: Vec<ClipRange>,
    regular: usize,
}

pub(super) fn build_scene(
    arena: &Arena,
    root: Slot,
    geometry: &Geometry,
    sources: SceneSources<'_>,
    buckets: &mut Vec<Vec<SceneItem>>,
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
        arena,
        boxes: &geometry.boxes,
        sources,
        scene: &mut scene,
        slots: Vec::new(),
        child_clips: Vec::new(),
        regular: 0,
    };
    build_widget(&mut ctx, root, ClipRange::default(), None, false);
    let regular = ctx.regular;
    assemble_lines(&mut ctx, root, regular, buckets);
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
    let cold = ctx.arena.cold(slot);
    if !ctx.arena.hot(slot).state.visible {
        return;
    }
    if matches!(cold.data, Content::Structure) {
        for child in ctx.arena.scene_children(slot) {
            build_widget(ctx, child, clip, parent_clip, hide_border);
        }
        return;
    }

    let layout_box = &ctx.boxes[slot.index()];
    let style = ctx.arena.style(slot);
    let child_hide_border = hide_border || cold.border_mode == BorderMode::GridLines;
    let canvas = canvas_clip(ctx.arena, slot, layout_box)
        .map(|rect| push_clip_node(ctx, ctx.arena.hot(slot).id, parent_clip, rect, true));
    let at = ctx.scene.items.len();
    ctx.scene.index.insert(ctx.arena.hot(slot).id, at);
    ctx.scene.items.push(scene_item(
        ctx.arena,
        slot,
        layout_box,
        ctx.sources,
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
        let range = push_clip_node(ctx, ctx.arena.hot(slot).id, parent_clip, rect, false);
        (range, Some(ctx.scene.clip_nodes.len() - 1))
    } else {
        (clip, parent_clip)
    };
    ctx.slots.push(slot);
    ctx.child_clips.push(child_clip);
    ctx.regular += 1;
    for child in ctx.arena.scene_children(slot) {
        build_widget(ctx, child, child_clip, child_parent, child_hide_border);
    }
}

fn canvas_clip(arena: &Arena, slot: Slot, layout_box: &LayoutBox) -> Option<ClipRect> {
    let cold = arena.cold(slot);
    let layout_style = arena.layout_style(slot);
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
    (matches!(cold.data, Content::Canvas(_)) && width > 0 && height > 0)
        .then(|| ClipRect::new(x, y, width, height, 0))
}

fn scene_item(
    arena: &Arena,
    slot: Slot,
    layout_box: &LayoutBox,
    sources: SceneSources<'_>,
    clips: (ClipRange, Option<ClipRange>),
    hide_border: bool,
    segment: Option<BorderSegment>,
) -> SceneItem {
    let (clip, canvas_clip) = clips;
    let hot = arena.hot(slot);
    let cold = arena.cold(slot);
    let layout_style = arena.layout_style(slot);
    let style = arena.style(slot);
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
    let content = match &cold.data {
        Content::View | Content::Structure => SnapshotContent::View,
        Content::Text { .. } => SnapshotContent::Text {
            layout: sources
                .texts
                .get(&hot.id)
                .map(|variants| variants.resolve(hot.state)),
        },
        Content::Image(image) => SnapshotContent::Image {
            image: image.clone(),
        },
        Content::Canvas(_) => SnapshotContent::Canvas {
            painter: sources.painters.get(&hot.id).cloned(),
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
        id: hot.id,
        owner: hot.id,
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
        state: hot.state,
        style,
        content,
        effect: cold.effect.clone(),
        clip,
        canvas_clip,
        segment,
    }
}

fn line_slices(ctx: &BuildCtx<'_>, root: Slot) -> HashMap<WidgetId, LineSliceMeta> {
    let arena = ctx.arena;
    let regular = ctx.regular;
    let position: HashMap<WidgetId, usize> = ctx
        .slots
        .iter()
        .enumerate()
        .map(|(at, &slot)| (arena.hot(slot).id, at))
        .collect();
    let mut slices = HashMap::new();
    'roots: for slot in grid_line_roots(arena, root) {
        let mut ancestor = Some(slot);
        let owner_node = loop {
            let Some(current) = ancestor else {
                continue 'roots;
            };
            if let Some(&at) = position.get(&arena.hot(current).id) {
                break at;
            }
            ancestor = arena.parent(current);
        };
        let after = ctx
            .slots
            .iter()
            .enumerate()
            .skip(owner_node + 1)
            .filter(|&(_, &candidate)| {
                arena.hot(candidate).z_order == ZOrder::Flow
                    && is_descendant(arena, slot, candidate)
            })
            .map(|(at, _)| at)
            .max()
            .unwrap_or(owner_node);
        slices.insert(
            arena.hot(slot).id,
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

fn rebuild_items(scene: &mut Scene, buckets: &mut [Vec<SceneItem>]) {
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

fn assemble_lines(
    ctx: &mut BuildCtx<'_>,
    root: Slot,
    regular: usize,
    buckets: &mut Vec<Vec<SceneItem>>,
) {
    let slices = line_slices(ctx, root);
    let scene = &mut ctx.scene;
    scene.line_slices = slices.clone();
    prepare_buckets(buckets, regular);
    for (segment, owner) in resolved_segments(ctx.arena, ctx.boxes) {
        if let Some(&slice) = slices.get(&owner) {
            buckets[slice.after.min(regular)].push(segment_item(segment, owner, slice));
        }
    }
    rebuild_items(scene, buckets);
}

fn prepare_buckets(buckets: &mut Vec<Vec<SceneItem>>, regular: usize) {
    buckets.resize_with(regular + 1, Vec::new);
    for bucket in buckets.iter_mut() {
        bucket.clear();
    }
}

pub(super) fn patch_geometry(
    scene: &mut Scene,
    arena: &Arena,
    boxes: &[LayoutBox],
    sources: SceneSources<'_>,
    changed: &HashSet<WidgetId>,
    scratch: PatchScratch<'_>,
) -> bool {
    let PatchScratch {
        buckets,
        slots,
        topmost,
    } = scratch;
    topmost_slots(arena, changed, slots, topmost);
    for &slot in topmost.iter() {
        if !patch_geometry_subtree(scene, arena, boxes, sources, slot) {
            return false;
        }
    }
    compile_clips(scene);
    refresh_lines(scene, arena, boxes, buckets);
    true
}

fn patch_geometry_subtree(
    scene: &mut Scene,
    arena: &Arena,
    boxes: &[LayoutBox],
    sources: SceneSources<'_>,
    slot: Slot,
) -> bool {
    let cold = arena.cold(slot);
    if !arena.hot(slot).state.visible {
        return true;
    }
    let style = arena.style(slot);
    if !matches!(cold.data, Content::Structure) {
        let id = arena.hot(slot).id;
        let Some(&at) = scene.index.get(&id) else {
            return false;
        };
        let hide_border = ancestor_grid_lines(arena, slot);
        let clips = (scene.items[at].clip, scene.items[at].canvas_clip);
        scene.items[at] = scene_item(
            arena,
            slot,
            &boxes[slot.index()],
            sources,
            clips,
            hide_border,
            None,
        );
        if let Some(rect) = canvas_clip(arena, slot, &boxes[slot.index()]) {
            let Some(&index) = scene.clip_node_index.get(&(id, true)) else {
                return false;
            };
            scene.clip_nodes[index].rect = rect;
        }
        if style.clip
            && let Some(&index) = scene.clip_node_index.get(&(id, false))
        {
            let box_ = &boxes[slot.index()];
            scene.clip_nodes[index].rect =
                ClipRect::new(box_.x, box_.y, box_.width, box_.height, style.border_radius);
        }
    }
    for child in arena.scene_children(slot) {
        if !patch_geometry_subtree(scene, arena, boxes, sources, child) {
            return false;
        }
    }
    true
}

pub(super) fn patch_visual(
    scene: &mut Scene,
    arena: &Arena,
    boxes: &[LayoutBox],
    sources: SceneSources<'_>,
    changed: &HashSet<WidgetId>,
    buckets: &mut Vec<Vec<SceneItem>>,
) -> bool {
    for &id in changed {
        let Some(slot) = arena.slot(id) else {
            return false;
        };
        let Some(&at) = scene.index.get(&id) else {
            continue;
        };
        if !arena.hot(slot).state.visible {
            return false;
        }
        let clips = (scene.items[at].clip, scene.items[at].canvas_clip);
        scene.items[at] = scene_item(
            arena,
            slot,
            &boxes[slot.index()],
            sources,
            clips,
            ancestor_grid_lines(arena, slot),
            None,
        );
    }
    refresh_lines(scene, arena, boxes, buckets);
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

fn refresh_lines(
    scene: &mut Scene,
    arena: &Arena,
    boxes: &[LayoutBox],
    buckets: &mut Vec<Vec<SceneItem>>,
) {
    if scene.line_slices.is_empty() {
        return;
    }
    let slices = scene.line_slices.clone();
    let regular = scene
        .items
        .iter()
        .filter(|item| item.segment.is_none())
        .count();
    prepare_buckets(buckets, regular);
    for (segment, owner) in resolved_segments(arena, boxes) {
        if let Some(&slice) = slices.get(&owner) {
            buckets[slice.after.min(regular)].push(segment_item(segment, owner, slice));
        }
    }
    rebuild_items(scene, buckets);
}

pub(super) fn topmost_slots(
    arena: &Arena,
    ids: &HashSet<WidgetId>,
    slots: &mut HashSet<Slot>,
    out: &mut Vec<Slot>,
) {
    slots.clear();
    out.clear();
    slots.extend(ids.iter().filter_map(|id| arena.slot(*id)));
    out.extend(slots.iter().copied().filter(|&slot| {
        let mut parent = arena.parent(slot);
        while let Some(current) = parent {
            if slots.contains(&current) {
                return false;
            }
            parent = arena.parent(current);
        }
        true
    }));
}

fn is_descendant(arena: &Arena, ancestor: Slot, mut slot: Slot) -> bool {
    while let Some(parent) = arena.parent(slot) {
        if parent == ancestor {
            return true;
        }
        slot = parent;
    }
    false
}

fn root_slot(arena: &Arena) -> Slot {
    arena
        .indices()
        .find(|&slot| arena.parent(slot).is_none())
        .unwrap_or_else(|| Slot::new(0))
}

fn grid_line_roots(arena: &Arena, root: Slot) -> Vec<Slot> {
    fn walk(arena: &Arena, slot: Slot, out: &mut Vec<Slot>) {
        if !arena.hot(slot).state.visible {
            return;
        }
        if arena.cold(slot).border_mode == BorderMode::GridLines {
            out.push(slot);
        }
        for &child in arena.layout_children(slot) {
            walk(arena, child, out);
        }
    }
    let mut roots = Vec::new();
    walk(arena, root, &mut roots);
    roots
}

fn resolved_segments(arena: &Arena, boxes: &[LayoutBox]) -> Vec<(BorderSegment, WidgetId)> {
    let mut segments = Vec::new();
    for slot in grid_line_roots(arena, root_slot(arena)) {
        let id = arena.hot(slot).id;
        let style = arena.style(slot);
        let layout_style = arena.layout_style(slot);
        let color = grid_lines::effective_color(style.grid_line_color, style.opacity);
        if layout_style.grid_line_width == 0 || color.a == 0 {
            continue;
        }
        let cells: Vec<&LayoutBox> = arena
            .scene_children(slot)
            .filter(|&child| arena.hot(child).state.visible)
            .map(|child| &boxes[child.index()])
            .collect();
        for segment in grid_lines::resolve(
            &boxes[slot.index()],
            &layout_style,
            &cells,
            layout_style.grid_line_width,
            color,
        ) {
            segments.push((segment, id));
        }
    }
    segments
}

pub(super) fn collect_hit(
    arena: &Arena,
    slot: Slot,
    boxes: &[LayoutBox],
    scratch: &mut HitScratch,
    x: i32,
    y: i32,
) -> bool {
    let hot = arena.hot(slot);
    let cold = arena.cold(slot);
    let structure = matches!(cold.data, Content::Structure);
    if hot.z_order == ZOrder::Backdrop
        || !hot.state.visible
        || matches!(cold.data, Content::PlatformView(_))
        || (!structure && !contains(&boxes[slot.index()], x, y))
        || !scratch.clips.iter().all(|clip| clip.contains(x, y))
    {
        return false;
    }

    let style = arena.style(slot);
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
    for child in arena.hit_children(slot) {
        if collect_hit(arena, child, boxes, scratch, x, y) {
            hit = true;
            break;
        }
    }

    if clip.is_some() {
        scratch.clips.pop();
    }
    if hit {
        return true;
    }
    if hot.z_order != ZOrder::Flow || structure {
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

pub(super) fn ancestor_grid_lines(arena: &Arena, slot: Slot) -> bool {
    let mut ancestor = arena.parent(slot);
    let mut grid_lines = false;
    while let Some(current) = ancestor {
        grid_lines = grid_lines || arena.cold(current).border_mode == BorderMode::GridLines;
        ancestor = arena.parent(current);
    }
    grid_lines
}
