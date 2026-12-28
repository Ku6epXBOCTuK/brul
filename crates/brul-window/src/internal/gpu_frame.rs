use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use std::ops::Range;
use std::rc::Rc;

use brul_frame::PixelFilter;
use brul_gpu::{
    CLIP_INSTANCE_SIZE, ClipInstance, INSTANCE_SIZE, ShapeInstance, TEXTURE_INSTANCE_SIZE,
    TextureBatches, TextureInstance,
};
use brul_gui::{
    ClipRange, Dirty, DrawCommand, Scene, TextEngine, Texture, TextureSnapshot, WidgetId,
};
use bytemuck::{Pod, Zeroable, cast_slice};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Buffer {
    Clip,
    Instance,
    Quad,
    ShapeIndex,
    QuadIndex,
}

impl Buffer {
    pub(crate) const ALL: [Self; 5] = [
        Self::Clip,
        Self::Instance,
        Self::Quad,
        Self::ShapeIndex,
        Self::QuadIndex,
    ];

    fn size(self) -> usize {
        match self {
            Self::Clip => CLIP_INSTANCE_SIZE as usize,
            Self::Instance => INSTANCE_SIZE as usize,
            Self::Quad => TEXTURE_INSTANCE_SIZE as usize,
            Self::ShapeIndex | Self::QuadIndex => size_of::<u32>(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Upload {
    pub buffer: Buffer,
    pub offset: usize,
    pub len: usize,
}

#[derive(Clone, Copy)]
enum BlockState {
    Free { next: Option<u32> },
    Used { len: u32 },
}

#[derive(Clone, Copy)]
struct Block {
    start: u32,
    cap: u32,
    state: BlockState,
}

struct InstanceArena<T: Pod + Zeroable> {
    instances: Vec<T>,
    blocks: Vec<Block>,
    free: Option<u32>,
    _marker: PhantomData<T>,
}

impl<T: Pod + Zeroable> Default for InstanceArena<T> {
    fn default() -> Self {
        Self {
            instances: Vec::new(),
            blocks: Vec::new(),
            free: None,
            _marker: PhantomData,
        }
    }
}

impl<T: Pod + Zeroable> InstanceArena<T> {
    fn active(&self, block: u32) -> Range<u32> {
        let block = self.blocks[block as usize];
        let BlockState::Used { len } = block.state else {
            return 0..0;
        };
        block.start..block.start + len
    }

    fn range(&self, block: Option<u32>) -> Range<u32> {
        block.map_or(0..0, |block| self.active(block))
    }

    fn get(&self, range: Range<u32>) -> &[T] {
        &self.instances[range.start as usize..range.end as usize]
    }

    fn write(&mut self, range: Range<u32>, values: &[T]) {
        self.instances[range.start as usize..range.end as usize].copy_from_slice(values);
    }

    fn bytes(&self) -> &[u8] {
        cast_slice(&self.instances)
    }

    fn len(&self) -> usize {
        self.instances.len()
    }

    fn release(&mut self, block: &mut Option<u32>) {
        if let Some(index) = block.take() {
            self.blocks[index as usize].state = BlockState::Free { next: self.free };
            self.free = Some(index);
        }
    }

    fn reserve(&mut self, needed: u32) -> u32 {
        if let Some(index) = self.take_free(needed) {
            self.blocks[index as usize].state = BlockState::Used { len: 0 };
            return index;
        }
        let start = self.instances.len() as u32;
        self.instances
            .resize(start as usize + needed as usize, T::zeroed());
        let index = self.blocks.len() as u32;
        self.blocks.push(Block {
            start,
            cap: needed,
            state: BlockState::Used { len: 0 },
        });
        index
    }

    fn take_free(&mut self, needed: u32) -> Option<u32> {
        let mut previous = None;
        let mut cursor = self.free;
        while let Some(index) = cursor {
            let Block { cap, state, .. } = self.blocks[index as usize];
            let BlockState::Free { next: after } = state else {
                break;
            };
            if cap >= needed {
                match previous {
                    Some(prev) => {
                        self.blocks[prev as usize].state = BlockState::Free { next: after };
                    }
                    None => self.free = after,
                }
                return Some(index);
            }
            previous = Some(index);
            cursor = after;
        }
        None
    }

    fn allocate(&mut self, block: &mut Option<u32>, needed: u32) -> Range<u32> {
        let mut hint = needed;
        if let Some(index) = *block {
            let current = self.blocks[index as usize];
            if needed <= current.cap {
                self.blocks[index as usize].state = BlockState::Used { len: needed };
                return current.start..current.start + needed;
            }
            hint = needed.max(current.cap.saturating_mul(2));
            self.release(block);
        }
        let index = self.reserve(hint);
        *block = Some(index);
        self.blocks[index as usize].state = BlockState::Used { len: needed };
        let start = self.blocks[index as usize].start;
        start..start + needed
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct NodeKey {
    id: WidgetId,
    segment: u32,
}

#[derive(Clone)]
pub(crate) struct ImageRange {
    pub(crate) start: u32,
    pub(crate) count: u32,
    pub(crate) texture: Rc<Texture>,
    pub(crate) snapshot: Rc<TextureSnapshot>,
    pub(crate) filter: PixelFilter,
}

#[derive(Clone)]
struct ImageSegment {
    range: Range<u32>,
    texture: Rc<Texture>,
    snapshot: Rc<TextureSnapshot>,
    filter: PixelFilter,
}

#[derive(Clone)]
pub(crate) enum DrawSegment {
    Shape { start: u32, count: u32 },
    Glyph { start: u32, count: u32 },
    Image(ImageRange),
}

#[derive(Default)]
struct NodeSlot {
    shape: Option<u32>,
    quad: Option<u32>,
    glyphs: u32,
    images: Vec<ImageSegment>,
}

#[derive(Default)]
pub(crate) struct FrameCache {
    clip: Vec<u8>,
    shape: InstanceArena<ShapeInstance>,
    quad: InstanceArena<TextureInstance>,
    nodes: HashMap<NodeKey, NodeSlot>,
    shape_index: Vec<u32>,
    quad_index: Vec<u32>,
    prev_shape_index: Vec<u32>,
    prev_quad_index: Vec<u32>,
    draw_segments: Vec<DrawSegment>,
    uploads: Vec<Upload>,
    commands: Vec<DrawCommand>,
    positions: Vec<usize>,
    clip_ranges: Vec<ClipRange>,
    scratch_shapes: Vec<ShapeInstance>,
    scratch_textures: TextureBatches,
    scratch_clips: Vec<ClipInstance>,
    scratch_images: Vec<ImageSegment>,
    scene_len: usize,
    segment_total: usize,
}

impl FrameCache {
    pub(crate) fn buffer(&self, index: Buffer) -> &[u8] {
        match index {
            Buffer::Clip => &self.clip,
            Buffer::Instance => self.shape.bytes(),
            Buffer::Quad => self.quad.bytes(),
            Buffer::ShapeIndex => cast_slice(&self.shape_index),
            Buffer::QuadIndex => cast_slice(&self.quad_index),
        }
    }

    pub(crate) fn length(&self, index: Buffer) -> usize {
        match index {
            Buffer::Clip => self.clip.len(),
            Buffer::Instance => self.shape.len() * INSTANCE_SIZE as usize,
            Buffer::Quad => self.quad.len() * TEXTURE_INSTANCE_SIZE as usize,
            Buffer::ShapeIndex => self.shape_index.len() * Buffer::ShapeIndex.size(),
            Buffer::QuadIndex => self.quad_index.len() * Buffer::QuadIndex.size(),
        }
    }

    pub(crate) fn uploads(&self) -> &[Upload] {
        &self.uploads
    }

    pub(crate) fn draw_segments(&self) -> &[DrawSegment] {
        &self.draw_segments
    }

    pub(crate) fn update(
        &mut self,
        scene: &Scene,
        engine: &mut TextEngine,
        dirty: &Dirty,
        scale: f32,
    ) -> &[Upload] {
        self.uploads.clear();
        self.clip_ranges.clear();
        let full = dirty.is_full()
            || scene.items.len() != self.scene_len
            || scene.segment_total() != self.segment_total;
        if full {
            self.reconcile(scene);
        }
        brul_gui::draw_commands(
            scene,
            dirty,
            engine,
            scale,
            &mut self.positions,
            &mut self.commands,
        );
        self.ensure_clip_capacity(scene);
        let mut indices_changed = full;
        {
            let mut patch = Patch {
                nodes: &mut self.nodes,
                shape: &mut self.shape,
                quad: &mut self.quad,
                uploads: &mut self.uploads,
                clip_ranges: &mut self.clip_ranges,
                shapes: &mut self.scratch_shapes,
                textures: &mut self.scratch_textures,
                images: &mut self.scratch_images,
            };
            let mut at = 0;
            while at < self.commands.len() {
                let item = self.commands[at].item();
                let end = at
                    + 1
                    + self.commands[at + 1..]
                        .iter()
                        .take_while(|command| command.item() == item)
                        .count();
                patch.clip_ranges.extend(
                    self.commands[at..end]
                        .iter()
                        .map(|command| command.clip())
                        .filter(|clip| clip.count > 0),
                );
                let key = node_key(scene, item);
                indices_changed |= patch.patch_node(engine, key, &self.commands[at..end]);
                at = end;
            }
        }
        self.patch_clips(scene);
        if indices_changed {
            self.rebuild_indices(scene);
        }
        self.scene_len = scene.items.len();
        self.segment_total = scene.segment_total();
        &self.uploads
    }

    fn reconcile(&mut self, scene: &Scene) {
        let mut active = HashSet::with_capacity(scene.items.len());
        for at in 0..scene.items.len() {
            active.insert(node_key(scene, at));
        }
        let shape = &mut self.shape;
        let quad = &mut self.quad;
        self.nodes.retain(|key, slot| {
            if active.contains(key) {
                true
            } else {
                shape.release(&mut slot.shape);
                quad.release(&mut slot.quad);
                false
            }
        });
    }

    fn ensure_clip_capacity(&mut self, scene: &Scene) {
        let len = scene.all_clip_rects().len() * CLIP_INSTANCE_SIZE as usize;
        if len > self.clip.len() {
            self.clip.resize(len, 0);
            self.uploads.push(Upload {
                buffer: Buffer::Clip,
                offset: 0,
                len,
            });
        }
    }
}

fn node_key(scene: &Scene, at: usize) -> NodeKey {
    let item = &scene.items[at];
    if let Some(ordinal) = scene.segment_ordinal(at) {
        NodeKey {
            id: item.owner,
            segment: ordinal as u32 + 1,
        }
    } else {
        NodeKey {
            id: item.id,
            segment: 0,
        }
    }
}

struct Patch<'a> {
    nodes: &'a mut HashMap<NodeKey, NodeSlot>,
    shape: &'a mut InstanceArena<ShapeInstance>,
    quad: &'a mut InstanceArena<TextureInstance>,
    uploads: &'a mut Vec<Upload>,
    clip_ranges: &'a mut Vec<ClipRange>,
    shapes: &'a mut Vec<ShapeInstance>,
    textures: &'a mut TextureBatches,
    images: &'a mut Vec<ImageSegment>,
}

impl Patch<'_> {
    fn patch_node(
        &mut self,
        engine: &mut TextEngine,
        key: NodeKey,
        commands: &[DrawCommand],
    ) -> bool {
        let slot = self.nodes.entry(key).or_default();
        let old_shape = self.shape.range(slot.shape);
        let old_quad = self.quad.range(slot.quad);
        let old_glyphs = slot.glyphs;
        brul_gpu::shape_instances(commands, self.shapes);
        brul_gpu::decoration_instances(commands, self.shapes);
        let shape_range = self
            .shape
            .allocate(&mut slot.shape, self.shapes.len() as u32);
        if self.shape.get(shape_range.clone()) != self.shapes.as_slice() {
            self.shape.write(shape_range.clone(), self.shapes);
            push_range(self.uploads, Buffer::Instance, shape_range.clone());
        }
        brul_gpu::texture_instances(commands, engine.atlas(), self.textures);
        let len = self.textures.glyphs.len()
            + self
                .textures
                .images
                .iter()
                .map(|batch| batch.instances.len())
                .sum::<usize>();
        let quad_range = self.quad.allocate(&mut slot.quad, len as u32);
        slot.glyphs = self.textures.glyphs.len() as u32;
        let glyph_end = quad_range.start + slot.glyphs;
        if self.quad.get(quad_range.start..glyph_end) != self.textures.glyphs.as_slice() {
            self.quad
                .write(quad_range.start..glyph_end, &self.textures.glyphs);
            push_range(self.uploads, Buffer::Quad, quad_range.start..glyph_end);
        }
        let previous_images = std::mem::replace(&mut slot.images, std::mem::take(self.images));
        slot.images.clear();
        let mut at = glyph_end;
        for batch in &self.textures.images {
            let end = at + batch.instances.len() as u32;
            if self.quad.get(at..end) != batch.instances.as_slice() {
                self.quad.write(at..end, &batch.instances);
                push_range(self.uploads, Buffer::Quad, at..end);
            }
            slot.images.push(ImageSegment {
                range: at..end,
                texture: Rc::clone(&batch.texture),
                snapshot: Rc::clone(&batch.snapshot),
                filter: batch.filter,
            });
            at = end;
        }
        *self.images = previous_images;
        let images_changed = slot.images.len() != self.images.len()
            || slot.images.iter().zip(&*self.images).any(|(new, old)| {
                new.range != old.range
                    || new.filter != old.filter
                    || !Rc::ptr_eq(&new.snapshot, &old.snapshot)
            });
        old_shape != shape_range
            || old_quad != quad_range
            || old_glyphs != slot.glyphs
            || images_changed
    }
}

fn push_range(uploads: &mut Vec<Upload>, buffer: Buffer, range: Range<u32>) {
    let offset = range.start as usize * buffer.size();
    let len = (range.end - range.start) as usize * buffer.size();
    if len > 0 {
        uploads.push(Upload {
            buffer,
            offset,
            len,
        });
    }
}

impl FrameCache {
    fn patch_clips(&mut self, scene: &Scene) {
        self.clip_ranges
            .sort_by_key(|clip| (clip.offset, clip.count));
        self.clip_ranges.dedup();
        let mut covered = 0..0;
        for clip in &self.clip_ranges {
            let start = clip.offset as usize * CLIP_INSTANCE_SIZE as usize;
            let end = start + clip.count as usize * CLIP_INSTANCE_SIZE as usize;
            if end > self.clip.len() || (start >= covered.start && end <= covered.end) {
                continue;
            }
            brul_gpu::clip_instances(scene.clip_rects(*clip), &mut self.scratch_clips);
            let bytes = cast_slice(&self.scratch_clips);
            if self.clip[start..end] != *bytes {
                self.clip[start..end].copy_from_slice(bytes);
                self.uploads.push(Upload {
                    buffer: Buffer::Clip,
                    offset: start,
                    len: end - start,
                });
            }
            covered = if covered.start <= end && start <= covered.end {
                covered.start.min(start)..covered.end.max(end)
            } else {
                start..end
            };
        }
    }

    fn rebuild_indices(&mut self, scene: &Scene) {
        std::mem::swap(&mut self.shape_index, &mut self.prev_shape_index);
        std::mem::swap(&mut self.quad_index, &mut self.prev_quad_index);
        self.shape_index.clear();
        self.quad_index.clear();
        self.draw_segments.clear();
        for at in 0..scene.items.len() {
            let Some(slot) = self.nodes.get(&node_key(scene, at)) else {
                continue;
            };
            let start = self.shape_index.len() as u32;
            self.shape_index.extend(self.shape.range(slot.shape));
            let count = self.shape_index.len() as u32 - start;
            if count > 0 {
                self.draw_segments.push(DrawSegment::Shape { start, count });
            }
            let base = self.quad.range(slot.quad).start;
            let start = self.quad_index.len() as u32;
            self.quad_index.extend(base..base + slot.glyphs);
            let count = slot.glyphs;
            if count > 0 {
                self.draw_segments.push(DrawSegment::Glyph { start, count });
            }
            for segment in &slot.images {
                let start = self.quad_index.len() as u32;
                let count = segment.range.end - segment.range.start;
                self.quad_index.extend(segment.range.clone());
                let image = ImageRange {
                    start,
                    count,
                    texture: Rc::clone(&segment.texture),
                    snapshot: Rc::clone(&segment.snapshot),
                    filter: segment.filter,
                };
                self.draw_segments.push(DrawSegment::Image(image));
            }
        }
        emit_index_upload(
            Buffer::ShapeIndex,
            &self.prev_shape_index,
            &self.shape_index,
            &mut self.uploads,
        );
        emit_index_upload(
            Buffer::QuadIndex,
            &self.prev_quad_index,
            &self.quad_index,
            &mut self.uploads,
        );
    }
}

fn emit_index_upload(buffer: Buffer, old: &[u32], new: &[u32], uploads: &mut Vec<Upload>) {
    let common = old.len().min(new.len());
    let first = (0..common).find(|&at| old[at] != new[at]).unwrap_or(common);
    let len = new.len().saturating_sub(first);
    if len > 0 {
        uploads.push(Upload {
            buffer,
            offset: first * buffer.size(),
            len: len * buffer.size(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brul_gui::{
        BorderColors, BorderMode, BorderWidths, CanvasPainter, CanvasSpec, Color, Dimension,
        LayoutStyle, PaintCommand, PaintCtx, PaintRect, Size, SnapshotContent, StyleSet,
        StyleState, Widget, WidgetId, WidgetStyle, WidgetStylePatch, WidgetTree, draw_commands,
    };

    struct ClipProbe;

    impl CanvasPainter for ClipProbe {
        fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
            let rect = ctx.rect();
            vec![PaintCommand::Rect(PaintRect {
                rect: [rect.x, rect.y, rect.width as i32, rect.height as i32],
                color: Color::rgb(255, 0, 0),
            })]
        }
    }

    fn fixed(width: u32, height: u32) -> LayoutStyle {
        LayoutStyle {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
            ..LayoutStyle::default()
        }
    }

    fn rebuilt(scene: &Scene, engine: &mut TextEngine, scale: f32) -> FrameCache {
        let mut cache = FrameCache::default();
        cache.update(scene, engine, &Dirty::all(), scale);
        cache
    }

    fn rendered(cache: &FrameCache) -> (Vec<ShapeInstance>, Vec<TextureInstance>, Vec<u8>) {
        let shapes = cache
            .shape_index
            .iter()
            .map(|&at| cache.shape.get(at..at + 1)[0])
            .collect();
        let quads = cache
            .quad_index
            .iter()
            .map(|&at| cache.quad.get(at..at + 1)[0])
            .collect();
        (shapes, quads, cache.clip.clone())
    }

    fn assert_same_rendered(left: &FrameCache, right: &FrameCache) {
        assert_eq!(rendered(left), rendered(right));
        let segments = |cache: &FrameCache| {
            cache
                .draw_segments()
                .iter()
                .map(|segment| match segment {
                    DrawSegment::Shape { start, count } => ("shape", *start, *count, None),
                    DrawSegment::Glyph { start, count } => ("glyph", *start, *count, None),
                    DrawSegment::Image(image) => (
                        "image",
                        image.start,
                        image.count,
                        Some(Rc::as_ptr(&image.texture)),
                    ),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(segments(left), segments(right));
    }

    #[test]
    fn instance_arena_reuses_free_blocks_without_cycles() {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut arena = InstanceArena::<ShapeInstance>::default();
            let mut first = None;
            let mut middle = None;
            let mut last = None;
            arena.allocate(&mut first, 2);
            arena.allocate(&mut middle, 4);
            arena.allocate(&mut last, 6);
            arena.release(&mut last);
            arena.release(&mut middle);
            arena.release(&mut first);
            let mut reused = None;
            arena.allocate(&mut reused, 4);
            arena.release(&mut reused);
            let mut oversized = None;
            arena.allocate(&mut oversized, 6);
            arena.release(&mut oversized);
            let _ = sender.send(arena.blocks.len());
        });
        let blocks = receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("allocation must not hang");
        assert!(blocks <= 4, "free blocks must be reused, got {blocks}");
    }

    fn slot_range(cache: &FrameCache, id: WidgetId, buffer: Buffer) -> Range<u32> {
        let slot = cache
            .nodes
            .get(&NodeKey { id, segment: 0 })
            .expect("node slot");
        match buffer {
            Buffer::Instance => cache.shape.range(slot.shape),
            Buffer::Quad => cache.quad.range(slot.quad),
            Buffer::Clip | Buffer::ShapeIndex | Buffer::QuadIndex => unreachable!(),
        }
    }

    fn segment_ranges(cache: &FrameCache, owner: WidgetId) -> Vec<Range<u32>> {
        let mut ranges: Vec<_> = cache
            .nodes
            .iter()
            .filter(|(key, _)| key.id == owner && key.segment > 0)
            .map(|(_, slot)| cache.shape.range(slot.shape))
            .filter(|range| !range.is_empty())
            .collect();
        ranges.sort_by_key(|range| range.start);
        ranges
    }

    fn scroll_tree() -> (WidgetTree, TextEngine, WidgetId, [WidgetId; 3]) {
        let list_id = WidgetId::new(10);
        let ids = [WidgetId::new(11), WidgetId::new(12), WidgetId::new(13)];
        let rows: Vec<Widget> = ids
            .iter()
            .enumerate()
            .map(|(at, &id)| {
                Widget::text(format!("row {at}"))
                    .with_id(id)
                    .with_layout(fixed(40, 20))
            })
            .collect();
        let list = Widget::column(rows)
            .with_id(list_id)
            .with_layout(fixed(40, 30))
            .with_styles(StyleSet::new(WidgetStyle {
                scroll: true,
                ..WidgetStyle::default()
            }));
        let mut tree = WidgetTree::new(list);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 30,
            },
            1.0,
        )
        .expect("layout");
        (tree, engine, list_id, ids)
    }

    #[test]
    fn scroll_and_text_preserve_both_geometry_and_visual_deltas() {
        let (mut tree, mut engine, list_id, ids) = scroll_tree();
        let initial = tree.snapshot().expect("snapshot").clone();
        let mut cache = rebuilt(&initial, &mut engine, 1.0);
        tree.take_dirty();

        assert!(tree.scroll_by(list_id, 10));
        assert!(tree.set_text(ids[0], "changed".into()));
        tree.reshape_text(&mut engine);
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        assert!(
            dirty.geometry().next().is_some() && dirty.visual().next().is_some(),
            "both passes must stay in the delta: {dirty:?}"
        );

        cache.update(&scene, &mut engine, &dirty, 1.0);
        let full = rebuilt(&scene, &mut engine, 1.0);
        assert_same_rendered(&cache, &full);
    }

    #[test]
    fn hover_on_grid_container_updates_line_segment_instances() {
        let frame = Color::rgb(84, 105, 140);
        let base = Color::rgb(120, 160, 200);
        let hover = Color::rgb(255, 200, 50);
        let cell = |id: u32| {
            Widget::text("x")
                .with_id(WidgetId::new(id))
                .with_layout(fixed(20, 20))
        };
        let root = Widget::row(vec![cell(1), cell(2)])
            .with_id(WidgetId::new(99))
            .with_border_mode(BorderMode::GridLines)
            .with_layout(LayoutStyle {
                display: brul_gui::Display::Grid,
                grid_template_columns: vec![brul_gui::TrackSize::Px(20.0); 2],
                grid_template_rows: vec![brul_gui::TrackSize::Px(20.0)],
                grid_line_width: 1,
                border_width: BorderWidths::all(1),
                ..fixed(40, 20)
            })
            .with_styles(
                StyleSet::new(WidgetStyle {
                    border: BorderColors::all(frame),
                    grid_line_color: base,
                    ..WidgetStyle::default()
                })
                .with(
                    StyleState::Hovered,
                    WidgetStylePatch {
                        grid_line_color: Some(hover),
                        ..WidgetStylePatch::default()
                    },
                ),
            );
        let mut tree = WidgetTree::new(root);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 20,
            },
            1.0,
        )
        .expect("layout");
        let initial = tree.snapshot().expect("snapshot").clone();
        let mut cache = rebuilt(&initial, &mut engine, 1.0);
        tree.take_dirty();
        let before = segment_ranges(&cache, WidgetId::new(99));
        assert!(!before.is_empty(), "grid segments must have ranges");
        let initial_bytes: Vec<_> = before
            .iter()
            .map(|range| {
                cache.buffer(Buffer::Instance)[range.start as usize * INSTANCE_SIZE as usize
                    ..range.end as usize * INSTANCE_SIZE as usize]
                    .to_vec()
            })
            .collect();

        assert!(tree.set_hovered(WidgetId::new(99), true));
        tree.reshape_text(&mut engine);
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        assert!(
            dirty.geometry().next().is_none(),
            "hover is visual-only: {dirty:?}"
        );

        cache.update(&scene, &mut engine, &dirty, 1.0);
        assert_eq!(segment_ranges(&cache, WidgetId::new(99)), before);
        let after: Vec<_> = before
            .iter()
            .map(|range| {
                cache.buffer(Buffer::Instance)[range.start as usize * INSTANCE_SIZE as usize
                    ..range.end as usize * INSTANCE_SIZE as usize]
                    .to_vec()
            })
            .collect();
        assert_ne!(after, initial_bytes, "hover must change grid line color");
        let full = rebuilt(&scene, &mut engine, 1.0);
        assert_same_rendered(&cache, &full);
    }

    #[test]
    fn canvas_content_clip_is_local_and_patches_like_a_full_rebuild() {
        let canvas_id = WidgetId::new(1);
        let sibling_id = WidgetId::new(2);
        let root = Widget::column(vec![
            Widget::canvas(CanvasSpec::new())
                .with_id(canvas_id)
                .with_layout(fixed(20, 10)),
            Widget::text("x")
                .with_id(sibling_id)
                .with_layout(fixed(20, 10)),
        ])
        .with_layout(fixed(40, 40))
        .with_styles(StyleSet::new(WidgetStyle {
            clip: true,
            border_radius: 8,
            ..WidgetStyle::default()
        }));
        let mut tree = WidgetTree::new(root);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 40,
            },
            1.0,
        )
        .expect("layout");
        tree.set_painter(canvas_id, Rc::new(ClipProbe));
        let initial = tree.snapshot().expect("snapshot").clone();
        let mut positions = Vec::new();
        let mut commands = Vec::new();
        draw_commands(
            &initial,
            &Dirty::all(),
            &mut engine,
            1.0,
            &mut positions,
            &mut commands,
        );
        let canvas_at = initial
            .items
            .iter()
            .position(|item| matches!(item.content, SnapshotContent::Canvas { .. }))
            .expect("canvas item");
        let sibling_at = initial
            .items
            .iter()
            .position(|item| item.id == sibling_id)
            .expect("sibling item");
        let clips_of = |at: usize| {
            let command = commands
                .iter()
                .find(|command| command.item() == at)
                .expect("draw command");
            initial.clip_rects(command.clip()).len()
        };
        assert_eq!(
            clips_of(canvas_at),
            clips_of(sibling_at) + 1,
            "canvas clip is node-local"
        );

        let mut cache = rebuilt(&initial, &mut engine, 1.0);
        tree.take_dirty();
        assert!(tree.set_text(sibling_id, "changed".into()));
        tree.reshape_text(&mut engine);
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        cache.update(&scene, &mut engine, &dirty, 1.0);
        let full = rebuilt(&scene, &mut engine, 1.0);
        assert_same_rendered(&cache, &full);
    }

    #[test]
    fn scrolling_canvas_rows_updates_clip_instances_in_incremental_frames() {
        let row_ids = [WidgetId::new(11), WidgetId::new(12)];
        let rows: Vec<Widget> = row_ids
            .iter()
            .map(|&id| {
                Widget::canvas(CanvasSpec::new())
                    .with_id(id)
                    .with_layout(fixed(40, 20))
            })
            .collect();
        let root = Widget::column(rows)
            .with_id(WidgetId::new(10))
            .with_layout(fixed(40, 30))
            .with_styles(StyleSet::new(WidgetStyle {
                clip: true,
                scroll: true,
                ..WidgetStyle::default()
            }));
        let mut tree = WidgetTree::new(root);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 30,
            },
            1.0,
        )
        .expect("layout");
        for &id in &row_ids {
            tree.set_painter(id, Rc::new(ClipProbe));
        }
        let initial = tree.snapshot().expect("snapshot").clone();
        let mut cache = rebuilt(&initial, &mut engine, 1.0);
        tree.take_dirty();

        assert!(tree.set_offset(row_ids[0], 0, -10));
        assert!(tree.set_offset(row_ids[1], 0, 10));
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        cache.update(&scene, &mut engine, &dirty, 1.0);
        let full = rebuilt(&scene, &mut engine, 1.0);
        assert_same_rendered(&cache, &full);
    }

