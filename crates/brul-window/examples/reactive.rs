use std::cell::RefCell;
use std::rc::Rc;

use brul_gui::{
    Color, Dimension, DispatchEvent, Event, LayoutStyle, Padding, Paint, StyleSet, StyleState,
    UiEvent, Widget, WidgetStyle, WidgetTree,
};
use brul_window::{WindowCommand, WindowConfig, WindowSettings, run_tree};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let reactive = brul_reactive::Reactive::new();
    let graph = reactive.handle();
    let base = WidgetStyle {
        background: Paint::Color(Color::rgb(40, 44, 52)),
        text: Color::rgb(240, 240, 240),
        border_radius: 12,
        ..WidgetStyle::default()
    };
    let active = brul_gui::WidgetStylePatch {
        background: Some(Paint::Color(Color::rgb(34, 197, 94))),
        ..brul_gui::WidgetStylePatch::default()
    };
    let checkbox = Widget::column(vec![Widget::text("Click me")])
        .with_layout(LayoutStyle {
            width: Dimension::Px(372),
            height: Dimension::Px(80),
            padding: Padding::all(20),
            ..LayoutStyle::default()
        })
        .with_styles(StyleSet::new(base).with(StyleState::Checked, active))
        .with_offset(24, 72);
    let checkbox_id = checkbox.id();
    let tree = Rc::new(RefCell::new(WidgetTree::new(checkbox)));
    let checked = graph.signal(false);
    let observed = checked.clone();
    let _effect = graph.effect({
        let tree = Rc::clone(&tree);
        move || {
            tree.borrow_mut().set_checked(checkbox_id, observed.get());
        }
    });

    let config = WindowConfig {
        settings: WindowSettings {
            title: String::from("BRUL reactive"),
            width: 420,
            height: 200,
            header_height: 64,
            ..WindowSettings::default()
        },
        ..WindowConfig::default()
    };
    let graph_for_events = graph.clone();
    run_tree(config, tree, Vec::new(), move |events| {
        if events.iter().any(|event| {
            matches!(
                event,
                DispatchEvent::Semantic(UiEvent {
                    event: Event::Click { .. },
                    ..
                })
            )
        }) {
            graph_for_events.batch(|| checked.set(!checked.get()));
            reactive.flush();
        }
        if events.iter().any(|event| {
            matches!(
                event,
                DispatchEvent::Semantic(UiEvent {
                    event: Event::Close { .. },
                    ..
                })
            )
        }) {
            return vec![WindowCommand::Close];
        }
        Vec::new()
    })?;
    Ok(())
}
