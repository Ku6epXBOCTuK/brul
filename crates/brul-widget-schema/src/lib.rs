#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Container,
    Text,
    Image,
    Layer,
    Video,
    WebView,
    Canvas,
}

impl Widget {
    pub const ALL: &'static [Self] = &[
        Self::Container,
        Self::Text,
        Self::Image,
        Self::Layer,
        Self::Video,
        Self::WebView,
        Self::Canvas,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Container" => Self::Container,
            "Text" => Self::Text,
            "Image" => Self::Image,
            "Layer" => Self::Layer,
            "Video" => Self::Video,
            "WebView" => Self::WebView,
            "Canvas" => Self::Canvas,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Container => "Container",
            Self::Text => "Text",
            Self::Image => "Image",
            Self::Layer => "Layer",
            Self::Video => "Video",
            Self::WebView => "WebView",
            Self::Canvas => "Canvas",
        }
    }

    pub fn is_leaf(self) -> bool {
        match self {
            Self::Container | Self::Layer => false,
            Self::Text | Self::Image | Self::Video | Self::WebView | Self::Canvas => true,
        }
    }

    pub fn body(self) -> Body {
        match self {
            Self::Container | Self::Layer => Body::Children,
            Self::Text | Self::Image => Body::Content,
            Self::Video | Self::WebView | Self::Canvas => Body::None,
        }
    }

    pub fn props(self) -> &'static [Prop] {
        match self {
            Self::Container | Self::Text | Self::Image | Self::Layer => COMMON_PROPS,
            Self::Video => VIDEO_PROPS,
            Self::WebView => WEBVIEW_PROPS,
            Self::Canvas => CANVAS_PROPS,
        }
    }

    pub fn events(self) -> &'static [Event] {
        match self {
            Self::Container | Self::Text | Self::Image | Self::Layer | Self::Canvas => {
                COMMON_EVENTS
            }
            Self::Video => VIDEO_EVENTS,
            Self::WebView => WEBVIEW_EVENTS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    None,
    Content,
    Children,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Bool,
    Number,
    String,
    Object,
}

impl ValueType {
    pub fn name(self) -> &'static str {
        match self {
            Self::Bool => "Bool",
            Self::Number => "Number",
            Self::String => "String",
            Self::Object => "Object",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Checked,
    Selected,
    Disabled,
    Visible,
    Class,
    OffsetX,
    OffsetY,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Focusable,
    Modal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behavior {
    Binding(Binding),
    Flag(Flag),
    Seed,
}

#[derive(Clone, Copy, Debug)]
pub struct PropSpec {
    pub key: Prop,
    pub name: &'static str,
    pub ty: ValueType,
    pub behavior: Behavior,
}

macro_rules! props {
    ($(($key:ident, $name:literal, $ty:expr, $behavior:expr)),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Prop {
            $($key),*
        }

        pub static PROPS: &[PropSpec] = &[
            $(PropSpec { key: Prop::$key, name: $name, ty: $ty, behavior: $behavior }),*
        ];

        impl Prop {
            pub const ALL: &'static [Self] = &[$(Self::$key),*];

            pub fn spec(self) -> &'static PropSpec {
                &PROPS[self as usize]
            }

            pub fn name(self) -> &'static str {
                self.spec().name
            }

            pub fn ty(self) -> ValueType {
                self.spec().ty
            }

            pub fn behavior(self) -> Behavior {
                self.spec().behavior
            }

            pub fn from_name(name: &str) -> Option<Self> {
                PROPS.iter().find(|spec| spec.name == name).map(|spec| spec.key)
            }
        }
    };
}

props! {
    (Checked, "checked", ValueType::Bool, Behavior::Binding(Binding::Checked)),
    (Selected, "selected", ValueType::Bool, Behavior::Binding(Binding::Selected)),
    (Disabled, "disabled", ValueType::Bool, Behavior::Binding(Binding::Disabled)),
    (Visible, "visible", ValueType::Bool, Behavior::Binding(Binding::Visible)),
    (Class, "class", ValueType::String, Behavior::Binding(Binding::Class)),
    (X, "x", ValueType::Number, Behavior::Binding(Binding::OffsetX)),
    (Y, "y", ValueType::Number, Behavior::Binding(Binding::OffsetY)),
    (Focusable, "focusable", ValueType::Bool, Behavior::Flag(Flag::Focusable)),
    (Multiline, "multiline", ValueType::Bool, Behavior::Seed),
    (Modal, "modal", ValueType::Bool, Behavior::Flag(Flag::Modal)),
    (Source, "source", ValueType::String, Behavior::Seed),
    (Playing, "playing", ValueType::Bool, Behavior::Seed),
    (Animated, "animated", ValueType::Bool, Behavior::Seed),
}

