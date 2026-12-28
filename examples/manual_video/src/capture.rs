use brul::frame::{VideoFormat, YuvColor, YuvMatrix, YuvRange};
use brul::gui::Size;
use brul_app_test::DisplayCase;

use crate::scene::{Control, FallbackReason, SourceMode, VideoScene};
use crate::view;

pub struct Scene;

impl DisplayCase for Scene {
    type App = crate::app::VideoAppState;
    type Scene = VideoScene;

    fn scene(name: &'static str) -> Self::Scene {
        let hd = YuvColor::BT709_LIMITED;
        match name {
            "video" => VideoScene::default(),
            "video-paused" => VideoScene {
                running: false,
                start_frame: 42,
                focus: Some(Control::RunPause),
                ..VideoScene::default()
            },
            "video-seek" => VideoScene {
                running: false,
                focus: Some(Control::Scrubber),
                ..VideoScene::default()
            },
            "video-i420" => VideoScene {
                format: VideoFormat::I420,
                color: YuvColor {
                    matrix: YuvMatrix::Bt601,
                    range: YuvRange::Full,
                },
                ..VideoScene::default()
            },
            "video-fallback" => VideoScene {
                source: SourceMode::Fallback(FallbackReason::NoCodec),
                color: hd,
                focus: Some(Control::RunPause),
                ..VideoScene::default()
            },
            _ => panic!("unknown scenario: {name}"),
        }
    }

    fn window() -> brul::WindowDef<Self::App> {
        view::window()
    }

    fn seeds(component: &mut brul::Component, scene: &Self::Scene) -> Result<(), brul::CoreError> {
        view::seeds(component, scene)
    }

    fn size() -> Size {
        Size {
            width: view::WIDTH,
            height: view::HEIGHT,
        }
    }

    fn scenarios() -> Vec<(&'static str, &'static str)> {
        vec![
            ("video", "tick\ntick\ntick\ntick\ntick\ntick\nshot video"),
            ("video-paused", "shot video-paused"),
            (
                "video-seek",
                "hover 772 617\npress 772 617\nrelease 772 617\nshot video-seek",
            ),
            ("video-i420", "tick\ntick\ntick\nshot video-i420"),
            ("video-fallback", "tick\ntick\nshot video-fallback"),
        ]
    }

    // NOTE: reference fixtures use ab_glyph text and antialiased rect edges.
    fn compare(name: &str, size: Size, actual: &[u8], expected: &[u8]) -> Result<(), String> {
        brul_display_test::compare_rgba_with(name, size, actual, expected, 56, 100)
    }

    fn expected(name: &str) -> &'static [u8] {
        match name {
            "video" => include_bytes!("../fixtures/video.png"),
            "video-paused" => include_bytes!("../fixtures/video-paused.png"),
            "video-seek" => include_bytes!("../fixtures/video-seek.png"),
            "video-i420" => include_bytes!("../fixtures/video-i420.png"),
            "video-fallback" => include_bytes!("../fixtures/video-fallback.png"),
            _ => panic!("unknown scenario: {name}"),
        }
    }
}
