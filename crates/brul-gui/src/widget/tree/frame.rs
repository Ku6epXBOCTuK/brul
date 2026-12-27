use super::arena::{HitScratch, LineScratch};
use super::grid_lines;
use super::*;
use crate::canvas::CanvasPainter;
use crate::layout::{self, LayoutBox, Size};
use crate::rect::ClipRect;
use crate::widget::snapshot::{ClipNode, LineBucket, LineSliceMeta};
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
    pub(super) lines: &'a mut LineScratch,
}

struct BuildCtx<'a> {
    arena: &'a Arena,
    boxes: &'a [LayoutBox],
    sources: SceneSources<'a>,
    scene: &'a mut Scene,
    slots: Vec<Slot>,
    child_clips: Vec<ClipRange>,
    regular: usize,
    lines: &'a mut LineScratch,
}

pub(super) fn build_scene(
    arena: &Arena,
    root: Slot,
    geometry: &Geometry,
    sources: SceneSources<'_>,
    buckets: &mut Vec<Vec<SceneItem>>,
    lines: &mut LineScratch,
) -> Scene {
    let root_box = &geometry.boxes[root.index()];
    let mut scene = Scene {
        size: Size {
            width: root_box.width,
            height: root_box.height,
        },
        items: Vec::new(),
        index: HashMap::new(),
        segments: HashMap::new(),
        line_buckets: Vec::new(),
        clips: Vec::new(),
        clip_nodes: Vec::new(),
        clip_node_index: HashMap::new(),
        regular_count: 0,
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
        lines,
    };
    build_widget(&mut ctx, root, ClipRange::default(), None, false);
    let regular = ctx.regular;
    assemble_lines(&mut ctx, root, regular, buckets);
    compile_clips(&mut scene);
    scene.reindex();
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
    let count = parent_range.count + 1;
    let offset = ctx.scene.clips.len() as u32;
    ctx.scene.clips.resize(
        offset as usize + count as usize,
        ClipRect::new(0, 0, 0, 0, 0),
    );
    let range = ClipRange { offset, count };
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
        .saturating_sub(layout::inset_x(layout_style));
    let height = layout_box
        .height
        .saturating_sub(layout::inset_y(layout_style));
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
        .saturating_sub(layout::inset_x(layout_style));
    let content_height = layout_box
        .height
        .saturating_sub(layout::inset_y(layout_style));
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

fn line_slices(ctx: &mut BuildCtx<'_>, root: Slot) -> HashMap<WidgetId, LineSliceMeta> {
    let arena = ctx.arena;
    let regular = ctx.regular;
    let position: HashMap<WidgetId, usize> = ctx
        .slots
        .iter()
        .enumerate()
        .map(|(at, &slot)| (arena.hot(slot).id, at))
        .collect();
    let mut slices = HashMap::new();
    grid_line_roots(arena, root, &mut ctx.lines.roots);
    'roots: for &slot in &ctx.lines.roots {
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
    let regular = scene.regular_count;
    scene.items.retain(|item| item.segment.is_none());
    for at in (0..=regular).rev() {
        if !buckets[at].is_empty() {
            let pos = (at + 1).min(scene.items.len());
            scene.items.splice(pos..pos, buckets[at].drain(..));
        }
    }
    scene.reindex();
    scene.line_buckets.clear();
    scene
        .line_buckets
        .resize_with(regular + 1, LineBucket::default);
    for (at, item) in scene.items.iter().enumerate() {
        if item.is_segment() {
            let bucket = scene
                .line_slices
                .get(&item.owner)
                .map_or(0, |slice| slice.after.min(regular));
            let entry = &mut scene.line_buckets[bucket];
            if entry.count == 0 {
                entry.start = at;
            }
            entry.count += 1;
        }
    }
}

fn assemble_lines(
    ctx: &mut BuildCtx<'_>,
    root: Slot,
    regular: usize,
    buckets: &mut Vec<Vec<SceneItem>>,
) {
    let slices = line_slices(ctx, root);
    prepare_buckets(buckets, regular);
    push_resolved_segments(ctx.arena, ctx.boxes, &slices, ctx.lines, buckets, None);
    let scene = &mut ctx.scene;
    scene.regular_count = regular;
    scene.line_slices = slices;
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
        lines,
    } = scratch;
    topmost_slots(arena, changed, slots, topmost);
    for &slot in topmost.iter() {
        if !patch_geometry_subtree(scene, arena, boxes, sources, slot) {
            return false;
        }
    }
    compile_clips(scene);
    refresh_lines(scene, arena, boxes, buckets, lines, None);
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
    lines: &mut LineScratch,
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
    refresh_lines(scene, arena, boxes, buckets, lines, Some(changed));
    true
}

