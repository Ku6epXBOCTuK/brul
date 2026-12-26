use std::rc::Rc;

use crate::text::{TextLayout, TextShaper};
use crate::{AtlasSlot, Color, Rect, Shadow, Texture, WidgetStyle};
use crate::{TextError, TextStyle};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanvasSpec {
    pub animated: bool,
}

impl CanvasSpec {
    pub const fn new() -> Self {
        Self { animated: false }
    }

    pub const fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }
}

pub struct PaintCtx<'a> {
    rect: Rect,
    style: &'a WidgetStyle,
    scale: f32,
    shaper: &'a mut dyn TextShaper,
}

impl<'a> PaintCtx<'a> {
    pub fn new(
        rect: Rect,
        style: &'a WidgetStyle,
        scale: f32,
        shaper: &'a mut dyn TextShaper,
    ) -> Self {
        Self {
            rect,
            style,
            scale,
            shaper,
        }
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn style(&self) -> &WidgetStyle {
        self.style
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
    ) -> Result<Rc<TextLayout>, TextError> {
        self.shaper.layout(text, style, max_width, self.scale)
    }
}

#[derive(Clone)]
pub struct PaintShape {
    pub rect: Rect,
    pub shadow: Option<Shadow>,
    pub draw_fill: bool,
}

#[derive(Clone, Copy)]
pub struct PaintGlyph {
    pub x: i32,
    pub y: i32,
    pub slot: AtlasSlot,
    pub tint: Option<Color>,
}

#[derive(Clone, Copy)]
pub struct PaintRect {
    pub rect: [i32; 4],
    pub color: Color,
}

#[derive(Clone)]
pub struct PaintImage {
    pub texture: Rc<Texture>,
    pub tint: Option<Color>,
    pub rect: [i32; 4],
}

#[derive(Clone)]
pub enum PaintCommand {
    Shape(PaintShape),
    Glyph(PaintGlyph),
    Rect(PaintRect),
    Image(PaintImage),
}

pub trait CanvasPainter {
    fn paint(&self, ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand>;
}
