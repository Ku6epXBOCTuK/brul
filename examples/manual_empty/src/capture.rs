use brul::gui::Size;
use brul_app_test::DisplayCase;

use crate::view;

pub struct Scene;

impl DisplayCase for Scene {
    type App = view::EmptyApp;
    type Scene = ();

    fn scene(_: &'static str) {}

    fn window() -> brul::WindowDef<Self::App> {
        view::window()
    }

    fn size() -> Size {
        Size {
            width: view::WIDTH,
            height: view::HEIGHT,
        }
    }

    fn scenarios() -> Vec<(&'static str, &'static str)> {
        vec![("empty", "shot empty")]
    }

    fn expected(name: &str) -> &'static [u8] {
        match name {
            "empty" => include_bytes!("../fixtures/empty.png"),
            _ => panic!("unknown scenario: {name}"),
        }
    }
}
