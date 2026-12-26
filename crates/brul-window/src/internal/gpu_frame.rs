use std::rc::Rc;

use brul_gpu::{CLIP_INSTANCE_SIZE, ClipInstance, INSTANCE_SIZE, TEXTURE_INSTANCE_SIZE};
use brul_gui::{Dirty, Scene, TextEngine, Texture};
use bytemuck::cast_slice;

fn same_texture(left: &Option<Rc<Texture>>, right: &Option<Rc<Texture>>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => Rc::ptr_eq(left, right),
        _ => false,
    }
}

pub(crate) const CLIP: usize = 0;
pub(crate) const SHAPE: usize = 1;
pub(crate) const DECOR: usize = 2;
pub(crate) const GLYPH: usize = 3;
pub(crate) const IMAGE: usize = 4;
const SIZES: [usize; 5] = [
    CLIP_INSTANCE_SIZE as usize,
    INSTANCE_SIZE as usize,
    INSTANCE_SIZE as usize,
    TEXTURE_INSTANCE_SIZE as usize,
    TEXTURE_INSTANCE_SIZE as usize,
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Slot {
    start: usize,
    len: usize,
}

#[derive(Clone, Copy, Default)]
struct ItemSlots {
    parts: [Slot; 4],
}

impl ItemSlots {
    fn part(&self, buffer: usize) -> Slot {
        self.parts[buffer - SHAPE]
    }

    fn set_part(&mut self, buffer: usize, slot: Slot) {
        self.parts[buffer - SHAPE] = slot;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Upload {
    pub buffer: usize,
    pub offset: usize,
    pub len: usize,
}

struct ItemBytes {
    item: usize,
    parts: [Vec<u8>; 5],
    texture: Option<Rc<Texture>>,
}

impl ItemBytes {
    fn new(item: usize) -> Self {
        Self {
            item,
            parts: std::array::from_fn(|_| Vec::new()),
            texture: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct FrameCache {
    buffers: [Vec<u8>; 5],
    slots: Vec<ItemSlots>,
    textures: Vec<Option<Rc<Texture>>>,
    image_ranges: Vec<(u32, u32, Rc<Texture>)>,
}

impl FrameCache {
    pub(crate) fn buffer(&self, index: usize) -> &[u8] {
        &self.buffers[index]
    }

    pub(crate) fn images(&self) -> &[(u32, u32, Rc<Texture>)] {
        &self.image_ranges
    }

    pub(crate) fn update(
        &mut self,
        scene: &Scene,
        engine: &mut TextEngine,
        dirty: &Dirty,
        scale: f32,
    ) -> Vec<Upload> {
        if dirty.is_full() || self.slots.len() != scene.items.len() {
            return self.rebuild(scene, engine, scale);
        }
        let mut commands = Vec::new();
        brul_gui::draw_commands(scene, dirty, engine, scale, &mut commands);
        let mut groups = Vec::new();
        let mut at = 0;
        while at < commands.len() {
            let item = commands[at].item();
            let end = commands[at..]
                .iter()
                .position(|command| command.item() != item)
                .map_or(commands.len(), |offset| at + offset);
            groups.push((item, &commands[at..end]));
            at = end;
        }
        if groups.is_empty() {
            return Vec::new();
        }
        let mut fresh = Vec::with_capacity(groups.len());
        for &(at, group) in &groups {
            let mut bytes = ItemBytes::new(at);
            let shapes = brul_gpu::shape_instances(group);
            let decor = brul_gpu::decoration_instances(group);
            let textures = brul_gpu::texture_instances(group, engine.atlas());
            bytes.parts[SHAPE] = cast_slice(&shapes).to_vec();
            bytes.parts[DECOR] = cast_slice(&decor).to_vec();
            bytes.parts[GLYPH] = cast_slice(&textures.glyphs).to_vec();
            for batch in textures.images {
                bytes.parts[IMAGE].extend_from_slice(cast_slice(&batch.instances));
                bytes.texture = Some(batch.texture);
            }
            if (SHAPE..=IMAGE)
                .any(|buffer| bytes.parts[buffer].len() != self.slots[at].part(buffer).len)
                || !same_texture(&bytes.texture, &self.textures[at])
            {
                return self.rebuild(scene, engine, scale);
            }
            fresh.push(bytes);
        }
        let mut ranges: [Option<(usize, usize)>; 5] = [None; 5];
        let mut clips: Vec<_> = groups
            .iter()
            .flat_map(|(_, group)| group.iter().map(|command| command.clip()))
            .collect();
        clips.sort_by_key(|clip| (clip.offset, clip.count));
        clips.dedup();
        let mut scratch_clip = Vec::new();
        for clip in clips {
            let start = clip.offset as usize * SIZES[CLIP];
            let end = start + clip.count as usize * SIZES[CLIP];
            if !ranges[CLIP].is_some_and(|(from, to)| from <= start && end <= to) {
                scratch_clip.clear();
                let instances = brul_gpu::clip_instances(scene.clip_rects(clip));
                scratch_clip.extend_from_slice(cast_slice(&instances));
                self.buffers[CLIP][start..end].copy_from_slice(&scratch_clip);
            }
            ranges[CLIP] = Some(match ranges[CLIP] {
                Some((from, to)) => (from.min(start), to.max(end)),
                None => (start, end),
            });
        }
        let mut images_dirty = false;
        for bytes in &fresh {
            let at = bytes.item;
            for buffer in SHAPE..=IMAGE {
                let slot = self.slots[at].part(buffer);
                if slot.len > 0 {
                    self.buffers[buffer][slot.start..slot.start + slot.len]
                        .copy_from_slice(&bytes.parts[buffer]);
                    ranges[buffer] = Some(match ranges[buffer] {
                        Some((start, end)) => {
                            (start.min(slot.start), end.max(slot.start + slot.len))
                        }
                        None => (slot.start, slot.start + slot.len),
                    });
                }
            }
            if !same_texture(&bytes.texture, &self.textures[at]) {
                self.textures[at] = bytes.texture.clone();
                images_dirty = true;
            }
        }
        if images_dirty {
            self.refresh_image_ranges();
        }
        Self::uploads(&ranges)
    }

    fn rebuild(&mut self, scene: &Scene, engine: &mut TextEngine, scale: f32) -> Vec<Upload> {
        let mut commands = Vec::new();
        brul_gui::draw_commands(scene, &Dirty::all(), engine, scale, &mut commands);
        self.buffers = std::array::from_fn(|_| Vec::new());
        self.slots.clear();
        self.slots.resize(scene.items.len(), ItemSlots::default());
        self.textures.clear();
        self.textures.resize(scene.items.len(), None);

        self.buffers[CLIP] = self.clip_bytes(scene);
        let mut at = 0;
        while at < commands.len() {
            let item = commands[at].item();
            let end = commands[at..]
                .iter()
                .position(|command| command.item() != item)
                .map_or(commands.len(), |offset| at + offset);
            let group = &commands[at..end];
            at = end;
            let shapes = brul_gpu::shape_instances(group);
            let decor = brul_gpu::decoration_instances(group);
            let textures = brul_gpu::texture_instances(group, engine.atlas());
            self.append(SHAPE, cast_slice(&shapes), item);
            self.append(DECOR, cast_slice(&decor), item);
            self.append(GLYPH, cast_slice(&textures.glyphs), item);
            for batch in textures.images {
                self.append(IMAGE, cast_slice(&batch.instances), item);
                self.textures[item] = Some(batch.texture);
            }
        }
        self.refresh_image_ranges();
        Self::uploads(&[
            Some((0, self.buffers[CLIP].len())),
            Some((0, self.buffers[SHAPE].len())),
            Some((0, self.buffers[DECOR].len())),
            Some((0, self.buffers[GLYPH].len())),
            Some((0, self.buffers[IMAGE].len())),
        ])
    }

    fn clip_bytes(&self, scene: &Scene) -> Vec<u8> {
        let instances: Vec<ClipInstance> = brul_gpu::clip_instances(scene.all_clip_rects());
        cast_slice(&instances).to_vec()
    }

    fn append(&mut self, buffer: usize, bytes: &[u8], item: usize) {
        let start = self.buffers[buffer].len();
        self.buffers[buffer].extend_from_slice(bytes);
        self.slots[item].set_part(
            buffer,
            Slot {
                start,
                len: bytes.len(),
            },
        );
    }

    fn refresh_image_ranges(&mut self) {
        self.image_ranges = self
            .slots
            .iter()
            .zip(&self.textures)
            .filter_map(|(slots, texture)| {
                let slot = slots.part(IMAGE);
                (slot.len > 0).then(|| {
                    (
                        (slot.start / SIZES[IMAGE]) as u32,
                        (slot.len / SIZES[IMAGE]) as u32,
                        Rc::clone(texture.as_ref().expect("image texture")),
                    )
                })
            })
            .collect();
    }

    fn uploads(ranges: &[Option<(usize, usize)>; 5]) -> Vec<Upload> {
        ranges
            .iter()
            .enumerate()
            .filter_map(|(buffer, range)| {
                range
                    .filter(|(offset, end)| end > offset)
                    .map(|(offset, end)| Upload {
                        buffer,
                        offset,
                        len: end - offset,
                    })
            })
            .collect()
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

    fn rebuilt(scene: &Scene, engine: &mut TextEngine, scale: f32) -> (FrameCache, Vec<Upload>) {
        let mut cache = FrameCache::default();
        let uploads = cache.update(scene, engine, &Dirty::all(), scale);
        (cache, uploads)
    }

    fn assert_same_buffers(left: &FrameCache, right: &FrameCache) {
        for index in 0..5 {
            assert_eq!(left.buffer(index), right.buffer(index), "buffer {index}");
        }
        let images = |cache: &FrameCache| {
            cache
                .images()
                .iter()
                .map(|(start, count, texture)| (*start, *count, Rc::as_ptr(texture)))
                .collect::<Vec<_>>()
        };
        assert_eq!(images(left), images(right));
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
        let (mut cache, _) = rebuilt(&initial, &mut engine, 1.0);
        tree.take_dirty();

        assert!(tree.scroll_by(list_id, 10));
        assert!(tree.set_text(ids[0], "changed".into()));
        tree.reshape_text(&mut engine);
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        assert!(
            !dirty.geometry.is_empty() && !dirty.visual.is_empty(),
            "both passes must stay in the delta: {dirty:?}"
        );

        let uploads = cache.update(&scene, &mut engine, &dirty, 1.0);
        assert!(uploads.len() <= 3, "uploads must coalesce: {uploads:?}");
        let (full, _) = rebuilt(&scene, &mut engine, 1.0);
        assert_same_buffers(&cache, &full);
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
        let (mut cache, _) = rebuilt(&initial, &mut engine, 1.0);
        tree.take_dirty();

        assert!(tree.set_hovered(WidgetId::new(99), true));
        tree.reshape_text(&mut engine);
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        assert!(dirty.geometry.is_empty(), "hover is visual-only: {dirty:?}");

        cache.update(&scene, &mut engine, &dirty, 1.0);
        assert_ne!(
            cache.buffer(SHAPE),
            initial_cache_shape(&initial, &mut engine)
        );
        let (full, _) = rebuilt(&scene, &mut engine, 1.0);
        assert_same_buffers(&cache, &full);
    }

    fn initial_cache_shape(scene: &Scene, engine: &mut TextEngine) -> Vec<u8> {
        rebuilt(scene, engine, 1.0).0.buffer(SHAPE).to_vec()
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
        let mut commands = Vec::new();
        draw_commands(&initial, &Dirty::all(), &mut engine, 1.0, &mut commands);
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

        let (mut cache, _) = rebuilt(&initial, &mut engine, 1.0);
        tree.take_dirty();
        assert!(tree.set_text(sibling_id, "changed".into()));
        tree.reshape_text(&mut engine);
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        cache.update(&scene, &mut engine, &dirty, 1.0);
        let (full, _) = rebuilt(&scene, &mut engine, 1.0);
        assert_same_buffers(&cache, &full);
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
        let (mut cache, _) = rebuilt(&initial, &mut engine, 1.0);
        tree.take_dirty();

        assert!(tree.set_offset(row_ids[0], 0, -10));
        assert!(tree.set_offset(row_ids[1], 0, 10));
        let scene = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        cache.update(&scene, &mut engine, &dirty, 1.0);
        let (full, _) = rebuilt(&scene, &mut engine, 1.0);
        assert_same_buffers(&cache, &full);
    }
}
