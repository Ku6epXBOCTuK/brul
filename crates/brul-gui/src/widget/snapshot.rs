use super::*;
use crate::Color;
use crate::canvas::CanvasPainter;
use crate::effect::EffectSpec;
use crate::image::Image;
use crate::layout::Size;
use crate::rect::ClipRect;
use crate::rect::Rect;
use crate::text::TextLayout;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct ClipRange {
    pub offset: u32,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderSegment {
    pub rect: Rect,
    pub color: Color,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ClipNode {
    pub parent: Option<usize>,
    pub rect: ClipRect,
    pub range: ClipRange,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LineSliceMeta {
    pub after: usize,
    pub clip: ClipRange,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LineBucket {
    pub start: usize,
    pub count: usize,
}

#[derive(Clone)]
pub struct Scene {
    pub size: Size,
    pub items: Vec<SceneItem>,
    pub index: HashMap<WidgetId, usize>,
    pub(crate) segments: HashMap<WidgetId, Vec<usize>>,
    pub(crate) line_buckets: Vec<LineBucket>,
    pub(crate) clips: Vec<ClipRect>,
    pub(crate) clip_nodes: Vec<ClipNode>,
    pub(crate) clip_node_index: HashMap<(WidgetId, bool), usize>,
    pub(crate) regular_count: usize,
    pub(crate) line_slices: HashMap<WidgetId, LineSliceMeta>,
}

impl Scene {
    pub fn item(&self, id: WidgetId) -> Option<&SceneItem> {
        self.index.get(&id).map(|&at| &self.items[at])
    }

    pub fn all_clip_rects(&self) -> &[ClipRect] {
        &self.clips
    }

    pub fn has_gpu_only_video(&self) -> bool {
        self.items.iter().any(|item| match &item.content {
            SnapshotContent::Image { image: crate::Image::Raster(texture) } => {
                matches!(&texture.snapshot().frame, crate::TextureFrame::Video(Some(frame)) if frame.cpu_planes().is_none())
            }
            _ => false,
        })
    }

    pub fn clip_rects(&self, range: ClipRange) -> &[ClipRect] {
        let start = (range.offset as usize).min(self.clips.len());
        let end = start
            .saturating_add(range.count as usize)
            .min(self.clips.len());
        &self.clips[start..end]
    }

    pub(crate) fn reindex(&mut self) {
        self.index.clear();
        self.segments.clear();
        for (at, item) in self.items.iter().enumerate() {
            if item.is_segment() {
                self.segments.entry(item.owner).or_default().push(at);
            } else {
                self.index.insert(item.id, at);
            }
        }
    }

    pub fn segment_ordinal(&self, at: usize) -> Option<usize> {
        let item = self.items.get(at)?;
        if !item.is_segment() {
            return None;
        }
        self.segments.get(&item.owner)?.binary_search(&at).ok()
    }

    pub fn segment_total(&self) -> usize {
        self.segments.values().map(Vec::len).sum()
    }

    pub(crate) fn dirty_positions(&self, dirty: &Dirty, out: &mut Vec<usize>) {
        out.clear();
        for id in dirty {
            if let Some(&at) = self.index.get(&id) {
                out.push(at);
            }
            if let Some(positions) = self.segments.get(&id) {
                out.extend_from_slice(positions);
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

#[derive(Clone)]
pub enum SnapshotContent {
    View,
    Text {
        layout: Option<Rc<TextLayout>>,
    },
    Image {
        image: Image,
    },
    Canvas {
        painter: Option<Rc<dyn CanvasPainter>>,
    },
    PlatformView {
        spec: PlatformViewSpec,
    },
}

impl SnapshotContent {
    pub fn kind(&self) -> WidgetKind {
        match self {
            Self::View => WidgetKind::View,
            Self::Text { .. } => WidgetKind::Text,
            Self::Image { .. } => WidgetKind::Image,
            Self::Canvas { .. } => WidgetKind::Canvas,
            Self::PlatformView { .. } => WidgetKind::PlatformView,
        }
    }
}

#[derive(Clone)]
pub struct SceneItem {
    pub id: WidgetId,
    pub owner: WidgetId,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub border: crate::Border,
    pub content_x: i32,
    pub content_y: i32,
    pub content_width: u32,
    pub content_height: u32,
    pub state: WidgetState,
    pub style: WidgetStyle,
    pub content: SnapshotContent,
    pub effect: Option<EffectSpec>,
    pub clip: ClipRange,
    pub canvas_clip: Option<ClipRange>,
    pub segment: Option<BorderSegment>,
}

impl SceneItem {
    pub fn is_segment(&self) -> bool {
        self.segment.is_some()
    }
}
