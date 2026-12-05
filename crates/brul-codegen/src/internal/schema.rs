use brul_event::EventKind;
use brul_syntax::types::Type;
use brul_widget_schema::{Binding, Event, ValueType};

pub(crate) trait BuiltinType {
    fn syntax(self) -> Type;
}

impl BuiltinType for ValueType {
    fn syntax(self) -> Type {
        match self {
            Self::Bool => Type::Bool,
            Self::Number => Type::Number,
            Self::String => Type::String,
            Self::Object => Type::Object,
        }
    }
}

pub(crate) trait BuiltinBinding {
    fn target_code(self) -> &'static str;
}

impl BuiltinBinding for Binding {
    fn target_code(self) -> &'static str {
        match self {
            Self::Checked => "brul::BindingTarget::Checked",
            Self::Selected => "brul::BindingTarget::Selected",
            Self::Disabled => "brul::BindingTarget::Disabled",
            Self::Visible => "brul::BindingTarget::Visible",
            Self::Class => "brul::BindingTarget::Class",
            Self::OffsetX | Self::OffsetY => "brul::BindingTarget::Offset",
        }
    }
}

pub(crate) trait BuiltinEvent {
    fn kind(self) -> Option<EventKind>;
}

impl BuiltinEvent for Event {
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
