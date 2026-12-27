use std::time::Duration;

use brul_gui::{
    BorderColors, BorderMode, BorderWidths, Color, Dimension, Display, LayoutStyle, Paint, Size,
    StyleSet, StyleState, TrackSize, Widget, WidgetId, WidgetStyle, WidgetStylePatch, WidgetTree,
};
use brul_window::{Backend, Headless, WindowConfig};

const SIZE: Size = Size {
    width: 48,
    height: 55,
};
const ROOT: WidgetId = WidgetId::new(10);
const BACKGROUND: Color = Color::rgb(20, 24, 34);
const FRAME: Color = Color::rgb(84, 105, 140);
const LINE: Color = Color::rgba(230, 90, 50, 180);
const HOVER: Color = Color::rgba(255, 190, 60, 220);

fn tree() -> WidgetTree {
    let mut cells = Vec::new();
    for row in 0..3 {
        for (column, width) in [4u32, 4, 36].into_iter().enumerate() {
            cells.push(
                Widget::text("")
                    .with_id(WidgetId::new(1 + (row * 3 + column) as u32))
                    .with_layout(LayoutStyle {
                        width: Dimension::Px(width),
                        height: Dimension::Px(17),
                        ..LayoutStyle::default()
                    })
                    .with_styles(StyleSet::new(WidgetStyle {
                        background: Paint::Color(BACKGROUND),
                        border: BorderColors::all(Color::rgb(10, 20, 30)),
                        ..WidgetStyle::default()
                    })),
            );
        }
    }
    WidgetTree::new(
        Widget::row(cells)
            .with_id(ROOT)
            .with_border_mode(BorderMode::GridLines)
            .with_layout(LayoutStyle {
                width: Dimension::Px(SIZE.width),
                height: Dimension::Px(SIZE.height),
                display: Display::Grid,
                grid_template_columns: vec![
                    TrackSize::Px(4.0),
                    TrackSize::Px(4.0),
                    TrackSize::Px(36.0),
                ],
                grid_template_rows: vec![TrackSize::Px(17.0); 3],
                border_width: BorderWidths::all(2),
                grid_line_width: 2,
                ..LayoutStyle::default()
            })
            .with_styles(
                StyleSet::new(WidgetStyle {
                    background: Paint::Color(BACKGROUND),
                    border: BorderColors::all(FRAME),
                    grid_line_color: LINE,
                    ..WidgetStyle::default()
                })
                .with(
                    StyleState::Hovered,
                    WidgetStylePatch {
                        grid_line_color: Some(HOVER),
                        ..WidgetStylePatch::default()
                    },
                ),
            ),
    )
}

fn headless() -> Headless {
    let mut config = WindowConfig::default();
    config.settings.backend = Backend::Gpu;
    Headless::new(config, SIZE).expect("headless gpu")
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = (y * SIZE.width + x) as usize * 4;
    pixels[at..at + 4].try_into().expect("rgba")
}

fn blend_once(background: Color, color: Color) -> [u8; 4] {
    let alpha = f32::from(color.a) / 255.0;
    let inverse = 1.0 - alpha;
    let channels = [color.r, color.g, color.b];
    let base = [background.r, background.g, background.b];
    let mix = |index: usize| {
        ((f32::from(channels[index]) / 255.0 * alpha + f32::from(base[index]) / 255.0 * inverse)
            * 255.0)
            .round() as u8
    };
    [
        mix(0),
        mix(1),
        mix(2),
        ((alpha + f32::from(background.a) / 255.0 * inverse) * 255.0).round() as u8,
    ]
}

fn assert_near(actual: [u8; 4], expected: [u8; 4], place: &str) {
    for (index, (a, e)) in actual.iter().zip(expected).enumerate() {
        assert!(
            a.abs_diff(e) <= 2,
            "{place}: channel {index}: expected {e:?}, got {actual:?}"
        );
    }
}

#[test]
fn gpu_draws_alpha_narrow_columns_and_corners_once() {
    let mut gpu = headless();
    let mut widget_tree = tree();
    gpu.render(&mut widget_tree, Duration::ZERO)
        .expect("render");
    let pixels = gpu.pixels().expect("pixels");
    let bg = [BACKGROUND.r, BACKGROUND.g, BACKGROUND.b, 255];
    let line = blend_once(BACKGROUND, LINE);

    assert_near(
        pixel(&pixels, 1, 1),
        [FRAME.r, FRAME.g, FRAME.b, 255],
        "outer frame",
    );
    assert_near(pixel(&pixels, 5, 10), line, "narrow vertical line");
    assert_near(pixel(&pixels, 9, 10), line, "second narrow vertical line");
    assert_near(pixel(&pixels, 7, 10), bg, "after narrow vertical line");
    assert_near(pixel(&pixels, 20, 18), line, "horizontal line");
    assert_near(
        pixel(&pixels, 5, 18),
        line,
        "corner owned by horizontal line",
    );
    assert_near(pixel(&pixels, 20, 20), bg, "after horizontal line");
    assert_near(pixel(&pixels, 20, 35), line, "second horizontal line");
    assert_near(pixel(&pixels, 20, 37), bg, "after second horizontal line");
}

#[test]
fn gpu_incremental_hover_matches_full_render() {
    let mut gpu = headless();
    let mut widget_tree = tree();
    gpu.render(&mut widget_tree, Duration::ZERO)
        .expect("first render");
    widget_tree.set_hovered(ROOT, true);
    assert!(
        gpu.render_if_dirty(&mut widget_tree, Duration::ZERO)
            .expect("hover render")
    );
    let incremental = gpu.pixels().expect("incremental pixels");
    assert_near(
        pixel(&incremental, 5, 10),
        blend_once(BACKGROUND, HOVER),
        "hovered grid line",
    );

    let mut fresh = headless();
    let mut full_tree = tree();
    full_tree.set_hovered(ROOT, true);
    fresh
        .render(&mut full_tree, Duration::ZERO)
        .expect("full render");
    assert_eq!(incremental, fresh.pixels().expect("full pixels"));
}

#[test]
fn gpu_incremental_cell_hover_keeps_grid_lines() {
    let mut gpu = headless();
    let mut widget_tree = tree();
    gpu.render(&mut widget_tree, Duration::ZERO)
        .expect("first render");
    widget_tree.set_hovered(WidgetId::new(4), true);
    assert!(
        gpu.render_if_dirty(&mut widget_tree, Duration::ZERO)
            .expect("cell hover render")
    );
    let incremental = gpu.pixels().expect("incremental pixels");
    assert_near(
        pixel(&incremental, 5, 10),
        blend_once(BACKGROUND, LINE),
        "grid line after cell hover",
    );

    let mut fresh = headless();
    let mut full_tree = tree();
    full_tree.set_hovered(WidgetId::new(4), true);
    fresh
        .render(&mut full_tree, Duration::ZERO)
        .expect("full cell hover render");
    assert_eq!(incremental, fresh.pixels().expect("full pixels"));
}