fn compile_clips(scene: &mut Scene) {
    for index in 0..scene.clip_nodes.len() {
        let node = scene.clip_nodes[index];
        let range = node.range;
        if let Some(parent) = node.parent {
            let parent_range = scene.clip_nodes[parent].range;
            let start = parent_range.offset as usize;
            scene.clips.copy_within(
                start..start + parent_range.count as usize,
                range.offset as usize,
            );
        }
        scene.clips[(range.offset + range.count - 1) as usize] = node.rect;
    }
}

fn refresh_lines(
    scene: &mut Scene,
    arena: &Arena,
    boxes: &[LayoutBox],
    buckets: &mut Vec<Vec<SceneItem>>,
    lines: &mut LineScratch,
    changed: Option<&HashSet<WidgetId>>,
) {
    if scene.line_slices.is_empty() {
        return;
    }
    let regular = scene.regular_count;
    prepare_buckets(buckets, regular);
    let slices = std::mem::take(&mut scene.line_slices);
    push_resolved_segments(arena, boxes, &slices, lines, buckets, changed);
    let same_shape = scene.line_buckets.len() == buckets.len()
        && scene
            .line_buckets
            .iter()
            .zip(buckets.iter())
            .all(|(old, new)| old.count == new.len());
    if same_shape {
        for (old, new) in scene.line_buckets.iter().zip(buckets.iter_mut()) {
            if old.count > 0 {
                scene.items[old.start..old.start + old.count].clone_from_slice(new);
            }
        }
    } else {
        rebuild_items(scene, buckets);
    }
    scene.line_slices = slices;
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

fn grid_line_roots(arena: &Arena, root: Slot, out: &mut Vec<Slot>) {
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
    out.clear();
    walk(arena, root, out);
}

fn push_resolved_segments(
    arena: &Arena,
    boxes: &[LayoutBox],
    slices: &HashMap<WidgetId, LineSliceMeta>,
    lines: &mut LineScratch,
    buckets: &mut [Vec<SceneItem>],
    changed: Option<&HashSet<WidgetId>>,
) {
    let regular = buckets.len().saturating_sub(1);
    grid_line_roots(arena, root_slot(arena), &mut lines.roots);
    for &slot in &lines.roots {
        let id = arena.hot(slot).id;
        if changed.is_some_and(|changed| !changed.contains(&id)) {
            continue;
        }
        let style = arena.style(slot);
        let layout_style = arena.layout_style(slot);
        let color = grid_lines::effective_color(style.grid_line_color, style.opacity);
        if layout_style.grid_line_width == 0 || color.a == 0 {
            continue;
        }
        lines.cells.clear();
        lines.cells.extend(
            arena
                .scene_children(slot)
                .filter(|&child| arena.hot(child).state.visible),
        );
        grid_lines::resolve(
            &boxes[slot.index()],
            boxes,
            &lines.cells,
            layout_style,
            layout_style.grid_line_width,
            color,
            &mut lines.grid,
        );
        if let Some(&slice) = slices.get(&id) {
            let bucket = &mut buckets[slice.after.min(regular)];
            for segment in lines.grid.resolved.drain(..) {
                bucket.push(segment_item(segment, id, slice));
            }
        }
    }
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