#[derive(Clone, Copy, Debug)]
pub struct EventSpec {
    pub key: Event,
    pub name: &'static str,
    pub params: &'static [ValueType],
}

macro_rules! events {
    ($(($key:ident, $name:literal, $params:expr)),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Event {
            $($key),*
        }

        pub static EVENTS: &[EventSpec] = &[
            $(EventSpec { key: Event::$key, name: $name, params: $params }),*
        ];

        impl Event {
            pub const ALL: &'static [Self] = &[$(Self::$key),*];

            pub fn spec(self) -> &'static EventSpec {
                &EVENTS[self as usize]
            }

            pub fn name(self) -> &'static str {
                self.spec().name
            }

            pub fn params(self) -> &'static [ValueType] {
                self.spec().params
            }

            pub fn from_name(name: &str) -> Option<Self> {
                EVENTS.iter().find(|spec| spec.name == name).map(|spec| spec.key)
            }
        }
    };
}

events! {
    (Click, "click", &[]),
    (Press, "press", &[]),
    (Release, "release", &[]),
    (Enter, "enter", &[]),
    (Leave, "leave", &[]),
    (Drag, "drag", &[]),
    (Focus, "focus", &[]),
    (Blur, "blur", &[]),
    (Key, "key", &[ValueType::Object]),
    (Input, "input", &[ValueType::Object]),
    (Submit, "submit", &[]),
    (Dismiss, "dismiss", &[]),
    (Ended, "ended", &[]),
    (Error, "error", &[ValueType::String]),
    (Message, "message", &[ValueType::String]),
}

const COMMON_PROPS: &[Prop] = &[
    Prop::Checked,
    Prop::Selected,
    Prop::Disabled,
    Prop::Visible,
    Prop::Class,
    Prop::X,
    Prop::Y,
    Prop::Focusable,
    Prop::Multiline,
    Prop::Modal,
];

const COMMON_EVENTS: &[Event] = &[
    Event::Click,
    Event::Press,
    Event::Release,
    Event::Enter,
    Event::Leave,
    Event::Drag,
    Event::Focus,
    Event::Blur,
    Event::Key,
    Event::Input,
    Event::Submit,
    Event::Dismiss,
];

const VIDEO_PROPS: &[Prop] = &[Prop::Source, Prop::Playing];
const VIDEO_EVENTS: &[Event] = &[Event::Ended, Event::Error];
const WEBVIEW_PROPS: &[Prop] = &[Prop::Source, Prop::Visible];
const WEBVIEW_EVENTS: &[Event] = &[Event::Message];
const CANVAS_PROPS: &[Prop] = &[Prop::Animated, Prop::Focusable];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for widget in Widget::ALL {
            assert_eq!(Widget::from_name(widget.name()), Some(*widget));
        }
        for prop in Prop::ALL {
            assert_eq!(prop.spec().key, *prop);
            assert_eq!(Prop::from_name(prop.name()), Some(*prop));
        }
        for event in Event::ALL {
            assert_eq!(event.spec().key, *event);
            assert_eq!(Event::from_name(event.name()), Some(*event));
        }
    }

    #[test]
    fn a_widget_has_no_duplicate_props_or_events() {
        for widget in Widget::ALL {
            for (index, prop) in widget.props().iter().enumerate() {
                assert!(
                    !widget.props()[..index].contains(prop),
                    "{widget:?} lists {prop:?} twice"
                );
            }
            for (index, event) in widget.events().iter().enumerate() {
                assert!(
                    !widget.events()[..index].contains(event),
                    "{widget:?} lists {event:?} twice"
                );
            }
        }
    }
}
