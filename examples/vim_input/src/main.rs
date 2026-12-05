use brul::{CapabilityContext, Dispatch, RawUiEvent, Value, ViewError};

mod generated;
#[cfg(test)]
mod tests;
mod vim;

pub use vim::VimEditor;

#[brul::attach(
    name = "vim_editor",
    raw_events(Key, Ime, Paste, Press),
    raw_event = vim_raw,
    update = vim_update
)]
pub fn vim_editor(build: &CapabilityContext, value: String) -> Result<VimEditor, ViewError> {
    VimEditor::new(build, &value)
}

fn vim_update(
    editor: &mut VimEditor,
    build: &CapabilityContext,
    value: String,
) -> Result<(), ViewError> {
    editor.update(build, &value);
    Ok(())
}

fn vim_raw(editor: &mut VimEditor, build: &CapabilityContext, event: &RawUiEvent) -> Dispatch {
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
