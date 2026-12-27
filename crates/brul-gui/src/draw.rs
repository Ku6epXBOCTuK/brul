use std::rc::Rc;

use crate::{
    AtlasFormat, AtlasSlot, CanvasPainter, ClipRange, Color, Dirty, Gradient, Image, Paint,
    PaintCommand, PaintCtx, Rect, Scene, SceneItem, Shadow, SnapshotContent, TextLayout,
    TextShaper, Texture, WidgetStyle,
};

#[derive(Clone, Debug)]
pub struct ShapeCommand {
    pub item: usize,
    pub rect: Rect,
    pub shadow: Option<Shadow>,
    pub draw_fill: bool,
    pub opacity: f32,
    pub clip: ClipRange,
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphCommand {
    pub item: usize,
    pub x: i32,
    pub y: i32,
    pub slot: AtlasSlot,
    pub tint: Option<Color>,
    pub opacity: f32,
    pub clip: ClipRange,
}

#[derive(Clone, Copy, Debug)]
pub struct RectCommand {
    pub item: usize,
    pub rect: [i32; 4],
    pub color: Color,
    pub opacity: f32,
    pub clip: ClipRange,
}

#[derive(Clone)]
pub struct ImageCommand {
    pub item: usize,
    pub texture: Rc<Texture>,
    pub tint: Option<Color>,
    pub rect: [i32; 4],
    pub opacity: f32,
    pub clip: ClipRange,
}

#[derive(Clone)]
pub enum DrawCommand {
    Shape(ShapeCommand),
    Glyph(GlyphCommand),
    Rect(RectCommand),
    Image(ImageCommand),
}

impl DrawCommand {
    pub fn item(&self) -> usize {
        match self {
            Self::Shape(command) => command.item,
            Self::Glyph(command) => command.item,
            Self::Rect(command) => command.item,
            Self::Image(command) => command.item,
        }
    }

