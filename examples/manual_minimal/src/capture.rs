use brul::gui::Size;
use brul_app_test::DisplayCase;

use crate::view;

pub struct Scene;

impl DisplayCase for Scene {
    type App = brul::policy::PolicyStates;
    type Scene = ();

    fn scene(_: &'static str) {}

    fn window() -> brul::WindowDef<Self::App> {
        view::window()
    }

    fn seeds(component: &mut brul::Component, _: &()) -> Result<(), brul::CoreError> {
        view::seeds(component)
    }

    fn size() -> Size {
        Size {
            width: view::WIDTH,
            height: view::HEIGHT,
        }
    }

    fn scenarios() -> Vec<(&'static str, &'static str)> {
        vec![
            ("idle", "shot idle"),
            (
                "incremented",
                "hover 170 228\npress 170 228\nrelease 170 228\n\
                 hover 170 228\npress 170 228\nrelease 170 228\nshot incremented",
            ),
            (
                "result",
                "hover 170 228\npress 170 228\nrelease 170 228\n\
                 hover 470 228\npress 470 228\nrelease 470 228\nshot result",
            ),
            (
                "back",
                "hover 170 228\npress 170 228\nrelease 170 228\n\
                 hover 470 228\npress 470 228\nrelease 470 228\n\
                 hover 170 228\npress 170 228\nrelease 170 228\nshot back",
            ),
            (
                "reset",
                "hover 470 228\npress 470 228\nrelease 470 228\n\
                 hover 470 228\npress 470 228\nrelease 470 228\nshot reset",
            ),
        ]
    }

    fn expected(name: &str) -> &'static [u8] {
        match name {
            "idle" => include_bytes!("../fixtures/idle.png"),
            "incremented" => include_bytes!("../fixtures/incremented.png"),
            "result" => include_bytes!("../fixtures/result.png"),
            "back" => include_bytes!("../fixtures/back.png"),
            "reset" => include_bytes!("../fixtures/reset.png"),
            _ => panic!("unknown scenario: {name}"),
        }
    }
}
