#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Container,
    Text,
    TextInput,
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
        Self::TextInput,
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
            "TextInput" => Self::TextInput,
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
            Self::TextInput => "TextInput",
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
            Self::Text
            | Self::TextInput
            | Self::Image
            | Self::Video
            | Self::WebView
            | Self::Canvas => true,
        }
    }

    pub fn body(self) -> Body {
        match self {
            Self::Container | Self::Layer => Body::Children,
            Self::Text | Self::TextInput | Self::Image => Body::Content,
            Self::Video | Self::WebView | Self::Canvas => Body::None,
        }
    }

    pub fn props(self) -> &'static [Prop] {
        match self {
            Self::Container | Self::Text | Self::TextInput | Self::Image | Self::Layer => {
                COMMON_PROPS
            }
            Self::Video => VIDEO_PROPS,
            Self::WebView => WEBVIEW_PROPS,
            Self::Canvas => CANVAS_PROPS,
        }
    }

    pub fn events(self) -> &'static [Event] {
        match self {
            Self::Container
            | Self::Text
            | Self::TextInput
            | Self::Image
            | Self::Layer
            | Self::Canvas => COMMON_EVENTS,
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
pub enum Prop {
    Checked,
    Selected,
    Disabled,
    Visible,
    Class,
    X,
    Y,
    Focusable,
    Multiline,
    Modal,
    Source,
    Playing,
    Animated,
}

impl Prop {
    pub const ALL: &'static [Self] = &[
        Self::Checked,
        Self::Selected,
        Self::Disabled,
        Self::Visible,
        Self::Class,
        Self::X,
        Self::Y,
        Self::Focusable,
        Self::Multiline,
        Self::Modal,
        Self::Source,
        Self::Playing,
        Self::Animated,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "checked" => Self::Checked,
            "selected" => Self::Selected,
            "disabled" => Self::Disabled,
            "visible" => Self::Visible,
            "class" => Self::Class,
            "x" => Self::X,
            "y" => Self::Y,
            "focusable" => Self::Focusable,
            "multiline" => Self::Multiline,
            "modal" => Self::Modal,
            "source" => Self::Source,
            "playing" => Self::Playing,
            "animated" => Self::Animated,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Checked => "checked",
            Self::Selected => "selected",
            Self::Disabled => "disabled",
            Self::Visible => "visible",
            Self::Class => "class",
            Self::X => "x",
            Self::Y => "y",
            Self::Focusable => "focusable",
            Self::Multiline => "multiline",
            Self::Modal => "modal",
            Self::Source => "source",
            Self::Playing => "playing",
            Self::Animated => "animated",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Click,
    Press,
    Release,
    Enter,
    Leave,
    Drag,
    Focus,
    Blur,
    Key,
    Input,
    Submit,
    Dismiss,
    Ended,
    Error,
    Message,
}

impl Event {
    pub const ALL: &'static [Self] = &[
        Self::Click,
        Self::Press,
        Self::Release,
        Self::Enter,
        Self::Leave,
        Self::Drag,
        Self::Focus,
        Self::Blur,
        Self::Key,
        Self::Input,
        Self::Submit,
        Self::Dismiss,
        Self::Ended,
        Self::Error,
        Self::Message,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "click" => Self::Click,
            "press" => Self::Press,
            "release" => Self::Release,
            "enter" => Self::Enter,
            "leave" => Self::Leave,
            "drag" => Self::Drag,
            "focus" => Self::Focus,
            "blur" => Self::Blur,
            "key" => Self::Key,
            "input" => Self::Input,
            "submit" => Self::Submit,
            "dismiss" => Self::Dismiss,
            "ended" => Self::Ended,
            "error" => Self::Error,
            "message" => Self::Message,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Press => "press",
            Self::Release => "release",
            Self::Enter => "enter",
            Self::Leave => "leave",
            Self::Drag => "drag",
            Self::Focus => "focus",
            Self::Blur => "blur",
            Self::Key => "key",
            Self::Input => "input",
            Self::Submit => "submit",
            Self::Dismiss => "dismiss",
            Self::Ended => "ended",
            Self::Error => "error",
            Self::Message => "message",
        }
    }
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
            assert_eq!(Prop::from_name(prop.name()), Some(*prop));
        }
        for event in Event::ALL {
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
