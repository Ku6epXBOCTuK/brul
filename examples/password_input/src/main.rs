use brul::{CapabilityContext, Dispatch, RawUiEvent, Value, ViewError};

mod generated;
mod password;
#[cfg(test)]
mod tests;

pub use password::PasswordEditor;

#[brul::attach(
    name = "password_editor",
    raw_events(Key, Ime, Paste, Press),
    raw_event = password_raw,
    update = password_update
)]
pub fn password_editor(
    build: &CapabilityContext,
    value: String,
) -> Result<PasswordEditor, ViewError> {
    PasswordEditor::new(build, &value)
}

fn password_update(
    editor: &mut PasswordEditor,
    build: &CapabilityContext,
    value: String,
) -> Result<(), ViewError> {
    editor.update(build, &value);
    Ok(())
}

fn password_raw(
    editor: &mut PasswordEditor,
    build: &CapabilityContext,
    event: &RawUiEvent,
) -> Dispatch {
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
