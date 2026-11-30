use brul_event::EventKind;
use brul_syntax::types::Type;
use brul_widget_schema::{Event, Prop};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingTargetKind {
    Checked,
    Selected,
    Disabled,
    Visible,
    Class,
    Offset,
}

impl BindingTargetKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Checked => "brul::BindingTarget::Checked",
            Self::Selected => "brul::BindingTarget::Selected",
            Self::Disabled => "brul::BindingTarget::Disabled",
            Self::Visible => "brul::BindingTarget::Visible",
            Self::Class => "brul::BindingTarget::Class",
            Self::Offset => "brul::BindingTarget::Offset",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flag {
    Focusable,
    Multiline,
    Modal,
}

pub(crate) trait BuiltinProp {
    fn ty(self) -> Type;
    fn binding(self) -> Option<BindingTargetKind>;
    fn flag(self) -> Option<Flag>;
}

impl BuiltinProp for Prop {
    fn ty(self) -> Type {
        match self {
            Self::Checked
            | Self::Selected
            | Self::Disabled
            | Self::Visible
            | Self::Focusable
            | Self::Multiline
            | Self::Modal
            | Self::Playing
            | Self::Animated => Type::Bool,
            Self::Class | Self::Source => Type::String,
            Self::X | Self::Y => Type::Number,
        }
    }

    fn binding(self) -> Option<BindingTargetKind> {
        Some(match self {
            Self::Checked => BindingTargetKind::Checked,
            Self::Selected => BindingTargetKind::Selected,
            Self::Disabled => BindingTargetKind::Disabled,
            Self::Visible => BindingTargetKind::Visible,
            Self::Class => BindingTargetKind::Class,
            Self::X | Self::Y => BindingTargetKind::Offset,
            Self::Focusable
            | Self::Multiline
            | Self::Modal
            | Self::Source
            | Self::Playing
            | Self::Animated => return None,
        })
    }

    fn flag(self) -> Option<Flag> {
        match self {
            Self::Focusable => Some(Flag::Focusable),
            Self::Multiline => Some(Flag::Multiline),
            Self::Modal => Some(Flag::Modal),
            _ => None,
        }
    }
}

pub(crate) trait BuiltinEvent {
    fn params(self) -> Vec<Type>;
    fn kind(self) -> Option<EventKind>;
}

impl BuiltinEvent for Event {
    fn params(self) -> Vec<Type> {
        match self {
            Self::Key | Self::Input => vec![Type::Object],
            Self::Error | Self::Message => vec![Type::String],
            Self::Click
            | Self::Press
            | Self::Release
            | Self::Enter
            | Self::Leave
            | Self::Drag
            | Self::Focus
            | Self::Blur
            | Self::Submit
            | Self::Dismiss
            | Self::Ended => Vec::new(),
        }
    }

    fn kind(self) -> Option<EventKind> {
        Some(match self {
            Self::Click => EventKind::Click,
            Self::Key => EventKind::Key,
            Self::Input => EventKind::Input,
            Self::Submit => EventKind::Submit,
            Self::Dismiss => EventKind::Dismiss,
            Self::Focus => EventKind::Focus,
            Self::Blur => EventKind::Blur,
            Self::Press
            | Self::Release
            | Self::Enter
            | Self::Leave
            | Self::Drag
            | Self::Ended
            | Self::Error
            | Self::Message => return None,
        })
    }
}