    pub fn clip(&self) -> ClipRange {
        match self {
            Self::Shape(command) => command.clip,
            Self::Glyph(command) => command.clip,
            Self::Rect(command) => command.clip,
            Self::Image(command) => command.clip,
        }
    }
}

pub fn draw_commands(
    scene: &Scene,
    dirty: &Dirty,
    shaper: &mut dyn TextShaper,
    scale: f32,
    positions: &mut Vec<usize>,
    out: &mut Vec<DrawCommand>,
) {
    out.clear();
    if dirty.is_full() {
        for (index, item) in scene.items.iter().enumerate() {
            push_item(index, item, shaper, scale, out);
        }
    } else {
        scene.dirty_positions(dirty, positions);
        for &index in &*positions {
            push_item(index, &scene.items[index], shaper, scale, out);
        }
    }
}

fn push_item(
    index: usize,
    item: &SceneItem,
    shaper: &mut dyn TextShaper,
    scale: f32,
    out: &mut Vec<DrawCommand>,
) {
    if let Some(segment) = item.segment {
        if segment.color.a > 0
            && let Some(opacity) = opacity(item.style.opacity)
        {
            out.push(DrawCommand::Shape(ShapeCommand {
                item: index,
                rect: segment.rect.with_fill(Paint::Color(segment.color)),
                shadow: None,
                draw_fill: true,
                opacity,
                clip: item.clip,
            }));
        }
        return;
    }
    if item.width > 0
        && item.height > 0
        && let Some(opacity) = opacity(item.style.opacity)
    {
        if !matches!(item.content, SnapshotContent::PlatformView { .. }) {
            push_shape(index, item, opacity, out);
        }
        match &item.content {
            SnapshotContent::Text { layout } => {
                if let Some(layout) = layout {
                    push_glyphs(index, item, layout, 0, opacity, out);
                }
            }
            SnapshotContent::Image { image } => push_image(index, item, image, opacity, out),
            SnapshotContent::Canvas { painter } => {
                if let Some(painter) = painter {
                    push_canvas(index, item, painter.as_ref(), opacity, shaper, scale, out);
                }
            }
            SnapshotContent::View | SnapshotContent::PlatformView { .. } => {}
        }
    }
}

fn push_shape(index: usize, item: &SceneItem, opacity: f32, out: &mut Vec<DrawCommand>) {
    let shadow = (item.style.shadow.color.a > 0).then_some(item.style.shadow);
    let draw_fill = match item.style.background {
        Paint::Color(color) => color.a > 0,
        Paint::Gradient(Gradient::Linear { angle, from, .. }) => angle != 0.0 && from.a > 0,
    };
    let draw_border = item.border.visible();
    if shadow.is_none() && !draw_fill && !draw_border {
        return;
    }
    let rect = Rect::new(item.x, item.y, item.width, item.height)
        .with_radius(item.style.border_radius)
        .with_fill(item.style.background)
        .with_border(item.border);
    out.push(DrawCommand::Shape(ShapeCommand {
        item: index,
        rect,
        shadow,
        draw_fill,
        opacity,
        clip: item.clip,
    }));
}

fn push_glyphs(
    index: usize,
    item: &SceneItem,
    text: &TextLayout,
    shift: i32,
    opacity: f32,
    out: &mut Vec<DrawCommand>,
) {
    let offset = vertical_offset(item, text.size.height);
    for glyph in &text.glyphs {
        let slot = glyph.slot;
        if slot.width == 0 || slot.height == 0 {
            continue;
        }
        out.push(DrawCommand::Glyph(GlyphCommand {
            item: index,
            x: item.content_x.saturating_add(shift).saturating_add(glyph.x),
            y: item
                .content_y
                .saturating_add(glyph.y)
                .saturating_add(offset),
            slot,
            tint: glyph_tint(slot.format, item.style.text),
            opacity,
            clip: item.clip,
        }));
    }
}

fn push_canvas(
    index: usize,
    item: &SceneItem,
    painter: &dyn CanvasPainter,
    opacity: f32,
    shaper: &mut dyn TextShaper,
    scale: f32,
    out: &mut Vec<DrawCommand>,
) {
    let mut ctx = PaintCtx::new(
        Rect::new(
            item.content_x,
            item.content_y,
            item.content_width,
            item.content_height,
        ),
        &item.style,
        scale,
        shaper,
    );
    let clip = item.canvas_clip.unwrap_or(item.clip);
    for command in painter.paint(&mut ctx) {
        match command {
            PaintCommand::Shape(shape) => out.push(DrawCommand::Shape(ShapeCommand {
                item: index,
                rect: shape.rect,
                shadow: shape.shadow,
                draw_fill: shape.draw_fill,
                opacity,
                clip,
            })),
            PaintCommand::Glyph(glyph) => out.push(DrawCommand::Glyph(GlyphCommand {
                item: index,
                x: glyph.x,
                y: glyph.y,
                slot: glyph.slot,
                tint: glyph.tint,
                opacity,
                clip,
            })),
            PaintCommand::Rect(rect) => out.push(DrawCommand::Rect(RectCommand {
                item: index,
                rect: rect.rect,
                color: rect.color,
                opacity,
                clip,
            })),
            PaintCommand::Image(image) => out.push(DrawCommand::Image(ImageCommand {
                item: index,
                texture: image.texture,
                tint: image.tint,
                rect: image.rect,
                opacity,
                clip,
            })),
        }
    }
}

fn push_image(
    index: usize,
    item: &SceneItem,
    image: &Image,
    opacity: f32,
    out: &mut Vec<DrawCommand>,
) {
    let Some((texture, tint)) =
        resolved_image(image, item.content_width, item.content_height, &item.style)
    else {
        return;
    };
    out.push(DrawCommand::Image(ImageCommand {
        item: index,
        texture,
        tint,
        rect: [
            item.content_x,
            item.content_y,
            item.content_width as i32,
            item.content_height as i32,
        ],
        opacity,
        clip: item.clip,
    }));
}

fn resolved_image(
    image: &Image,
    width: u32,
    height: u32,
    style: &WidgetStyle,
) -> Option<(Rc<Texture>, Option<Color>)> {
    if width == 0 || height == 0 {
        return None;
    }
    match image {
        Image::Raster(texture) => {
            let tint = match (texture.tint(), style.tint) {
                (Some(texture), Some(style)) => Some(texture.multiply(style)),
                (Some(texture), None) => Some(texture),
                (None, Some(style)) => Some(style),
                (None, None) => None,
            };
            Some((Rc::clone(texture), tint))
        }
        Image::Vector(vector) => {
            let current = style.tint.unwrap_or(style.text);
            vector
                .raster(width, height, current)
                .map(|texture| (texture, None))
        }
    }
}

fn vertical_offset(item: &SceneItem, height: u32) -> i32 {
    item.style
        .vertical_align
        .offset(item.content_height, height) as i32
}

fn glyph_tint(format: AtlasFormat, color: Color) -> Option<Color> {
    match format {
        AtlasFormat::Mask => Some(color),
        AtlasFormat::Color => None,
    }
}

fn opacity(value: f32) -> Option<f32> {
    let value = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        1.0
    };
    (value > 0.0).then_some(value)
}

#[cfg(test)]
#[path = "draw/tests.rs"]
mod tests;