    #[test]
    fn one_dirty_node_uploads_only_its_own_ranges() {
        let ids = [WidgetId::new(11), WidgetId::new(12), WidgetId::new(13)];
        let row = |id| {
            Widget::text("a")
                .with_id(id)
                .with_layout(fixed(30, 20))
                .with_styles(
                    StyleSet::new(WidgetStyle {
                        background: brul_gui::Paint::Color(Color::rgb(10, 20, 30)),
                        ..WidgetStyle::default()
                    })
                    .with(
                        StyleState::Hovered,
                        WidgetStylePatch {
                            background: Some(brul_gui::Paint::Color(Color::rgb(200, 100, 50))),
                            ..WidgetStylePatch::default()
                        },
                    ),
                )
        };
        let root = Widget::column(vec![row(ids[0]), row(ids[1]), row(ids[2])])
            .with_id(WidgetId::new(10))
            .with_layout(fixed(30, 60));
        let mut tree = WidgetTree::new(root);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 30,
                height: 60,
            },
            1.0,
        )
        .expect("layout");
        let initial = tree.snapshot().expect("snapshot").clone();
        let mut cache = rebuilt(&initial, &mut engine, 1.0);
        let neighbors = [
            slot_range(&cache, ids[0], Buffer::Instance),
            slot_range(&cache, ids[2], Buffer::Instance),
        ];
        let before = cache.buffer(Buffer::Instance).to_vec();
        tree.take_dirty();

        assert!(tree.set_hovered(ids[1], true));
        tree.reshape_text(&mut engine);
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        let uploads = cache.update(&scene, &mut engine, &dirty, 1.0).to_vec();

        let middle = slot_range(&cache, ids[1], Buffer::Instance);
        assert!(!uploads.is_empty());
        assert!(
            uploads
                .iter()
                .filter(|upload| upload.buffer == Buffer::Instance)
                .all(|upload| {
                    upload.offset >= middle.start as usize * INSTANCE_SIZE as usize
                        && upload.offset + upload.len
                            <= middle.end as usize * INSTANCE_SIZE as usize
                }),
            "uploads must stay inside the dirty node: {uploads:?}"
        );
        for range in neighbors {
            let start = range.start as usize * INSTANCE_SIZE as usize;
            let end = range.end as usize * INSTANCE_SIZE as usize;
            assert_eq!(
                &cache.buffer(Buffer::Instance)[start..end],
                &before[start..end]
            );
        }
        assert_same_rendered(&cache, &rebuilt(&scene, &mut engine, 1.0));
    }

    #[test]
    fn growth_relocates_only_the_grown_node() {
        let ids = [WidgetId::new(11), WidgetId::new(12), WidgetId::new(13)];
        let rows: Vec<Widget> = ids
            .iter()
            .map(|&id| Widget::text("a").with_id(id).with_layout(fixed(40, 20)))
            .collect();
        let root = Widget::column(rows)
            .with_id(WidgetId::new(10))
            .with_layout(fixed(40, 60));
        let mut tree = WidgetTree::new(root);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 60,
            },
            1.0,
        )
        .expect("layout");
        let initial = tree.snapshot().expect("snapshot").clone();
        let mut cache = rebuilt(&initial, &mut engine, 1.0);
        let neighbors = [
            (ids[0], slot_range(&cache, ids[0], Buffer::Quad)),
            (ids[2], slot_range(&cache, ids[2], Buffer::Quad)),
        ];
        tree.take_dirty();

        assert!(tree.set_text(ids[1], "a much longer line of many glyphs".into()));
        tree.reshape_text(&mut engine);
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        cache.update(&scene, &mut engine, &dirty, 1.0);

        for (id, before) in neighbors {
            assert_eq!(
                slot_range(&cache, id, Buffer::Quad),
                before,
                "neighbor shifted: {id:?}"
            );
        }
        assert_same_rendered(&cache, &rebuilt(&scene, &mut engine, 1.0));
    }

    #[test]
    fn removing_a_node_keeps_surviving_node_ranges() {
        let ids = [WidgetId::new(11), WidgetId::new(12), WidgetId::new(13)];
        let rows: Vec<Widget> = ids
            .iter()
            .map(|&id| Widget::text("a").with_id(id).with_layout(fixed(40, 20)))
            .collect();
        let root = Widget::column(rows)
            .with_id(WidgetId::new(10))
            .with_layout(fixed(40, 60));
        let mut tree = WidgetTree::new(root);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 60,
            },
            1.0,
        )
        .expect("layout");
        let initial = tree.snapshot().expect("snapshot").clone();
        let mut cache = rebuilt(&initial, &mut engine, 1.0);
        let survivors = [
            (ids[0], slot_range(&cache, ids[0], Buffer::Quad)),
            (ids[2], slot_range(&cache, ids[2], Buffer::Quad)),
        ];

        assert!(tree.replace_children(
            WidgetId::new(10),
            0,
            3,
            vec![
                Widget::text("a").with_id(ids[0]).with_layout(fixed(40, 20)),
                Widget::text("a").with_id(ids[2]).with_layout(fixed(40, 20)),
            ],
        ));
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 60,
            },
            1.0,
        )
        .expect("layout");
        let scene = tree.snapshot().expect("snapshot").clone();
        cache.update(&scene, &mut engine, &Dirty::all(), 1.0);

        for (id, before) in survivors {
            assert_eq!(
                slot_range(&cache, id, Buffer::Quad),
                before,
                "survivor shifted: {id:?}"
            );
        }
        assert_same_rendered(&cache, &rebuilt(&scene, &mut engine, 1.0));
    }

    #[test]
    fn image_draws_in_scene_order_between_text() {
        let texture = Rc::new(Texture::from_rgba(1, 1, &[255, 0, 0, 255]).expect("texture"));
        let root = Widget::column(vec![
            Widget::text("first")
                .with_id(WidgetId::new(11))
                .with_layout(fixed(40, 20)),
            Widget::image(Rc::clone(&texture))
                .with_id(WidgetId::new(12))
                .with_layout(fixed(40, 20)),
            Widget::text("second")
                .with_id(WidgetId::new(13))
                .with_layout(fixed(40, 20)),
        ])
        .with_id(WidgetId::new(10))
        .with_layout(fixed(40, 60));
        let mut tree = WidgetTree::new(root);
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 60,
            },
            1.0,
        )
        .expect("layout");
        let scene = tree.snapshot().expect("snapshot").clone();
        let cache = rebuilt(&scene, &mut engine, 1.0);

        let segments = cache.draw_segments();
        assert_eq!(segments.len(), 3);
        let DrawSegment::Glyph { count: first, .. } = segments[0] else {
            panic!("first text does not draw before the image");
        };
        let DrawSegment::Image(image) = &segments[1] else {
            panic!("image does not draw between the text runs");
        };
        let DrawSegment::Glyph {
            start: second,
            count: second_count,
        } = segments[2]
        else {
            panic!("second text does not draw after the image");
        };
        assert!(first > 0);
        assert_eq!(image.start as usize, first as usize);
        assert_eq!(image.count, 1);
        assert_eq!(second as usize, first as usize + 1);
        let instances = rendered(&cache).1;
        assert_eq!(instances.len(), first as usize + second_count as usize + 1);
        assert_eq!(
            instances[image.start as usize].bounds,
            [0.0, 20.0, 40.0, 20.0]
        );
    }
}
