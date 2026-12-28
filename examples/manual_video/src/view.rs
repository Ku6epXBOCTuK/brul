use brul::frame::PixelFilter;
use brul::gui::{
    BorderColors, CanvasSpec, Color, Dimension, Display, GridLine, Image, LayoutPatch, LayoutStyle,
    LinePlacement, Paint, Sides, StyleSet, StyleState, TextAlign, TextStyle, Texture, TrackSize,
    VerticalAlign, Widget, WidgetId, WidgetStyle, WidgetStylePatch,
};
use brul::{
    Backend, Background, Built, Capability, Component, ComponentHandle, CoreError, EventKind,
    EventSet, Hooks, RawEventSet, RawKind, StateId, ViewError, WindowConfig, WindowContent,
    WindowDef, WindowSettings,
};

use crate::app;
use crate::scene::VideoScene;

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 800;

pub const VIDEO_X: i32 = 160;
const VIDEO_Y: i32 = 128;
const VIDEO_W: i32 = 960;
const VIDEO_H: i32 = 540;
const PANEL_H: i32 = 72;
const PANEL_Y: i32 = VIDEO_Y + VIDEO_H - PANEL_H;
const BUTTON_X: i32 = VIDEO_X + 16;
const BUTTON_Y: i32 = PANEL_Y + 8;
const BUTTON_W: i32 = 108;
const BUTTON_H: i32 = 44;
pub const TRACK_X: i32 = VIDEO_X + 144;
const TRACK_Y: i32 = PANEL_Y + 16;
pub const TRACK_W: i32 = 780;
const TRACK_H: i32 = 10;
const TIMECODE_Y: i32 = PANEL_Y + 36;

pub const COLOR_BACK: Color = Color::rgb(17, 18, 20);
pub const COLOR_PANEL: Color = Color::rgb(23, 25, 28);
pub const COLOR_HOVER: Color = Color::rgb(46, 52, 61);
pub const COLOR_TEXT: Color = Color::rgb(224, 228, 233);
pub const COLOR_MUTED: Color = Color::rgb(140, 148, 160);
pub const COLOR_ACCENT: Color = Color::rgb(242, 179, 61);
pub const COLOR_ACCENT_HOVER: Color = Color::rgb(255, 209, 122);
pub const COLOR_GOOD: Color = Color::rgb(92, 170, 140);
pub const COLOR_WARN: Color = Color::rgb(232, 150, 68);
pub const COLOR_INK: Color = Color::rgb(21, 17, 10);
pub const COLOR_TRACK: Color = Color::rgba(61, 69, 82, 242);
pub const COLOR_OVERLAY: Color = Color::rgba(6, 8, 10, 199);
pub const COLOR_FOCUS: Color = Color::rgb(220, 220, 221);

pub const ID_BACKGROUND: WidgetId = WidgetId::new(1);
pub const ID_STAGE_BACK: WidgetId = WidgetId::new(2);
pub const ID_VIDEO: WidgetId = WidgetId::new(3);
pub const ID_OVERLAY: WidgetId = WidgetId::new(4);
pub const ID_PLAY_BG: WidgetId = WidgetId::new(5);
pub const ID_PLAY_LABEL: WidgetId = WidgetId::new(6);
pub const ID_TRACK_BG: WidgetId = WidgetId::new(7);
pub const ID_PROGRESS: WidgetId = WidgetId::new(8);
pub const ID_TIMECODE: WidgetId = WidgetId::new(9);
pub const ID_MODE_LABEL: WidgetId = WidgetId::new(10);
pub const ID_TITLE: WidgetId = WidgetId::new(11);
pub const ID_FORMAT_LINE: WidgetId = WidgetId::new(12);
pub const ID_STATUS_BG: WidgetId = WidgetId::new(13);
pub const ID_STATUS_TEXT: WidgetId = WidgetId::new(14);
pub const ID_HINT: WidgetId = WidgetId::new(15);
pub const ID_FOCUS_PLAY: WidgetId = WidgetId::new(16);

