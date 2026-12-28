use brul::gui::Size;
use brul_app_test::DisplayCase;

use crate::layout::{HEIGHT, WIDTH};
use crate::view;

pub struct Scene;

impl DisplayCase for Scene {
    type App = crate::app::TableAppState;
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
            width: WIDTH,
            height: HEIGHT,
        }
    }

    fn scenarios() -> Vec<(&'static str, &'static str)> {
        vec![
            ("table", "shot table"),
            ("table-hover", "hover 430 281\nshot table-hover"),
            (
                "table-scrolled",
                "hover 430 400\nwheel 430 400 10000000\nhover 430 281\nshot table-scrolled",
            ),
            (
                "table-sorted",
                concat!(
                    "hover 430 236\npress 430 236\nrelease 430 236\n",
                    "hover 430 236\npress 430 236\nrelease 430 236\n",
                    "shot table-sorted"
                ),
            ),
            (
                "note-selection",
                concat!(
                    "hover 120 80\npress 120 80\nrelease 120 80\n",
                    "key ctrl+a\nshot note-selection"
                ),
            ),
            (
                "note-ime-preedit",
                concat!(
                    "hover 120 80\npress 120 80\nrelease 120 80\n",
                    "ime preedit かな\nshot note-ime-preedit"
                ),
            ),
            (
                "note-ime-commit",
                concat!(
                    "hover 120 80\npress 120 80\nrelease 120 80\n",
                    "ime preedit かな\nime commit 仮名\nshot note-ime-commit"
                ),
            ),
            (
                "cell-edit",
                concat!(
                    "hover 430 281\npress 430 281\nrelease 430 281\n",
                    "hover 430 281\npress 430 281\nrelease 430 281\n",
                    "key ctrl+a\ntext Edited note\nshot cell-edit"
                ),
            ),
            (
                "cell-edit-value",
                concat!(
                    "hover 840 281\npress 840 281\nrelease 840 281\n",
                    "hover 840 281\npress 840 281\nrelease 840 281\n",
                    "key ctrl+a\ntext 999\nshot cell-edit-value"
                ),
            ),
            (
                "cell-edit-status",
                concat!(
                    "hover 940 281\npress 940 281\nrelease 940 281\n",
                    "hover 940 281\npress 940 281\nrelease 940 281\n",
                    "key ctrl+a\ntext blocked\nshot cell-edit-status"
                ),
            ),
            (
                "buttons-focus",
                "key Tab\nkey Tab\nkey Tab\nshot buttons-focus",
            ),
            (
                "button-active",
                "hover 802 30\npress 802 30\nshot button-active",
            ),
        ]
    }

    fn expected(name: &str) -> &'static [u8] {
        match name {
            "table" => include_bytes!("../fixtures/table.png"),
            "table-hover" => include_bytes!("../fixtures/table-hover.png"),
            "table-scrolled" => include_bytes!("../fixtures/table-scrolled.png"),
            "table-sorted" => include_bytes!("../fixtures/table-sorted.png"),
            "note-selection" => include_bytes!("../fixtures/note-selection.png"),
            "note-ime-preedit" => include_bytes!("../fixtures/note-ime-preedit.png"),
            "note-ime-commit" => include_bytes!("../fixtures/note-ime-commit.png"),
            "cell-edit" => include_bytes!("../fixtures/cell-edit.png"),
            "cell-edit-value" => include_bytes!("../fixtures/cell-edit-value.png"),
            "cell-edit-status" => include_bytes!("../fixtures/cell-edit-status.png"),
            "buttons-focus" => include_bytes!("../fixtures/buttons-focus.png"),
            "button-active" => include_bytes!("../fixtures/button-active.png"),
            _ => panic!("unknown scenario: {name}"),
        }
    }
}
