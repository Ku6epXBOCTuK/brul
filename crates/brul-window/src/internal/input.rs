use brul_gui::{KeyCode, KeyModifiers, KeyPress, PhysicalKeyCode};
use winit::event::{ButtonSource, ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{Key, ModifiersState, PhysicalKey};
use winit::window::Theme;

use crate::window::ColorScheme;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WheelDelta {
    Lines(f32),
    Pixels(f64),
}

impl From<MouseScrollDelta> for WheelDelta {
    fn from(delta: MouseScrollDelta) -> Self {
        match delta {
            MouseScrollDelta::LineDelta(_, lines) => Self::Lines(lines),
            MouseScrollDelta::PixelDelta(position) => Self::Pixels(position.y),
            _ => Self::Lines(0.0),
        }
    }
}

impl WheelDelta {
    pub(crate) fn logical_offset(self, scale: f64) -> f64 {
        match self {
            Self::Lines(lines) => -f64::from(lines) * LINE_HEIGHT,
            Self::Pixels(pixels) => -pixels / scale,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ImeEvent {
    Enabled,
    Preedit(String),
    Commit(String),
    DeleteSurrounding {
        before_bytes: usize,
        after_bytes: usize,
    },
    Disabled,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Input {
    Exit,
    Key(KeyPress),
    Modifiers(KeyModifiers),
    Ime(ImeEvent),
    Paste(String),
    Moved(f64, f64),
    Left,
    Down(f64, f64),
    Up(f64, f64),
    Wheel(WheelDelta),
    Theme(ColorScheme),
    Surface,
}

const LINE_HEIGHT: f64 = 48.0;

pub(crate) fn key_code(key: &Key) -> Option<KeyCode> {
    match key {
        Key::Named(named) => Some(KeyCode::Named(*named)),
        Key::Character(text) => {
            let mut characters = text.chars();
            let (Some(character), None) = (characters.next(), characters.next()) else {
                return Some(KeyCode::Character(text.to_string()));
            };
            if ('\u{1}'..='\u{1a}').contains(&character) {
                let letter = b'A' + (character as u8 - 1);
                return Some(KeyCode::Character(char::from(letter).to_string()));
            }
            Some(KeyCode::Character(text.to_string()))
        }
        _ => None,
    }
}

pub(crate) fn physical_code(key: &PhysicalKey) -> Option<PhysicalKeyCode> {
    match key {
        PhysicalKey::Code(code) => Some(*code),
        PhysicalKey::Unidentified(_) => None,
    }
}

pub(crate) fn scheme(theme: &Theme) -> ColorScheme {
    match theme {
        Theme::Light => ColorScheme::Light,
        _ => ColorScheme::Dark,
    }
}

pub(crate) fn system_scheme(theme: Option<&Theme>) -> ColorScheme {
    theme.map_or(ColorScheme::Dark, scheme)
}

pub(crate) fn point(x: f64, y: f64) -> (i32, i32) {
    (x.floor() as i32, y.floor() as i32)
}

pub(crate) fn modifiers(state: ModifiersState) -> KeyModifiers {
    KeyModifiers {
        shift: state.shift_key(),
        control: state.control_key(),
        alt: state.alt_key(),
        meta: state.meta_key(),
    }
}

pub(crate) fn ime_event(event: &Ime) -> ImeEvent {
    match event {
        Ime::Enabled => ImeEvent::Enabled,
        Ime::Preedit(text, _) => ImeEvent::Preedit(text.clone()),
        Ime::Commit(text) => ImeEvent::Commit(text.clone()),
        Ime::DeleteSurrounding {
            before_bytes,
            after_bytes,
        } => ImeEvent::DeleteSurrounding {
            before_bytes: *before_bytes,
            after_bytes: *after_bytes,
        },
        Ime::Disabled => ImeEvent::Disabled,
    }
}

pub(crate) fn window_input(event: &WindowEvent) -> Option<Input> {
    match event {
        WindowEvent::CloseRequested => Some(Input::Exit),
        WindowEvent::ThemeChanged(theme) => Some(Input::Theme(scheme(theme))),
        WindowEvent::ModifiersChanged(modifiers_changed) => {
            Some(Input::Modifiers(modifiers(modifiers_changed.state())))
        }
        WindowEvent::SurfaceResized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            Some(Input::Surface)
        }
        _ => None,
    }
}

pub(crate) fn event_input(event: &WindowEvent) -> Option<Input> {
    match event {
        WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } if event.state == ElementState::Pressed => {
            let code = key_code(&event.logical_key)?;
            Some(Input::Key(KeyPress {
                code,
                physical: physical_code(&event.physical_key),
            }))
        }
        WindowEvent::Ime(ime) => Some(Input::Ime(ime_event(ime))),
        WindowEvent::DataTransferReceived { value, .. } => value
            .try_as_string()
            .ok()
            .filter(|text| !text.is_empty())
            .map(Input::Paste),
        WindowEvent::PointerMoved { position, .. } => Some(Input::Moved(position.x, position.y)),
        WindowEvent::PointerLeft { .. } => Some(Input::Left),
        WindowEvent::MouseWheel { delta, .. } => Some(Input::Wheel(WheelDelta::from(*delta))),
        WindowEvent::PointerButton {
            state,
            position,
            primary: true,
            button,
            is_macos_activation_click: false,
            ..
        } if is_left(button) => {
            let (x, y) = (position.x, position.y);
            match state {
                ElementState::Pressed => Some(Input::Down(x, y)),
                ElementState::Released => Some(Input::Up(x, y)),
            }
        }
        _ => None,
    }
}

fn is_left(button: &ButtonSource) -> bool {
    matches!(
        button,
        ButtonSource::Mouse(MouseButton::Left) | ButtonSource::Touch { .. }
    )
}

#[cfg(test)]
mod tests {
    use winit::dpi::PhysicalPosition;
    use winit::event::{
        ButtonSource, ElementState, KeyEvent, Modifiers, MouseButton, MouseScrollDelta,
        PointerKind, PointerSource, WindowEvent,
    };
    use winit::keyboard::{
        Key, KeyCode as WinitKeyCode, KeyLocation, NamedKey, NativeKey, PhysicalKey,
    };
    use winit::window::Theme;

    use super::*;

    fn key_event(logical: Key, state: ElementState, physical: WinitKeyCode) -> WindowEvent {
        WindowEvent::KeyboardInput {
            device_id: None,
            event: KeyEvent {
                physical_key: PhysicalKey::Code(physical),
                logical_key: logical.clone(),
                text: None,
                location: KeyLocation::Standard,
                state,
                repeat: false,
                text_with_all_modifiers: None,
                key_without_modifiers: logical,
            },
            is_synthetic: false,
        }
    }

    fn button_event(
        state: ElementState,
        button: MouseButton,
        primary: bool,
        is_macos_activation_click: bool,
    ) -> WindowEvent {
        WindowEvent::PointerButton {
            device_id: None,
            state,
            position: PhysicalPosition::new(3.0, 4.0),
            primary,
            button: ButtonSource::Mouse(button),
            is_macos_activation_click,
        }
    }

    #[test]
    fn ime_events_become_input() {
        let cases = [
            (Ime::Enabled, ImeEvent::Enabled),
            (
                Ime::Preedit("a".to_owned(), None),
                ImeEvent::Preedit("a".to_owned()),
            ),
            (
                Ime::Commit("ab".to_owned()),
                ImeEvent::Commit("ab".to_owned()),
            ),
            (
                Ime::DeleteSurrounding {
                    before_bytes: 2,
                    after_bytes: 1,
                },
                ImeEvent::DeleteSurrounding {
                    before_bytes: 2,
                    after_bytes: 1,
                },
            ),
            (Ime::Disabled, ImeEvent::Disabled),
        ];
        for (event, expected) in cases {
            assert_eq!(
                event_input(&WindowEvent::Ime(event)),
                Some(Input::Ime(expected))
            );
        }
    }

    #[test]
    fn a_modifier_change_becomes_key_modifiers() {
        let changed = WindowEvent::ModifiersChanged(Modifiers::from(ModifiersState::SHIFT));
        assert_eq!(
            window_input(&changed),
            Some(Input::Modifiers(KeyModifiers {
                shift: true,
                ..KeyModifiers::default()
            }))
        );

        let all = ModifiersState::SHIFT
            | ModifiersState::CONTROL
            | ModifiersState::ALT
            | ModifiersState::META;
        assert_eq!(
            window_input(&WindowEvent::ModifiersChanged(Modifiers::from(all))),
            Some(Input::Modifiers(KeyModifiers {
                shift: true,
                control: true,
                alt: true,
                meta: true,
            }))
        );
    }

    #[test]
    fn named_keys_become_typed_codes() {
        for named in [
            NamedKey::Escape,
            NamedKey::Enter,
            NamedKey::Tab,
            NamedKey::F1,
            NamedKey::Home,
        ] {
            assert_eq!(key_code(&Key::Named(named)), Some(KeyCode::Named(named)));
        }
    }

    #[test]
    fn a_character_key_gives_its_text() {
        let key = Key::Character("\u{439}".into());
        assert_eq!(
            key_code(&key),
            Some(KeyCode::Character("\u{439}".to_owned()))
        );
    }

    #[test]
    fn an_unidentified_key_has_no_code() {
        assert_eq!(key_code(&Key::Unidentified(NativeKey::Unidentified)), None);
    }

    #[test]
    fn a_physical_key_becomes_a_stable_code() {
        assert_eq!(
            physical_code(&PhysicalKey::Code(WinitKeyCode::KeyQ)),
            Some(PhysicalKeyCode::KeyQ)
        );
    }

    #[test]
    fn a_key_press_carries_both_codes() {
        let event = key_event(
            Key::Character("Q".into()),
            ElementState::Pressed,
            WinitKeyCode::KeyQ,
        );
        assert_eq!(
            event_input(&event),
            Some(Input::Key(KeyPress {
                code: KeyCode::Character("Q".to_owned()),
                physical: Some(PhysicalKeyCode::KeyQ),
            }))
        );
    }

    #[test]
    fn the_two_themes_map_to_their_schemes() {
        assert_eq!(scheme(&Theme::Light), ColorScheme::Light);
        assert_eq!(scheme(&Theme::Dark), ColorScheme::Dark);
    }

    #[test]
    fn a_missing_system_theme_is_dark() {
        assert_eq!(system_scheme(None), ColorScheme::Dark);
        assert_eq!(system_scheme(Some(&Theme::Light)), ColorScheme::Light);
        assert_eq!(system_scheme(Some(&Theme::Dark)), ColorScheme::Dark);
    }

    #[test]
    fn a_point_is_floored_to_pixels() {
        assert_eq!(point(1.9, 2.1), (1, 2));
        assert_eq!(point(-0.5, -1.1), (-1, -2));
    }

    #[test]
    fn window_events_become_window_input() {
        assert_eq!(
            window_input(&WindowEvent::CloseRequested),
            Some(Input::Exit)
        );
        assert_eq!(
            window_input(&WindowEvent::ThemeChanged(Theme::Light)),
            Some(Input::Theme(ColorScheme::Light))
        );
        assert_eq!(
            window_input(&WindowEvent::SurfaceResized(winit::dpi::PhysicalSize::new(
                4, 5
            ))),
            Some(Input::Surface)
        );
        assert_eq!(window_input(&WindowEvent::RedrawRequested), None);
        assert_eq!(window_input(&WindowEvent::Occluded(false)), None);
        assert_eq!(window_input(&WindowEvent::Occluded(true)), None);
        assert_eq!(window_input(&WindowEvent::Focused(true)), None);
    }

    #[test]
    fn a_synthetic_key_press_is_ignored() {
        let WindowEvent::KeyboardInput { event, .. } = key_event(
            Key::Character("a".into()),
            ElementState::Pressed,
            WinitKeyCode::KeyA,
        ) else {
            panic!("a keyboard event");
        };
        let synthetic = WindowEvent::KeyboardInput {
            device_id: None,
            event,
            is_synthetic: true,
        };

        assert_eq!(event_input(&synthetic), None);
    }

    #[test]
    fn a_released_key_is_ignored() {
        let event = key_event(
            Key::Character("a".into()),
            ElementState::Released,
            WinitKeyCode::KeyA,
        );
        assert_eq!(event_input(&event), None);
    }

    #[test]
    fn the_pointer_moves_and_leaves() {
        let moved = WindowEvent::PointerMoved {
            device_id: None,
            position: PhysicalPosition::new(7.5, 8.25),
            primary: true,
            source: PointerSource::Mouse,
        };
        assert_eq!(event_input(&moved), Some(Input::Moved(7.5, 8.25)));

        let left = WindowEvent::PointerLeft {
            device_id: None,
            position: Some(PhysicalPosition::new(7.5, 8.25)),
            primary: true,
            kind: PointerKind::Mouse,
        };
        assert_eq!(event_input(&left), Some(Input::Left));
    }

    #[test]
    fn a_wheel_becomes_a_negative_offset_delta_in_logical_pixels() {
        let lines = WindowEvent::MouseWheel {
            device_id: None,
            delta: MouseScrollDelta::LineDelta(0.0, 1.0),
            phase: winit::event::TouchPhase::Moved,
            source: winit::event::ScrollSource::Wheel,
        };
        assert_eq!(
            event_input(&lines),
            Some(Input::Wheel(WheelDelta::Lines(1.0)))
        );
        assert_eq!(WheelDelta::Lines(1.0).logical_offset(2.0), -LINE_HEIGHT);

        let pixels = WindowEvent::MouseWheel {
            device_id: None,
            delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 12.0)),
            phase: winit::event::TouchPhase::Moved,
            source: winit::event::ScrollSource::Finger,
        };
        assert_eq!(
            event_input(&pixels),
            Some(Input::Wheel(WheelDelta::Pixels(12.0)))
        );
        assert_eq!(WheelDelta::Pixels(12.0).logical_offset(2.0), -6.0);
    }

    #[test]
    fn only_the_left_button_becomes_a_press() {
        assert_eq!(
            event_input(&button_event(
                ElementState::Pressed,
                MouseButton::Left,
                true,
                false
            )),
            Some(Input::Down(3.0, 4.0))
        );
        assert_eq!(
            event_input(&button_event(
                ElementState::Released,
                MouseButton::Left,
                true,
                false
            )),
            Some(Input::Up(3.0, 4.0))
        );
        assert_eq!(
            event_input(&button_event(
                ElementState::Pressed,
                MouseButton::Right,
                true,
                false
            )),
            None
        );
        assert_eq!(
            event_input(&button_event(
                ElementState::Pressed,
                MouseButton::Left,
                false,
                false
            )),
            None
        );
        assert_eq!(
            event_input(&button_event(
                ElementState::Pressed,
                MouseButton::Left,
                true,
                true
            )),
            None
        );
    }
}