pub const RECTS: [(WidgetId, [i32; 4]); 16] = [
    (ID_BACKGROUND, [0, 0, WIDTH as i32, HEIGHT as i32]),
    (
        ID_STAGE_BACK,
        [VIDEO_X - 4, VIDEO_Y - 4, VIDEO_W + 8, VIDEO_H + 8],
    ),
    (ID_VIDEO, [VIDEO_X, VIDEO_Y, VIDEO_W, VIDEO_H]),
    (ID_OVERLAY, [VIDEO_X, PANEL_Y, VIDEO_W, PANEL_H]),
    (ID_PLAY_BG, [BUTTON_X, BUTTON_Y, BUTTON_W, BUTTON_H]),
    (ID_PLAY_LABEL, [BUTTON_X, BUTTON_Y + 13, BUTTON_W, 20]),
    (ID_TRACK_BG, [TRACK_X, TRACK_Y, TRACK_W, TRACK_H]),
    (ID_PROGRESS, [TRACK_X, TRACK_Y, TRACK_W, TRACK_H]),
    (ID_TIMECODE, [TRACK_X, TIMECODE_Y + 1, TRACK_W, 20]),
    (ID_MODE_LABEL, [VIDEO_X + 760, PANEL_Y + 11, 180, 20]),
    (ID_TITLE, [VIDEO_X, 41, 700, 34]),
    (ID_FORMAT_LINE, [VIDEO_X, 85, VIDEO_W, 20]),
    (ID_STATUS_BG, [VIDEO_X + VIDEO_W - 260, 40, 260, 30]),
    (ID_STATUS_TEXT, [VIDEO_X + VIDEO_W - 250, 46, 240, 18]),
    (ID_HINT, [VIDEO_X, 701, VIDEO_W, 20]),
    (
        ID_FOCUS_PLAY,
        [BUTTON_X - 3, BUTTON_Y - 3, BUTTON_W + 6, BUTTON_H + 6],
    ),
];

pub fn window() -> WindowDef<app::VideoAppState> {
    WindowDef {
        name: "video",
        config: WindowConfig::from(WindowSettings {
            title: "Video Probe".to_owned(),
            width: WIDTH,
            height: HEIGHT,
            header_height: 0,
            frameless: false,
            background: Background::solid(COLOR_BACK.into()),
            visible: true,
            centered: false,
            position: None,
            scroll: false,
            icon: None,
            backend: Backend::Gpu,
        }),
        content: WindowContent::tree(view, |_| {}),
    }
}

pub fn seeds(component: &mut Component, scene: &VideoScene) -> Result<(), CoreError> {
    component.slot("format", scene.format_code())?;
    component.slot("matrix", scene.matrix_code())?;
    component.slot("range", scene.range_code())?;
    component.slot("fallback", scene.source.is_fallback())?;
    component.slot("running", scene.running)?;
    component.slot("frame", scene.start_frame)?;
    component.slot("focus", scene.focus_code())?;
    Ok(())
}

fn mono(size: f32, weight: u16, align: TextAlign) -> TextStyle {
    TextStyle {
        family: Some("Cascadia Mono".to_owned()),
        weight,
        align,
        ..TextStyle::new(size)
    }
}

fn label(id: WidgetId, text: &str, style: TextStyle, color: Color) -> Widget {
    Widget::styled_text(text, style)
        .with_id(id)
        .with_layout(cell(id))
        .with_styles(StyleSet::new(WidgetStyle {
            text: color,
            vertical_align: VerticalAlign::Center,
            ..WidgetStyle::default()
        }))
}

fn breakpoints(axis: usize) -> Vec<i32> {
    let mut values: Vec<i32> = RECTS
        .iter()
        .flat_map(|(_, rect)| [rect[axis], rect[axis] + rect[axis + 2]])
        .collect();
    values.sort_unstable();
    values.dedup();
    values
}

