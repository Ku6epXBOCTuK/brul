mod data;
mod view;

use brul::effect::Effects;
use brul::gui::ThemeIndex;
use brul::{Backend, Background, ThemeSwitch, WindowConfig, WindowDef, WindowSettings};

brul::effect! {
    name: "Sky",
    shader: "sky.wgsl",
    animated: true,
    phase: backdrop,
    pub struct SkyParams {
        warmth: f32,
        glow: f32,
        rain: f32,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum WeatherTheme {
    Dark,
    Light,
}

impl From<WeatherTheme> for ThemeIndex {
    fn from(theme: WeatherTheme) -> Self {
        match theme {
            WeatherTheme::Dark => ThemeIndex::new(0),
            WeatherTheme::Light => ThemeIndex::new(1),
        }
    }
}

struct WeatherHost(ThemeSwitch<WeatherTheme>);

impl brul::Host for WeatherHost {
    fn call(&mut self, name: &str, _: &[brul::Value]) -> Result<brul::Value, brul::Error> {
        match name {
            "toggleTheme" => {
                self.0.set(WeatherTheme::Light);
                Ok(brul::Value::Null)
            }
            _ => Err(brul::Error::UnknownFunction(name.to_owned())),
        }
    }

    fn commands(&self) -> Vec<&'static str> {
        vec!["toggleTheme"]
    }
}

fn window() -> WindowDef {
    WindowDef {
        name: "Weather",
        config: WindowConfig {
            settings: WindowSettings {
                title: "Weather - manual reference".to_owned(),
                backend: Backend::Gpu,
                width: 1180,
                height: 880,
                header_height: 72,
                frameless: true,
                background: Background::DEFAULT_OPAQUE,
                ..WindowSettings::default()
            },
            effects: Effects::new(&[BRUL_EFFECT_SKY]),
        },
        view: view::view,
        setup: |_| {},
    }
}

fn main() -> brul::ExampleExit {
    let switch = ThemeSwitch::new(WeatherTheme::Dark);
    brul::Example::new(vec![window()], None, view::names())
        .seeds(&view::seeds())
        .theme_switch(switch.clone())
        .host(WeatherHost(switch))
        .run()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use brul::effect::EffectParams;
    use brul::gui::{Size, WidgetTree};
    use brul::{BindingTarget, Component, ComponentHandle, Value};
    use brul_display_test::DisplayScene;

    use super::{BRUL_EFFECT_SKY, SkyParams, ThemeIndex, WeatherTheme, view, window};

    fn component() -> ComponentHandle {
        let reactive = brul::Reactive::new();
        let component: ComponentHandle = Rc::new(RefCell::new(Component::new(reactive.handle())));
        let mut state = component.borrow_mut();
        state.set_names(view::names());
        for (name, value) in view::seeds() {
            state.declare(name, value, false).expect("seed");
        }
        drop(state);
        component
    }

    fn built(component: &ComponentHandle) -> brul::Built {
        let mut build = brul::Build::new(brul::Services::default());
        view::view(ThemeIndex::new(0), &mut build, component).expect("manual view")
    }

    #[test]
    fn the_app_switch_changes_the_theme_index() {
        let switch = brul::ThemeSwitch::new(WeatherTheme::Dark);
        switch.set(WeatherTheme::Light);
        let channel = switch.into_channel();
        assert_eq!(channel.current(), ThemeIndex::new(1));
        assert_eq!(channel.take_change(), Some(ThemeIndex::new(1)));
        assert_eq!(channel.take_change(), None);
    }

    #[test]
    fn the_default_backend_renders_the_sky() {
        assert_eq!(window().config.settings.backend, brul::Backend::Gpu);
        assert!(window().config.requires_gpu());
    }

    #[test]
    fn the_shader_compiles() {
        BRUL_EFFECT_SKY.compile().expect("valid WGSL");
        const { assert!(BRUL_EFFECT_SKY.animated) };
        assert_eq!(BRUL_EFFECT_SKY.phase, brul::effect::EffectPhase::Backdrop);
    }

    #[test]
    fn effect_arguments_reach_the_uniforms() {
        let component = component();
        let built = built(&component);
        let (def, args) = built
            .bindings
            .iter()
            .find_map(|binding| match &binding.target {
                BindingTarget::Effect { def, args } => Some((def, args)),
                _ => None,
            })
            .expect("effect binding");
        assert_eq!(def.name, "Sky");
        let values = {
            let mut state = component.borrow_mut();
            args.iter()
                .map(|arg| arg.call(&mut state).expect("effect argument"))
                .collect::<Vec<_>>()
        };
        let expected = SkyParams {
            warmth: 0.35,
            glow: 0.9,
            rain: 0.2,
        }
        .pack();
        assert_eq!(def.pack(&values).expect("packed uniforms"), expected);
    }

    struct Scene;

    impl DisplayScene for Scene {
        fn root() -> brul::gui::Widget {
            let component = component();
            view::headless_root(&component)
        }

        fn size() -> Size {
            Size {
                width: 1180,
                height: 880,
            }
        }
    }

    #[test]
    fn the_content_sits_to_the_right_of_the_rail() {
        let size = Scene::size();
        let mut tree = WidgetTree::new(view::headless_root(&component()));
        tree.layout(&mut brul::gui::TextEngine::new(), size, 1.0)
            .expect("layout");
        let snapshot = tree.snapshot().expect("snapshot");
        let rail = snapshot
            .nodes
            .iter()
            .find(|node| node.width == 92)
            .expect("rail");
        assert_eq!(rail.x, 0);
        let content = snapshot
            .nodes
            .iter()
            .find(|node| node.x >= 92 && node.width > 800)
            .expect("content column");
        assert!(content.x >= rail.x + rail.width as i32);
        assert_eq!(
            snapshot
                .nodes
                .iter()
                .filter(|node| node.style.scroll)
                .count(),
            1,
            "only the active page is built"
        );
    }

    #[test]
    fn the_search_field_does_not_start_a_window_drag() {
        let size = Scene::size();
        let mut tree = WidgetTree::new(view::headless_root(&component()));
        tree.layout(&mut brul::gui::TextEngine::new(), size, 1.0)
            .expect("layout");
        let snapshot = tree.snapshot().expect("snapshot");
        let search = snapshot
            .nodes
            .iter()
            .find(|node| node.width == 220 && node.y < 72)
            .expect("search field");
        let (x, y) = (search.x + 10, search.y + 10);
        let events = tree.pointer_raw_down(x, y).expect("down");
        assert!(!events.iter().any(|event| matches!(
            event,
            brul::gui::DispatchEvent::Raw(raw)
                if matches!(raw.event, brul::gui::RawEvent::Drag { .. })
        )));
    }

    #[test]
    fn switching_view_builds_another_page() {
        let size = Scene::size();
        let component = component();
        let mut tree = WidgetTree::new(view::headless_root(&component));
        tree.layout(&mut brul::gui::TextEngine::new(), size, 1.0)
            .expect("layout");
        assert_eq!(
            tree.snapshot()
                .expect("snapshot")
                .nodes
                .iter()
                .filter(|node| node.style.scroll)
                .count(),
            1
        );
        component
            .borrow_mut()
            .assign("view", Value::from("calendar"))
            .expect("assign view");
        let mut tree = WidgetTree::new(view::headless_root(&component));
        tree.layout(&mut brul::gui::TextEngine::new(), size, 1.0)
            .expect("layout");
        assert_eq!(
            tree.snapshot()
                .expect("snapshot")
                .nodes
                .iter()
                .filter(|node| node.style.scroll)
                .count(),
            0
        );
    }

    #[test]
    fn every_rail_button_selects_its_own_view() {
        let component = component();
        let built = built(&component);
        assert_eq!(built.handlers.len(), 6);
        for (index, view) in ["now", "calendar", "map", "charts", "settings"]
            .into_iter()
            .enumerate()
        {
            built.handlers[index]
                .call
                .call(&mut component.borrow_mut(), &[])
                .expect("rail handler");
            assert_eq!(
                component.borrow().read("view").unwrap().as_text(),
                Some(view)
            );
        }
    }
}
