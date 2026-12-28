use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use brul_frame::{
    CpuPlanes, PixelFilter, VideoFrame, VideoParams, VideoSurface, YuvColor, YuvMatrix, YuvRange,
};
use brul_gui::{
    Color, Dimension, Image, LayoutStyle, Paint, Size, StyleSet, Texture, Widget, WidgetStyle,
    WidgetTree,
};
use brul_window::{Backend, Headless, WindowConfig};

const SIZE: Size = Size {
    width: 2,
    height: 2,
};

fn cpu_frame(y: u8, u: u8, v: u8, color: YuvColor) -> Arc<VideoFrame> {
    Arc::new(
        VideoFrame::from_cpu(
            CpuPlanes::I420 {
                y: Arc::from(vec![y; 4]),
                u: Arc::from(vec![u]),
                v: Arc::from(vec![v]),
                strides: [2, 1, 1],
            },
            (2, 2),
            color,
        )
        .expect("video frame"),
    )
}

fn tree(surface: &VideoSurface, overlay: bool) -> WidgetTree {
    let video = Widget::image(Image::from(
        Texture::from_video(surface).with_filter(PixelFilter::Linear),
    ))
    .with_layout(LayoutStyle {
        width: Dimension::Px(2),
        height: Dimension::Px(2),
        ..LayoutStyle::default()
    });
    let mut children = vec![video];
    if overlay {
        children.push(
            Widget::column(Vec::new())
                .with_offset(0, 0)
                .with_layout(LayoutStyle {
                    width: Dimension::Px(1),
                    height: Dimension::Px(2),
                    ..LayoutStyle::default()
                })
                .with_styles(StyleSet::new(WidgetStyle {
                    background: Paint::Color(Color::rgb(12, 34, 56)),
                    ..WidgetStyle::default()
                })),
        );
    }
    WidgetTree::new(Widget::column(children).with_layout(LayoutStyle {
        width: Dimension::Px(2),
        height: Dimension::Px(2),
        ..LayoutStyle::default()
    }))
}

fn render(tree: &mut WidgetTree) -> Vec<u8> {
    let mut config = WindowConfig::default();
    config.settings.backend = Backend::Gpu;
    let mut headless = Headless::new(config, SIZE).expect("headless gpu");
    headless.layout(tree).expect("layout");
    headless.render(tree, Duration::ZERO).expect("render");
    headless.pixels().expect("readback")
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let index = ((y * SIZE.width + x) * 4) as usize;
    [pixels[index], pixels[index + 1], pixels[index + 2]]
}

fn assert_close(actual: [u8; 3], expected: [u8; 3]) {
    for (got, want) in actual.iter().zip(expected) {
        assert!(
            got.abs_diff(want) <= 3,
            "expected {expected:?}, got {actual:?}"
        );
    }
}

#[test]
fn gpu_video_pipeline_applies_typed_matrix_and_range() {
    let surface = VideoSurface::new((2, 2)).expect("surface");
    let bt601_full = YuvColor {
        matrix: YuvMatrix::Bt601,
        range: YuvRange::Full,
    };
    let bt709_limited = YuvColor::BT709_LIMITED;
    surface
        .publish(cpu_frame(81, 90, 240, bt601_full))
        .expect("publish");
    let mut tree = tree(&surface, false);
    let expected_601 = VideoParams::from_color(bt601_full).rgb(81, 90, 240);
    assert_close(pixel(&render(&mut tree), 1, 1), expected_601.into());

    surface
        .publish(cpu_frame(81, 90, 240, bt709_limited))
        .expect("publish");
    let expected_709 = VideoParams::from_color(bt709_limited).rgb(81, 90, 240);
    assert_ne!(expected_601, expected_709);
    assert_close(pixel(&render(&mut tree), 1, 1), expected_709.into());
}

#[test]
fn overlay_draws_after_video_in_scene_order() {
    let surface = VideoSurface::new((2, 2)).expect("surface");
    surface
        .publish(cpu_frame(235, 128, 128, YuvColor::BT709_LIMITED))
        .expect("publish");
    let mut tree = tree(&surface, true);
    let pixels = render(&mut tree);
    assert_close(pixel(&pixels, 0, 0), [12, 34, 56]);
    assert_close(pixel(&pixels, 1, 1), [255, 255, 255]);
}

#[test]
fn publishing_after_snapshot_keeps_the_in_flight_frame() {
    let surface = VideoSurface::new((2, 2)).expect("surface");
    surface
        .publish(cpu_frame(16, 128, 128, YuvColor::BT709_LIMITED))
        .expect("publish");
    let texture = Texture::from_video(&surface);
    let prepared = texture.snapshot();
    surface
        .publish(cpu_frame(235, 128, 128, YuvColor::BT709_LIMITED))
        .expect("publish");
    assert!(!Rc::ptr_eq(&prepared, &texture.snapshot()));
    assert_eq!(prepared.color_at((2, 2), 0, 0), Some(Color::rgb(0, 0, 0)));
    assert_eq!(
        texture.snapshot().color_at((2, 2), 0, 0),
        Some(Color::WHITE)
    );
}