fn line(axis: usize, coordinate: i32) -> i32 {
    let values = breakpoints(axis);
    let index = values
        .iter()
        .position(|&value| value == coordinate)
        .expect("rect breakpoint");
    (index + 1) as i32
}

fn cell(id: WidgetId) -> LayoutStyle {
    let (_, [x, y, w, h]) = RECTS
        .iter()
        .find(|(candidate, _)| *candidate == id)
        .expect("widget rect");
    LayoutStyle {
        width: Dimension::Px(*w as u32),
        height: Dimension::Px(*h as u32),
        grid_column: GridLine {
            start: LinePlacement::Line(line(0, *x)),
            end: Some(LinePlacement::Line(line(0, x + w))),
        },
        grid_row: GridLine {
            start: LinePlacement::Line(line(1, *y)),
            end: Some(LinePlacement::Line(line(1, y + h))),
        },
        ..LayoutStyle::default()
    }
}

fn columns() -> Vec<TrackSize> {
    let values = breakpoints(0);
    values
        .windows(2)
        .map(|pair| TrackSize::Px(f64::from(pair[1] - pair[0])))
        .collect()
}

fn rows() -> Vec<TrackSize> {
    let values = breakpoints(1);
    values
        .windows(2)
        .map(|pair| TrackSize::Px(f64::from(pair[1] - pair[0])))
        .collect()
}

fn rect(id: WidgetId, color: Color, radius: u32) -> Widget {
    Widget::canvas(CanvasSpec::new())
        .with_id(id)
        .with_layout(cell(id))
        .with_styles(StyleSet::new(WidgetStyle {
            background: Paint::Color(color),
            border_radius: radius,
            ..WidgetStyle::default()
        }))
}

pub fn progress_width(fraction: f32) -> LayoutPatch {
    LayoutPatch {
        width: Some(Dimension::Px(
            (f64::from(TRACK_W as u32) * f64::from(fraction)).round() as u32,
        )),
        ..LayoutPatch::DEFAULT
    }
}

