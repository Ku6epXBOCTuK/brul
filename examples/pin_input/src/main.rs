use brul::{CapabilityContext, Dispatch, RawUiEvent, Value, ViewError};

mod generated;
mod pin;
#[cfg(test)]
mod tests;

pub use pin::PinEditor;

#[brul::attach(
    name = "pin_editor",
    raw_events(Key, Paste),
    raw_event = pin_raw,
    update = pin_update
)]
pub fn pin_editor(build: &CapabilityContext, value: String) -> Result<PinEditor, ViewError> {
    PinEditor::new(build, &value)
}

fn pin_update(
    editor: &mut PinEditor,
    build: &CapabilityContext,
    value: String,
) -> Result<(), ViewError> {
    editor.update(build, &value);
    Ok(())
}

fn pin_raw(editor: &mut PinEditor, build: &CapabilityContext, event: &RawUiEvent) -> Dispatch {
    editor.raw(build, event)
}

fn main() -> brul::ExampleExit {
    brul::Example::new(
        generated::windows(),
        generated::script(),
        generated::names(),
    )
    .seeds(&[
        ("value", Value::String(String::new().into())),
        ("caret", Value::String(String::new().into())),
    ])
    .run()
}