pub fn view(
    _theme: brul::ThemeIndex,
    build: &mut brul::Build<app::VideoAppState>,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    build.capability(Capability::hooks(Hooks {
        target: brul::gui::EventTarget::Window,
        state: StateId::source("video", "app"),
        component: component.clone(),
        params: Vec::new(),
        apply: app::attach,
        event: app::event,
        raw_event: app::raw_event,
        cleanup: app::cleanup,
        events: EventSet::from([EventKind::Timer]),
        raw_events: RawEventSet::from_kinds(RawKind::ALL),
    }))?;

    let video = Widget::image(Image::from(
        Texture::from_video(build.app().surface()).with_filter(PixelFilter::Linear),
    ))
    .with_id(ID_VIDEO)
    .with_layout(cell(ID_VIDEO));

    let focus_play = Widget::canvas(CanvasSpec::new())
        .with_id(ID_FOCUS_PLAY)
        .with_layout(LayoutStyle {
            border_width: Sides::all(1),
            ..cell(ID_FOCUS_PLAY)
        })
        .with_styles(
            StyleSet::new(WidgetStyle {
                background: Paint::Color(Color::TRANSPARENT),
                border: BorderColors::all(Color::TRANSPARENT),
                border_radius: 9,
                ..WidgetStyle::default()
            })
            .with(
                StyleState::Selected,
                WidgetStylePatch {
                    border_left: Some(COLOR_FOCUS),
                    border_top: Some(COLOR_FOCUS),
                    border_right: Some(COLOR_FOCUS),
                    border_bottom: Some(COLOR_FOCUS),
                    ..WidgetStylePatch::default()
                },
            ),
        );

    let play_bg = rect(ID_PLAY_BG, COLOR_ACCENT, 6)
        .focusable(true)
        .with_styles(
            StyleSet::new(WidgetStyle {
                background: Paint::Color(COLOR_ACCENT),
                border_radius: 6,
                ..WidgetStyle::default()
            })
            .with(
                StyleState::Hovered,
                WidgetStylePatch {
                    background: Some(Paint::Color(COLOR_ACCENT_HOVER)),
                    ..WidgetStylePatch::default()
                },
            ),
        );

    let track_bg = rect(ID_TRACK_BG, COLOR_TRACK, 5).with_styles(
        StyleSet::new(WidgetStyle {
            background: Paint::Color(COLOR_TRACK),
            border_radius: 5,
            ..WidgetStyle::default()
        })
        .with(
            StyleState::Hovered,
            WidgetStylePatch {
                background: Some(Paint::Color(COLOR_HOVER)),
                ..WidgetStylePatch::default()
            },
        ),
    );

    let progress = rect(ID_PROGRESS, COLOR_ACCENT, 5).with_styles(
        StyleSet::new(WidgetStyle {
            background: Paint::Color(COLOR_ACCENT),
            border_radius: 5,
            ..WidgetStyle::default()
        })
        .with(
            StyleState::Hovered,
            WidgetStylePatch {
                background: Some(Paint::Color(COLOR_ACCENT_HOVER)),
                ..WidgetStylePatch::default()
            },
        ),
    );

    let mode_label = label(
        ID_MODE_LABEL,
        "DECODER: EXTERNAL YUV",
        mono(11.0, 400, TextAlign::Right),
        COLOR_MUTED,
    )
    .with_styles(
        StyleSet::new(WidgetStyle {
            text: COLOR_MUTED,
            vertical_align: VerticalAlign::Center,
            ..WidgetStyle::default()
        })
        .with(
            StyleState::Selected,
            WidgetStylePatch {
                text: Some(COLOR_WARN),
                ..WidgetStylePatch::default()
            },
        ),
    );

    let status_bg = rect(ID_STATUS_BG, COLOR_GOOD, 5).with_styles(
        StyleSet::new(WidgetStyle {
            background: Paint::Color(COLOR_GOOD),
            border_radius: 5,
            ..WidgetStyle::default()
        })
        .with(
            StyleState::Selected,
            WidgetStylePatch {
                background: Some(Paint::Color(COLOR_WARN)),
                ..WidgetStylePatch::default()
            },
        ),
    );

    let widgets = vec![
        rect(ID_BACKGROUND, COLOR_BACK, 0),
        rect(ID_STAGE_BACK, COLOR_PANEL, 4),
        video,
        rect(ID_OVERLAY, COLOR_OVERLAY, 0),
        focus_play,
        play_bg,
        label(
            ID_PLAY_LABEL,
            "PAUSE",
            mono(13.0, 600, TextAlign::Center),
            COLOR_INK,
        ),
        track_bg,
        progress,
        label(
            ID_TIMECODE,
            "00:00.00 / 00:05.00  FRAME 000",
            mono(11.0, 400, TextAlign::Left),
            COLOR_TEXT,
        ),
        mode_label,
        label(
            ID_TITLE,
            "VIDEO PROBE",
            mono(24.0, 600, TextAlign::Left),
            COLOR_TEXT,
        ),
        label(
            ID_FORMAT_LINE,
            "NV12  640x360  BT.709  LIMITED  -  shader YUV to RGB",
            mono(12.0, 400, TextAlign::Left),
            COLOR_MUTED,
        ),
        status_bg,
        label(
            ID_STATUS_TEXT,
            "EXTERNAL FRAME OK",
            mono(11.0, 600, TextAlign::Center),
            COLOR_INK,
        ),
        label(
            ID_HINT,
            "SPACE PLAY/PAUSE   LEFT/RIGHT STEP   TAB FOCUS   CLICK SCRUBBER",
            mono(11.0, 400, TextAlign::Left),
            COLOR_MUTED,
        ),
    ];

    Ok(Built {
        widget: Widget::row(widgets).with_layout(LayoutStyle {
            width: Dimension::Px(WIDTH),
            height: Dimension::Px(HEIGHT),
            display: Display::Grid,
            grid_template_columns: columns(),
            grid_template_rows: rows(),
            ..LayoutStyle::default()
        }),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}
